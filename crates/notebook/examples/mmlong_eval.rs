use domain::{
    dto::AnswerEvent,
    enums::{MessageRole, MetadataSource, Outcome, PaperStatus},
    ids::{PaperId, TopicId},
    settings::{ModelProvider, Settings},
    values::TopicName,
};
use extract::{
    pdf::{ExtractedDocument, Limits},
    subprocess::{ChildCommand, extract_isolated, run_extract_child},
};

use ingest::{
    chunk::{ChunkConfig, chunk},
    embed::{EmbedConfig, embed_paper_local},
};
use llm::{
    groq::{self, Groq},
    local::LocalLlama,
    traits::LanguageModel,
};
use notebook::ask::{AskService, BenchmarkAttempt};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    io::{BufReader, Write},
    path::{Component, Path, PathBuf},
    process::ExitCode,
    sync::Arc,
    time::Duration,
};
use store::{
    conversations::ConversationRepo,
    db::Db,
    papers::{NewPaper, PaperRepo},
    passages::PassageRepo,
    topics::TopicRepo,
};
use tokio::sync::{Mutex, mpsc};

type RunError = Box<dyn Error + Send + Sync>;

#[derive(Clone, Deserialize)]
struct Question {
    doc_id: String,
    question: String,
    answer_format: String,
    evidence_pages: String,
}

#[derive(Deserialize, Serialize)]
struct Prediction {
    index: usize,
    outcome: Outcome,
    answer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    checked_value: Option<String>,
    retrieved_pages: Vec<i64>,
    cited_pages: Vec<i64>,
    #[serde(default)]
    latency_ms: u128,
    #[serde(default)]
    source_batches: usize,
    #[serde(default)]
    attempts: Option<Vec<BenchmarkAttempt>>,
}

fn record_failure(writer: &mut fs::File, index: usize, stage: &str) -> Result<(), RunError> {
    writeln!(
        writer,
        "{}",
        serde_json::json!({
            "index":index, "outcome":Outcome::Error, "failure_stage":stage,
            "answer":"", "retrieved_pages":[], "cited_pages":[]
        })
    )?;
    Ok(())
}

fn source_pdf(root: &Path, name: &str) -> Result<PathBuf, RunError> {
    let mut components = Path::new(name).components();
    if !matches!(
        (components.next(), components.next()),
        (Some(Component::Normal(_)), None)
    ) || !name.to_ascii_lowercase().ends_with(".pdf")
        || name.contains([':', '/', '\\'])
    {
        return Err("invalid benchmark PDF name".into());
    }
    Ok(root.join(name))
}

async fn run_document(
    service: AskService,
    topic: TopicId,
    doc_id: &str,
    questions: Vec<(usize, Question)>,
    documents: &Path,
    output: Arc<Mutex<fs::File>>,
    supplied: Option<&Path>,
) -> Result<usize, RunError> {
    let path = source_pdf(documents, doc_id)?;
    let paper = if let Some(file) = supplied {
        let data = fs::File::open(file)?;
        let document: Result<ExtractedDocument, extract::pdf::ExtractError> =
            serde_json::from_reader(BufReader::new(data))?;
        document?
    } else {
        extract_isolated(
            ChildCommand::current()?,
            &path,
            &Limits::from_settings(&service.settings.ingest),
            Duration::from_secs(u64::try_from(service.settings.ingest.extract_timeout_secs)?),
        )
        .await?
    };
    let papers = PaperRepo::new(service.db.clone());
    let passages = PassageRepo::new(service.db.clone());
    let title = paper
        .info
        .title
        .clone()
        .unwrap_or_else(|| doc_id.to_owned());
    let id = papers
        .insert(NewPaper::new(
            title,
            PaperStatus::Processing,
            MetadataSource::Pdf,
        ))
        .await?;
    TopicRepo::new(service.db.clone())
        .add_paper(topic, id)
        .await?;
    let chunks =
        tokio::task::spawn_blocking(move || chunk(&paper, &ChunkConfig::default())).await??;
    passages.replace_for_paper(id, chunks).await?;
    embed_paper_local(
        service.embedder.as_ref(),
        &passages,
        id,
        &EmbedConfig {
            model: service.settings.models.local_embedding_model.clone(),
        },
    )
    .await?;
    papers.set_status(id, PaperStatus::Ready, None).await?;
    run_questions(&service, topic, id, questions, &output).await
}

async fn run_questions(
    service: &AskService,
    topic: TopicId,
    id: PaperId,
    questions: Vec<(usize, Question)>,
    output: &Mutex<fs::File>,
) -> Result<usize, RunError> {
    let passages = PassageRepo::new(service.db.clone());
    let mut count = 0;
    for (index, question) in questions {
        let started = std::time::Instant::now();
        let result: Result<Prediction, RunError> = async {
            let (tx, mut rx) = mpsc::channel(64);
            let (run, (answer, sources, terminal, source_batches)) = tokio::join!(
                async {
                    let result = service
                        .run_benchmark(topic, question.question, id, &tx)
                        .await;
                    drop(tx);
                    result
                },
                async {
                    let mut answer = String::new();
                    let mut retrieved = Vec::new();
                    let mut source_batches = 0;
                    let mut terminal = None;
                    while let Some(event) = rx.recv().await {
                        match event {
                            AnswerEvent::Delta { text } => answer.push_str(&text),
                            AnswerEvent::Sources { sources } => {
                                source_batches += 1;
                                retrieved = sources.into_iter().map(|source| source.page).collect();
                            }
                            AnswerEvent::Completed {
                                outcome, citations, ..
                            } => terminal = Some((outcome, citations)),
                            _ => {}
                        }
                    }
                    (answer, retrieved, terminal, source_batches)
                }
            );
            let attempts = run?;
            let (outcome, citations) = terminal.ok_or("missing completion")?;
            if !matches!(outcome, Outcome::Answered | Outcome::NotFound) {
                return Err(format!("unexpected answer outcome {outcome:?}").into());
            }
            let mut retrieved_pages = BTreeSet::new();
            let mut cited_pages = BTreeSet::new();
            for source in sources {
                let (start, end) = source.split_once('\u{2013}').unwrap_or((&source, &source));
                retrieved_pages.extend(start.parse::<i64>()?..=end.parse::<i64>()?);
            }
            let cited: Vec<_> = citations
                .into_iter()
                .filter_map(|citation| citation.passage_id)
                .collect();
            for passage in passages.get_many(&cited).await? {
                cited_pages.extend(passage.page_start..=passage.page_end);
            }
            Ok(Prediction {
                index,
                latency_ms: started.elapsed().as_millis(),
                source_batches,
                checked_value: attempts
                    .last()
                    .filter(|_| outcome == Outcome::Answered)
                    .and_then(|attempt| attempt.checked_value.clone()),
                attempts: Some(attempts),
                outcome,
                answer,
                retrieved_pages: retrieved_pages.into_iter().collect(),
                cited_pages: cited_pages.into_iter().collect(),
            })
        }
        .await;
        match result {
            Ok(prediction) => {
                writeln!(
                    output.lock().await,
                    "{}",
                    serde_json::to_string(&prediction)?
                )?;
                count += 1;
            }
            Err(error) => {
                eprintln!("question {index} failed: {error}");
                record_failure(&mut *output.lock().await, index, "question")?;
            }
        }
    }
    Ok(count)
}

async fn replay_index(
    service: &AskService,
    topic: TopicId,
    cohort: &BTreeSet<usize>,
    questions: &[Question],
    output: &Mutex<fs::File>,
) -> Result<(), RunError> {
    let conversations = ConversationRepo::new(service.db.clone());
    let mut scopes = BTreeMap::new();
    for summary in conversations.list(topic).await? {
        let saved = conversations.get(summary.id).await?;
        if let ([paper], Some(first)) = (saved.scope_paper_ids.as_slice(), saved.messages.first())
            && first.role == MessageRole::User
            && let Some(previous) = scopes.insert(first.content.clone(), *paper)
            && previous != *paper
        {
            return Err("the saved index has ambiguous paper scopes".into());
        }
    }
    for &index in cohort {
        let question = questions.get(index).ok_or("invalid cohort index")?;
        let Some(&paper) = scopes.get(question.question.trim()) else {
            eprintln!("question {index} has no saved paper scope");
            record_failure(&mut *output.lock().await, index, "scope")?;
            continue;
        };
        run_questions(
            service,
            topic,
            paper,
            vec![(index, question.clone())],
            output,
        )
        .await?;
    }
    Ok(())
}

/// Produce page-level diagnostics using stored predictions and offline labels.
fn diagnostics(
    cohort: &BTreeSet<usize>,
    questions: &[Question],
    predictions: Vec<Prediction>,
) -> Result<serde_json::Value, RunError> {
    let mut by_index = BTreeMap::new();
    for prediction in predictions {
        let index = prediction.index;
        if index >= questions.len() {
            return Err(format!("out-of-range prediction for question {index}").into());
        }
        if cohort.contains(&index) && by_index.insert(index, prediction).is_some() {
            return Err(format!("duplicate prediction for question {index}").into());
        }
    }
    let (mut eligible, mut any, mut all, mut cited, mut refused, mut false_abstentions) =
        (0, 0, 0, 0, 0, 0);
    let (mut answered, mut failed, mut cited_all, mut answers_on_unanswerable) = (0, 0, 0, 0);
    let mut reasons = BTreeMap::new();
    let mut ranked = 0;
    let mut exact_hits = [0usize; 3];
    for &index in cohort {
        let question = questions.get(index).ok_or("invalid cohort index")?;
        let prediction = by_index.get(&index);
        let attempts = prediction
            .and_then(|p| p.attempts.as_deref())
            .unwrap_or_default();
        for attempt in attempts {
            *reasons.entry(&attempt.reason).or_insert(0usize) += 1;
        }
        match prediction.map(|p| p.outcome) {
            Some(Outcome::NotFound) => {
                refused += 1;
                false_abstentions += usize::from(question.answer_format != "None");
            }
            Some(Outcome::Answered) => {
                answered += 1;
                answers_on_unanswerable += usize::from(question.answer_format == "None");
            }
            Some(Outcome::Error | Outcome::RefusedBudget) => failed += 1,
            None => {}
        }
        if question.answer_format == "None" {
            continue;
        }
        let pages: Vec<i64> = serde_json::from_str::<Vec<i64>>(&question.evidence_pages)?
            .into_iter()
            .filter(|page| *page > 0)
            .collect();
        if pages.is_empty() {
            continue;
        }
        eligible += 1;
        if let Some(p) =
            prediction.filter(|p| matches!(p.outcome, Outcome::Answered | Outcome::NotFound))
        {
            any += usize::from(pages.iter().any(|page| p.retrieved_pages.contains(page)));
            all += usize::from(pages.iter().all(|page| p.retrieved_pages.contains(page)));
            // Compare fixed ranks in the first attempt only. Recovery must
            // not retroactively improve initial retrieval measurements.
            if let Some(first) = attempts.first() {
                ranked += 1;
                for (total, k) in exact_hits.iter_mut().zip([1, 3, 5]) {
                    *total += usize::from(
                        first
                            .page_ranges
                            .iter()
                            .take(k)
                            .any(|(start, end)| start == end && pages.contains(start)),
                    );
                }
            }
            if p.outcome == Outcome::Answered {
                cited += usize::from(pages.iter().any(|page| p.cited_pages.contains(page)));
                cited_all += usize::from(pages.iter().all(|page| p.cited_pages.contains(page)));
            }
        }
    }
    Ok(serde_json::json!({
        "attempts": reasons,
        "first_text_batch": {
            "eligible": ranked, "single_page_hit_at_1": exact_hits[0],
            "single_page_hit_at_3": exact_hits[1], "single_page_hit_at_5": exact_hits[2],
        },
        "selected": cohort.len(), "predictions": answered + refused,
        "answered": answered, "failed": failed, "cited_all_pages": cited_all,
        "answers_on_unanswerable": answers_on_unanswerable,
        "missing_predictions": cohort.len() - by_index.len(),
        "missing_question_ids": cohort.iter().filter(|index| !by_index.contains_key(index)).collect::<Vec<_>>(),
        "answerable_with_annotated_pages": eligible, "retrieved_any_page": any,
        "retrieved_all_pages": all, "cited_any_page": cited, "abstentions": refused,
        "false_abstentions": false_abstentions
    }))
}

fn groq_key() -> Result<String, RunError> {
    if let Ok(key) = std::env::var("GROQ_API_KEY")
        && !key.trim().is_empty()
    {
        return Ok(key);
    }
    fs::read_to_string(".env")?
        .lines()
        .filter_map(|line| {
            line.trim()
                .strip_prefix("export ")
                .unwrap_or(line)
                .split_once('=')
        })
        .rfind(|(name, _)| name.trim() == "GROQ_API_KEY")
        .map(|(_, value)| {
            value
                .split('#')
                .next()
                .unwrap_or_default()
                .trim()
                .trim_matches(['\'', '"'])
                .to_owned()
        })
        .filter(|key| !key.is_empty())
        .ok_or_else(|| "GROQ_API_KEY is missing".into())
}

fn read_predictions(path: &Path) -> Result<Vec<Prediction>, RunError> {
    let content = fs::read_to_string(path)?;
    Ok(content
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?)
}

#[tokio::main]
async fn main() -> Result<(), RunError> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [
        cmd,
        pdf,
        file,
        file_limit,
        pages,
        page_limit,
        text,
        text_limit,
    ] = args.as_slice()
        && cmd == "extract"
        && file == "--max-file-bytes"
        && pages == "--max-pages"
        && text == "--max-text-bytes"
    {
        let limits = Limits {
            max_file_bytes: file_limit.parse()?,
            max_pages: page_limit.parse()?,
            max_text_bytes: text_limit.parse()?,
        };
        let status = run_extract_child(Path::new(pdf), &limits, &mut std::io::stdout().lock());
        return if status == ExitCode::SUCCESS {
            Ok(())
        } else {
            Err("extract child could not write response".into())
        };
    }
    let root = PathBuf::from("data/benchmarks/mmlongbench-doc/official/data");
    let questions: Vec<Question> =
        serde_json::from_reader(BufReader::new(fs::File::open(root.join("samples.json"))?))?;
    let (cohort_file, run) = match args.as_slice() {
        [mode, cohort, predictions] if mode == "report" => (cohort, Err(predictions)),
        [mode, cohort, run, ..] if matches!(mode.as_str(), "local" | "groq" | "local-extracted" | "local-replay") => (cohort, Ok(run)),
        _ => return Err("use report COHORT PREDICTIONS, local COHORT RUN_DIR EMBED_PORT MODEL_PORT MODEL, local-extracted COHORT RUN_DIR EMBED_PORT MODEL_PORT MODEL EXTRACTION_JSON, local-replay COHORT RUN_DIR EMBED_PORT MODEL_PORT MODEL INDEX_DB, or groq COHORT RUN_DIR EMBED_PORT MAX_REQUESTS".into()),
    };
    let indices: Vec<usize> =
        serde_json::from_reader(BufReader::new(fs::File::open(cohort_file)?))?;
    let cohort = indices.iter().copied().collect::<BTreeSet<_>>();
    if indices.len() != cohort.len() {
        return Err("duplicate cohort index".into());
    }
    if cohort.is_empty() || cohort.last().is_some_and(|&index| index >= questions.len()) {
        return Err("cohort requires valid question indices".into());
    }
    let run_dir = match run {
        Err(path) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&diagnostics(
                    &cohort,
                    &questions,
                    read_predictions(Path::new(path))?
                )?)?
            );
            return Ok(());
        }
        Ok(dir) => Path::new(dir),
    };
    let supplied = match args.as_slice() {
        [mode, _, _, _, _, _, file] if mode == "local-extracted" => Some(Path::new(file)),
        _ => None,
    };
    let replay = match args.as_slice() {
        [mode, _, _, _, _, _, file] if mode == "local-replay" => Some(Path::new(file)),
        _ => None,
    };
    let normal_args = if supplied.is_some() || replay.is_some() {
        &args[..args.len() - 1]
    } else {
        args.as_slice()
    };
    let (embed_port, model_name, model, groq) = match normal_args {
        [mode, _, _, embed_port, limit] if mode == "groq" => {
            let limit: std::num::NonZeroUsize = limit.parse()?;
            let client = Arc::new(Groq::new(&groq_key()?, limit.get())?);
            (
                embed_port,
                groq::MODEL.to_owned(),
                client.clone() as Arc<dyn LanguageModel>,
                Some((client, limit.get())),
            )
        }
        [mode, _, _, embed_port, port, name]
            if matches!(mode.as_str(), "local" | "local-extracted" | "local-replay") =>
        {
            (
                embed_port,
                name.clone(),
                Arc::new(LocalLlama::new(port.parse()?)?) as Arc<dyn LanguageModel>,
                None,
            )
        }
        _ => return Err("invalid runner arguments".into()),
    };
    let embed_port = embed_port.parse()?;
    let embedder = Arc::new(LocalLlama::new(embed_port)?);
    let mut settings = Settings::default();
    settings.models.provider = ModelProvider::LlamaCpp;
    settings.models.local_model.clone_from(&model_name);
    settings.models.local_embedding_port = Some(embed_port);
    fs::create_dir(run_dir)?;
    let prediction_path = run_dir.join("predictions.jsonl");
    let output = Arc::new(Mutex::new(fs::File::create(&prediction_path)?));
    fs::write(
        run_dir.join("manifest.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "provider": args.first(), "model": model_name, "cohort": cohort,
            "embedding_model": settings.models.local_embedding_model,
            "embedding_port": embed_port, "groq_limit": groq.as_ref().map(|(_, limit)| limit),
            "supplied_extraction": supplied, "replayed_index": replay
        }))?,
    )?;
    let database = run_dir.join("run.sqlite");
    if let Some(index) = replay {
        if index.with_file_name("run.sqlite-wal").exists()
            || index.file_name() != Some("run.sqlite".as_ref())
        {
            return Err("use a closed benchmark run.sqlite file for replay".into());
        }
        fs::copy(index, &database)?;
    }
    let db = Db::open(&database)?;
    let topics = TopicRepo::new(db.clone());
    let topic = if replay.is_some() {
        let saved = topics.list().await?;
        let [topic] = saved.as_slice() else {
            return Err("expected one benchmark topic".into());
        };
        topic.id
    } else {
        topics
            .create(TopicName::new("MMLongBench-Doc")?, None)
            .await?
    };
    let service = AskService {
        db,
        model,
        embedder,
        settings: Arc::new(settings),
        key_configured: true,
        image_verifier: None,
    };
    if replay.is_some() {
        replay_index(&service, topic, &cohort, &questions, &output).await?;
    }
    let mut docs = BTreeMap::<String, Vec<_>>::new();
    for (index, question) in questions
        .iter()
        .enumerate()
        .filter(|(index, _)| replay.is_none() && cohort.contains(index))
    {
        docs.entry(question.doc_id.clone())
            .or_default()
            .push((index, question.clone()));
    }
    if supplied.is_some() && docs.len() != 1 {
        return Err("local-extracted requires a cohort from a single document".into());
    }
    for (doc, selected) in docs {
        let indices = selected.iter().map(|(i, _)| *i).collect::<Vec<_>>();
        if let Err(error) = run_document(
            service.clone(),
            topic,
            &doc,
            selected,
            &root.join("documents"),
            output.clone(),
            supplied,
        )
        .await
        {
            eprintln!("document {doc} failed: {error}");
            // A write failure can occur after partial success. Never append duplicate IDs.
            let saved = read_predictions(&prediction_path)?
                .into_iter()
                .map(|p| p.index)
                .collect::<BTreeSet<_>>();
            let mut writer = output.lock().await;
            for index in indices.into_iter().filter(|i| !saved.contains(i)) {
                record_failure(&mut writer, index, "document")?;
            }
        }
        if groq
            .as_ref()
            .is_some_and(|(client, _)| client.remaining() == 0)
        {
            break;
        }
    }
    drop(output);
    let mut report = diagnostics(&cohort, &questions, read_predictions(&prediction_path)?)?;
    if let Some((client, limit)) = groq {
        report["groq_requests_attempted"] = serde_json::json!(limit - client.remaining());
        let (input, output) = client.token_usage();
        report["groq_input_tokens"] = serde_json::json!(input);
        report["groq_output_tokens"] = serde_json::json!(output);
    }
    let report_json = serde_json::to_string_pretty(&report)?;
    fs::write(run_dir.join("diagnostics.json"), &report_json)?;
    println!("{report_json}");
    if report["predictions"] == 0 {
        return Err("run produced no predictions".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_broad_ranges_from_ranked_exact_locations() -> Result<(), RunError> {
        let q = Question {
            doc_id: "doc.pdf".into(),
            question: "Which?".into(),
            evidence_pages: "[5]".into(),
            answer_format: "Str".into(),
        };
        let rows = serde_json::from_value(serde_json::json!([
            {"index":0,"outcome":"answered","answer":"demo","retrieved_pages":[4,5,6],"cited_pages":[5],
             "attempts":[{"reason":"model_refusal","draft":"NOT_FOUND","passages":[1,2],"page_ranges":[[4,6],[7,7]]},
             {"reason":"accepted","draft":"demo [S1]","passages":[3],"page_ranges":[[5,5]]}]},
            {"index":1,"outcome":"not_found","answer":"","retrieved_pages":[5],"cited_pages":[],
             "attempts":[{"reason":"rejected_draft","draft":"No [S1]","passages":[1,2],"page_ranges":[[1,7],[5,5]]}]}
        ]))?;
        let report = diagnostics(&BTreeSet::from([0, 1]), &[q.clone(), q], rows)?;
        assert_eq!(report["retrieved_any_page"], 2);
        assert_eq!(report["first_text_batch"]["eligible"], 2);
        assert_eq!(report["first_text_batch"]["single_page_hit_at_1"], 0);
        assert_eq!(report["first_text_batch"]["single_page_hit_at_3"], 1);
        assert_eq!(report["attempts"]["model_refusal"], 1);
        assert_eq!(report["attempts"]["rejected_draft"], 1);
        Ok(())
    }

    #[test]
    fn errors_are_neither_predictions_nor_abstentions() -> Result<(), RunError> {
        let q = Question {
            doc_id: "test.pdf".into(),
            question: "What?".into(),
            evidence_pages: "[1,2]".into(),
            answer_format: "Str".into(),
        };
        let rows = serde_json::from_value(serde_json::json!([
            {"index":0,"outcome":"error","answer":"","retrieved_pages":[1],"cited_pages":[1]},
            {"index":1,"outcome":"answered","answer":"7","retrieved_pages":[1,2],"cited_pages":[1,2]}
        ]))?;
        let report = diagnostics(&BTreeSet::from([0, 1]), &[q.clone(), q], rows)?;
        assert_eq!(report["failed"], 1);
        assert_eq!(report["predictions"], 1);
        assert_eq!(report["missing_predictions"], 0);
        assert_eq!(report["abstentions"], 0);
        assert_eq!(report["retrieved_any_page"], 1);
        assert_eq!(report["cited_all_pages"], 1);
        Ok(())
    }

    #[test]
    fn missing_predictions_stay_in_coverage_denominator() -> Result<(), RunError> {
        let q = Question {
            doc_id: "doc.pdf".into(),
            question: "What?".into(),
            evidence_pages: "[1,2]".into(),
            answer_format: "Str".into(),
        };
        let row = Prediction {
            checked_value: None,
            index: 0,
            outcome: Outcome::NotFound,
            answer: String::new(),
            retrieved_pages: vec![2],
            cited_pages: vec![],
            latency_ms: 0,
            source_batches: 0,
            attempts: None,
        };
        let report = diagnostics(&BTreeSet::from([0, 1]), &[q.clone(), q], vec![row])?;
        assert_eq!(report["answerable_with_annotated_pages"], 2);
        assert_eq!(report["retrieved_any_page"], 1);
        assert_eq!(report["retrieved_all_pages"], 0);
        assert_eq!(report["missing_predictions"], 1);
        assert_eq!(report["false_abstentions"], 1);
        assert_eq!(report["answered"], 0);
        assert_eq!(report["cited_all_pages"], 0);
        Ok(())
    }
}
