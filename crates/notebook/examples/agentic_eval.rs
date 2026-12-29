//! Public QASPER diagnostic. Only explicit NVIDIA modes send inputs off machine.
#[path = "agentic_eval/chat.rs"]
mod chat;
#[path = "agentic_eval/identity.rs"]
mod identity;
#[path = "agentic_eval/images.rs"]
mod images;
#[path = "agentic_score/metrics.rs"]
mod metrics;
#[path = "agentic_eval/projection.rs"]
mod projection;
#[path = "agentic_eval/reader.rs"]
mod reader;
#[path = "agentic_eval/visuals.rs"]
mod visuals;
use domain::settings::Settings;
use domain::{
    dto::AnswerEvent,
    enums::{MetadataSource, Outcome, PaperStatus},
    ids::TopicId,
    values::TopicName,
};
use extract::pdf::{BlockKind, ExtractedDocument, ExtractedPage, TextBlock};
use ingest::{
    chunk::{ChunkConfig, chunk},
    embed::{EmbedConfig, embed_paper_local},
};
use llm::{
    local::LocalLlama,
    nvidia::{Nvidia, SuperMode},
    traits::{Embedder, LanguageModel},
};
use notebook::{
    agent::{AdaptiveMode, ExperimentOptions as AgentOptions, LookupPolicy},
    ask::AskService,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    error::Error,
    fs,
    io::Write,
    num::NonZeroU16,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use store::{
    db::Db,
    papers::{NewPaper, PaperRepo},
    passages::PassageRepo,
    topics::TopicRepo,
};
use tokio::sync::mpsc;

type RunError = Box<dyn Error + Send + Sync>;

struct Experiment {
    references: Arc<reader::References>,
    arm: &'static str,
    run: Option<serde_json::Value>,
    parser: Option<Arc<Nvidia>>,
    lookup: Option<LookupPolicy>,
    adaptive: AdaptiveMode,
    decision_reviewer: Option<Arc<dyn llm::nvidia::decision::DecisionScorer>>,
}

struct Output {
    paper: String,
    predictions: fs::File,
    attempts: Option<fs::File>,
    excluded: usize,
    indexing: bool,
}

impl Output {
    fn record(
        &mut self,
        experiment: Option<&Experiment>,
        id: &str,
        status: &str,
        timing: &serde_json::Value,
    ) -> Result<(), RunError> {
        if let (Some(file), Some(e)) = (&mut self.attempts, experiment) {
            let event = serde_json::json!({"run":e.run, "paper":self.paper, "question_id":id, "status":status,
                "timestamp_ns":time::OffsetDateTime::now_utc().unix_timestamp_nanos().to_string(), "timing":timing});
            writeln!(file, "{event}")?;
            file.flush()?;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct Article {
    title: String,
    #[serde(rename = "abstract")]
    summary: String,
    full_text: Vec<Section>,
    #[serde(default)]
    figures_and_tables: Vec<Figure>,
    qas: Vec<Question>,
}
#[derive(Deserialize)]
struct Figure {
    file: String,
    caption: String,
}

// Public evaluation only. Accept reviewed transcripts from a trusted
// directory keyed by the paper and original QASPER table image.
fn add_tables(paper: &str, article: &mut Article) -> Result<(), RunError> {
    if !paper.bytes().all(|c| c.is_ascii_digit() || c == b'.') || paper.starts_with('.') {
        return Err("invalid paper id".into());
    }
    let root = PathBuf::from("data/benchmarks/024-eval/test_figures_and_tables").join(paper);
    let before = article.full_text.len();
    for figure in &article.figures_and_tables {
        if !figure.file.contains("-Table")
            || !figure.file.ends_with(".png")
            || !figure
                .file
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'.' | b'_'))
        {
            continue;
        }
        let path = root.join(format!("{}.txt", figure.file));
        if !path.try_exists()? {
            continue;
        }
        if fs::symlink_metadata(&path)?.file_type().is_symlink()
            || fs::metadata(&path)?.len() > 64 * 1024
        {
            return Err("invalid table transcript".into());
        }
        let transcript = fs::read_to_string(path)?;
        if transcript.trim().is_empty() {
            return Err("empty table transcript".into());
        }
        eprintln!("Adding table {}", figure.file);
        article.full_text.push(Section {
            section_name: Some(figure.caption.clone()),
            paragraphs: vec![format!("{}\n{}", figure.caption, transcript.trim())],
        });
    }
    if article.full_text.len() == before {
        return Err("no reviewed table transcripts for this paper".into());
    }
    Ok(())
}

#[derive(Deserialize)]
struct Section {
    section_name: Option<String>,
    paragraphs: Vec<String>,
}
#[derive(Deserialize)]
struct Question {
    question_id: String,
    question: String,
}
#[derive(Serialize, Deserialize)]
struct Prediction {
    question_id: String,
    predicted_answer: String,
    predicted_evidence: Vec<String>,
    raw_answer: String,
    outcome: Outcome,
    trace: serde_json::Value,
}

fn strip_markers(mut text: &str) -> String {
    let mut clean = String::new();
    while let Some((before, after)) = text.split_once("[S") {
        clean.push_str(before);
        if let Some((number, rest)) = after.split_once(']')
            && !number.is_empty()
            && number.bytes().all(|byte| byte.is_ascii_digit())
        {
            text = rest;
        } else {
            clean.push_str("[S");
            text = after;
        }
    }
    clean.push_str(text);
    clean
}

type Paragraph = (i64, i64, String);

fn document(
    summary: String,
    sections: Vec<Section>,
    figures: &[Figure],
) -> Result<(ExtractedDocument, Vec<Paragraph>), RunError> {
    let mut blocks = Vec::new();
    let mut index = Vec::new();
    let mut offset = 0;
    let sections = std::iter::once(Section {
        section_name: Some("Abstract".into()),
        paragraphs: vec![summary],
    })
    .chain(sections);
    for section in sections {
        let heading = section.section_name.as_deref().unwrap_or_default().trim();
        if !heading.is_empty() {
            blocks.push(TextBlock {
                text: heading.into(),
                kind: BlockKind::Heading { level: 1 },
            });
            offset += i64::try_from(heading.chars().count())? + 2;
        }
        for paragraph in section.paragraphs {
            let text = paragraph.trim();
            if !text.is_empty() {
                blocks.push(TextBlock {
                    text: text.into(),
                    kind: BlockKind::Body,
                });
                let end = offset + i64::try_from(text.chars().count())?;
                let label = figures
                    .iter()
                    .find(|fig| {
                        fig.caption.trim() == heading && text.starts_with(&format!("{heading}\n"))
                    })
                    .map_or(paragraph, |fig| format!("FLOAT SELECTED: {}", fig.caption));
                index.push((offset, end, label));
                offset = end + 2;
            }
        }
    }
    let doc = ExtractedDocument {
        info: Default::default(),
        page_count: 1,
        pages: vec![ExtractedPage { number: 1, blocks }],
        reference_start: None,
    };
    Ok((doc, index))
}

async fn run_paper(
    mut service: AskService,
    visual_key: Option<&str>,
    topic: TopicId,
    article: Article,
    output: &mut Output,
    deadline: Instant,
    experiment: Option<&Experiment>,
) -> Result<usize, RunError> {
    let papers = PaperRepo::new(service.db.clone());
    let passages = PassageRepo::new(service.db.clone());
    let id = papers
        .insert(NewPaper::new(
            article.title,
            PaperStatus::Processing,
            MetadataSource::Pdf,
        ))
        .await?;
    TopicRepo::new(service.db.clone())
        .add_paper(topic, id)
        .await?;
    let (mut doc, index) = document(
        article.summary,
        article.full_text,
        &article.figures_and_tables,
    )?;
    let labels = if let Some(key) = visual_key {
        images::Figures::attach(
            &mut service,
            id,
            key,
            &article.figures_and_tables,
            &mut doc,
            experiment.as_ref().and_then(|e| e.parser.clone()),
        )?
    } else {
        BTreeMap::new()
    };
    passages
        .replace_for_paper(id, chunk(&doc, &ChunkConfig::default())?)
        .await?;
    let arm = experiment.as_ref().map_or("", |e| e.arm);
    if !matches!(
        arm,
        "route-reader-full" | "route-reader-reference" | "route-reader-keyword"
    ) {
        let (embedded, timing) = llm::timing::capture(tokio::time::timeout_at(
            deadline.into(),
            embed_paper_local(
                service.embedder.as_ref(),
                &passages,
                id,
                &EmbedConfig {
                    model: service
                        .settings
                        .models
                        .local_vector_model()
                        .ok_or("missing vector model")?
                        .to_owned(),
                },
            ),
        ))
        .await;
        if let (Some(file), Some(e)) = (&mut output.attempts, experiment) {
            let event = serde_json::json!({"run":e.run,"paper":output.paper,"status":if matches!(embedded,Ok(Ok(_))) {"indexed"}else{"index_failed"},"timing":timing});
            writeln!(file, "{event}")?;
            file.flush()?;
            eprintln!("index timing {}", event["timing"]);
        }
        embedded??;
    }
    papers.set_status(id, PaperStatus::Ready, None).await?;

    output.indexing = false;
    let mut count = 0;
    for question in article.qas {
        let traced = experiment.filter(|e| e.arm.starts_with("route-"));
        if Instant::now() >= deadline {
            output.record(
                traced,
                &question.question_id,
                "session_deadline",
                &serde_json::Value::Null,
            )?;
            continue;
        }
        let context = match traced
            .map(|e| e.references.context(arm, &question.question_id, &index))
            .transpose()
        {
            Ok(context) => context.flatten(),
            Err(reason) => {
                output.record(
                    traced,
                    &question.question_id,
                    reason,
                    &serde_json::Value::Null,
                )?;
                output.excluded += 1;
                eprintln!("question {} excluded: {reason}", question.question_id);
                continue;
            }
        };
        output.record(
            traced,
            &question.question_id,
            "started",
            &serde_json::Value::Null,
        )?;
        let started = Instant::now();
        eprintln!("question {} started", question.question_id);
        // Keep the nested provider, channel and trace futures off the Windows main stack.
        let turn = Box::pin(async {
            let (tx, mut rx) = mpsc::channel(64);
            let options = AgentOptions {
                deadline: if experiment.is_some() {
                    deadline.min(started + Duration::from_secs(300))
                } else {
                    deadline
                },
                reviewer: None,
                lookup: experiment.as_ref().and_then(|e| e.lookup.clone()),
                decision_reviewer: experiment
                    .as_ref()
                    .and_then(|e| e.decision_reviewer.clone()),
                adaptive: experiment.as_ref().map(|e| e.adaptive).unwrap_or_default(),
                progress: |stage| eprintln!("  {stage}"),
            };
            let (run, (raw_answer, finished, first_visible_ms)) = tokio::join!(
                async {
                    let result = Box::pin(service.run_agentic(
                        topic,
                        question.question.clone(),
                        vec![id],
                        options,
                        &tx,
                    ))
                    .await;
                    drop(tx);
                    result
                },
                async {
                    let mut raw = String::new();
                    let mut finished = None;
                    let mut first_visible_ms = None;
                    while let Some(event) = rx.recv().await {
                        match event {
                            AnswerEvent::Delta { text } => {
                                if !text.is_empty() {
                                    first_visible_ms
                                        .get_or_insert_with(|| started.elapsed().as_millis());
                                }
                                raw.push_str(&text);
                            }
                            AnswerEvent::Completed {
                                outcome,
                                citations,
                                flags,
                            } => finished = Some((outcome, citations, flags)),
                            _ => {}
                        }
                    }
                    (raw, finished, first_visible_ms)
                }
            );
            run?;
            let (outcome, citations, flags) = finished.ok_or("missing completion")?;
            let predicted_answer = match outcome {
                Outcome::Answered => strip_markers(&raw_answer).trim().to_owned(),
                Outcome::NotFound => "Unanswerable".into(),
                other => return Err(format!("unexpected answer outcome {other:?}").into()),
            };
            let mut evidence = BTreeSet::new();
            for citation in &citations {
                if let Some(passage_id) = citation.passage_id {
                    let passage = passages.get(passage_id).await?;
                    if passage.page_start > 1 {
                        if let Ok(page) = u32::try_from(passage.page_start)
                            && let Some(label) = labels.get(&page)
                        {
                            evidence.insert(label.clone());
                        }
                        continue;
                    }
                    for (start, end, paragraph) in &index {
                        let overlap =
                            (*end).min(passage.char_end) - (*start).max(passage.char_start);
                        if overlap > 0
                            && 2 * overlap
                                >= (end - start).min(passage.char_end - passage.char_start)
                        {
                            evidence.insert(paragraph.clone());
                        }
                    }
                }
            }
            Ok(Prediction {
                question_id: question.question_id.clone(),
                predicted_answer,
                predicted_evidence: evidence.into_iter().collect(),
                raw_answer,
                outcome,
                trace: serde_json::json!({
                    "elapsed_ms":started.elapsed().as_millis(), "first_visible_ms":first_visible_ms,
                    "question":question.question,"citations":citations,"partial":flags.contains(&domain::enums::AnswerFlag::PartialAnswer)
                }),
            })
        });
        let run = notebook::agent::diagnostics::capture(Box::pin(llm::timing::capture(turn)));
        let ((result, timing), diagnostics): ((Result<Prediction, RunError>, _), _) =
            if let Some(context) = context {
                notebook::agent::diagnostics::with_reader(
                    context,
                    notebook::agent::diagnostics::with_replay(run),
                )
                .await
            } else if traced.is_some() {
                notebook::agent::diagnostics::with_replay(run).await
            } else {
                run.await
            };
        let timing = serde_json::to_value(timing)?;
        eprintln!("timing {} {timing}", question.question_id);
        match result {
            Ok(mut prediction) => {
                if let Some(e) = traced {
                    prediction.trace["arm"] = serde_json::json!(e.arm);
                    prediction.trace["run"] = serde_json::json!(e.run);
                    prediction.trace["paragraphs"] = serde_json::json!(index);
                }
                prediction.trace["decisions"] = serde_json::Value::Array(diagnostics);
                if traced.is_some_and(|e| !matches!(e.arm, "route-parse" | "route-vision")) {
                    let outcome = if prediction.outcome == Outcome::Answered {
                        "answered"
                    } else {
                        "not_found"
                    };
                    match projection::project(&prediction.trace, outcome) {
                        Ok(mapped) => prediction.predicted_evidence = mapped,
                        Err(reason) => {
                            output.record(
                                traced,
                                &question.question_id,
                                "projection_error",
                                &timing,
                            )?;
                            eprintln!(
                                "question {} projection failed: {reason}",
                                question.question_id
                            );
                            continue;
                        }
                    }
                    prediction.trace["projection"] = serde_json::json!("spans-v1");
                }
                prediction.trace["timing"] = timing;
                writeln!(
                    output.predictions,
                    "{}",
                    serde_json::to_string(&prediction)?
                )?;
                count += 1;
                output.predictions.flush()?;
                output.record(
                    traced,
                    &question.question_id,
                    "saved",
                    &prediction.trace["timing"],
                )?;
                eprintln!(
                    "Saved prediction {} in {:?}",
                    prediction.question_id,
                    started.elapsed()
                );
            }
            Err(error) => {
                let reason = diagnostics.iter().find_map(|v| v["excluded"].as_str());
                output.record(
                    traced,
                    &question.question_id,
                    reason.unwrap_or("failed"),
                    &timing,
                )?;
                if reason.is_some() {
                    output.excluded += 1;
                }
                if traced.is_none() {
                    eprintln!(
                        "decisions {} {}",
                        question.question_id,
                        serde_json::to_string(&diagnostics)?
                    );
                }
                eprintln!(
                    "question {} failed: {error} elapsed_ms={}",
                    question.question_id,
                    started.elapsed().as_millis()
                );
            }
        }
    }
    Ok(count)
}

#[tokio::main]
async fn main() -> Result<(), RunError> {
    let root = PathBuf::from("data/benchmarks/qasper");
    let mut args = std::env::args().skip(1).peekable();
    if args.next_if(|arg| arg == "--compare").is_some() {
        return chat::compare::run(args);
    }
    if args.next_if(|arg| arg == "--chat").is_some() {
        return Box::pin(chat::run(args)).await;
    }
    let offset: usize = args.next().ok_or("missing paper offset")?.parse()?;
    let limit: usize = args.next().ok_or("missing paper count")?.parse()?;
    let seconds: u64 = args
        .next()
        .ok_or("missing remaining session seconds")?
        .parse()?;
    let deadline = Instant::now()
        .checked_add(Duration::from_secs(seconds))
        .ok_or("invalid deadline")?;
    let mut args = args.peekable();
    let requested = identity::split(&mut args)?;
    let mut mode = args.next();
    let routing = mode.as_deref().is_some_and(|m| m.starts_with("route-"));
    let split = if routing {
        requested.unwrap_or("dev")
    } else if requested.is_some() {
        return Err("explicit splits require a route-* mode".into());
    } else {
        "test"
    };
    if split != "test" && matches!(mode.as_deref(), Some("route-vision" | "route-parse")) {
        return Err("image fixtures require explicit --split test".into());
    }
    let variant = match mode.as_deref() {
        Some("route-reader-retrieved") => Some(("route-reader-retrieved", SuperMode::Audited)),
        Some("route-reader-keyword") => Some(("route-reader-keyword", SuperMode::Audited)),
        Some("route-reader-reference") => Some(("route-reader-reference", SuperMode::Audited)),
        Some("route-reader-full") => Some(("route-reader-full", SuperMode::Audited)),
        Some("route-control") => Some(("route-control", SuperMode::Audited)),
        Some("route-witness") => Some(("route-witness", SuperMode::Audited)),
        Some("route-worker") => Some(("route-worker", SuperMode::Audited)),
        Some("route-parse") => Some(("route-parse", SuperMode::Audited)),
        Some("route-vision") => Some(("route-vision", SuperMode::Audited)),
        Some("route-shadow") => Some(("route-shadow", SuperMode::Audited)),
        Some("route-directed") => Some(("route-directed", SuperMode::Audited)),
        Some("decision-review") => Some(("decision-review", SuperMode::Audited)),
        Some("recovery") => Some(("recovery", SuperMode::Audited)),
        Some("recovery-vision") => Some(("recovery-vision", SuperMode::Audited)),
        Some("profile") => Some(("profile", SuperMode::Standard)),
        Some("review") => Some(("review", SuperMode::FastReview)),
        Some("draft") => Some(("draft", SuperMode::FastDraft)),
        Some("both") => Some(("both", SuperMode::FastBoth)),
        Some("adaptive") => Some(("adaptive", SuperMode::Adaptive)),
        Some("adaptive2") => Some(("adaptive2", SuperMode::Audited)),
        Some("adaptive2-repair") => Some(("adaptive2-repair", SuperMode::Audited)),
        _ => None,
    };
    if variant.is_some() {
        mode = Some("nvidia-super".into());
    }
    let super_model = matches!(
        mode.as_deref(),
        Some("nvidia-super" | "nvidia-super-tables")
    );
    let (nvidia, tables) = match mode.as_deref() {
        Some("nvidia" | "nvidia-super") => (true, false),
        Some("nvidia-tables" | "nvidia-super-tables") => (true, true),
        None => (false, false),
        _ => {
            return Err(
                "expected nvidia[-super][-tables], profile, review, draft, both, adaptive, adaptive2, adaptive2-repair, recovery, recovery-vision, decision-review, route-{control,witness,worker,shadow,directed,vision,parse} or route-reader-{retrieved,keyword,reference,full}".into(),
            );
        }
    };
    let selected = args.next();
    if selected.as_ref().is_some_and(|id| {
        (!tables && variant.is_none())
            || id.len() != 40
            || !id.bytes().all(|b| b.is_ascii_hexdigit())
    }) || args.next().is_some()
    {
        return Err(
            "only table probes and performance experiments accept one full question ID".into(),
        );
    }
    let suffix = selected
        .as_ref()
        .map_or_else(String::new, |id| format!("-{id}"));
    let path = if let Some((label, _)) = variant {
        let dir = if label.starts_with("route-") {
            PathBuf::from("data/benchmarks/029-eval").join(split)
        } else if label == "decision-review" {
            PathBuf::from("data/benchmarks/027-eval")
        } else {
            PathBuf::from("data/benchmarks/026-eval")
        };
        fs::create_dir_all(&dir)?;
        dir.join(format!("{label}-{offset}-{limit}{suffix}.jsonl"))
    } else if nvidia {
        let dir = PathBuf::from("data/benchmarks/026-eval");
        fs::create_dir_all(&dir)?;
        let prefix = match (super_model, tables) {
            (true, true) => "super-tables",
            (true, false) => "super",
            (false, true) => "tables",
            (false, false) => "ultra",
        };
        dir.join(format!("{prefix}-{offset}-{limit}{suffix}.jsonl"))
    } else {
        root.join(format!("agent-026-{offset}-{limit}.jsonl"))
    };
    let corpus = identity::corpus(split);
    let references = Arc::new(reader::References::load(
        variant.map_or("", |(label, _)| label),
        split,
        &corpus,
    )?);
    let run = if let Some((arm, _)) = variant.filter(|(arm, _)| arm.starts_with("route-")) {
        let executable = identity::fingerprint(&std::env::current_exe()?)?;
        let dataset = identity::fingerprint(&corpus)?;
        let identity =
            serde_json::json!({"arm":arm,"split":split,"executable":executable,"dataset":dataset});
        eprintln!("run {identity}");
        Some(identity)
    } else {
        None
    };
    let articles: BTreeMap<String, Article> =
        serde_json::from_reader(std::io::BufReader::new(fs::File::open(&corpus)?))?;
    let mut articles = articles
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect::<BTreeMap<_, _>>();
    if articles.len() != limit {
        return Err("not enough papers".into());
    }
    if let Some(id) = selected {
        for article in articles.values_mut() {
            article.qas.retain(|q| q.question_id == id);
        }
        if articles.values().filter(|a| !a.qas.is_empty()).count() != 1 {
            return Err("unknown question ID in the selected papers".into());
        }
    }
    let total: usize = articles.values().map(|paper| paper.qas.len()).sum();
    let mut prior = HashSet::new();
    if path.exists() {
        let ids: HashSet<_> = articles
            .values()
            .flat_map(|paper| paper.qas.iter().map(|q| q.question_id.as_str()))
            .collect();
        for line in fs::read_to_string(&path)?.lines() {
            let row = serde_json::from_str::<Prediction>(line)?;
            if let Some(expected) = &run
                && (row.trace["run"] != *expected || row.trace["arm"] != expected["arm"])
            {
                return Err("checkpoint build, corpus or arm mismatch. Archive the old file before starting a new run".into());
            }
            if !ids.contains(row.question_id.as_str()) || !prior.insert(row.question_id) {
                return Err("foreign or duplicate checkpoint".into());
            }
        }
    }
    for article in articles.values_mut() {
        article
            .qas
            .retain(|question| !prior.contains(&question.question_id));
    }
    let mut settings = Settings::default();
    if super_model {
        settings.models.nvidia_model = domain::settings::NvidiaModel::Super;
    }
    settings.models.provider = if nvidia {
        domain::settings::ModelProvider::Nvidia
    } else {
        domain::settings::ModelProvider::LlamaCpp
    };
    let model_port = NonZeroU16::new(18421).ok_or("invalid model port")?;
    settings.models.local_port = model_port;
    let embedding_port = NonZeroU16::new(18420).ok_or("invalid benchmark embedding port")?;
    settings.models.local_embedding_port = Some(embedding_port);
    settings.models.local_model = "qwen2.5-7b-instruct-q4-k-m".to_owned();
    settings.models.local_embedding_model = "qwen3-embedding-0.6b-q8".to_owned();
    let db = Db::open_in_memory()?;
    let settings = Arc::new(settings);
    let topic = TopicRepo::new(db.clone())
        .create(
            TopicName::new(&format!(
                "QASPER {split} {}",
                time::OffsetDateTime::now_utc().unix_timestamp_nanos()
            ))?,
            None,
        )
        .await?;
    let mut lookup = None;
    let mut parser = None;
    let mut decision_reviewer: Option<Arc<dyn llm::nvidia::decision::DecisionScorer>> = None;
    let (model, embedder): (Arc<dyn LanguageModel>, Arc<dyn Embedder>) = if nvidia {
        let client = Arc::new(
            Nvidia::new(Some(&std::env::var("NVIDIA_API_KEY")?))?
                .with_super_mode(variant.map(|(_, mode)| mode).unwrap_or_default()),
        );
        if variant.is_some_and(|(label, _)| label == "decision-review") {
            decision_reviewer = Some(client.clone());
        }
        lookup = match variant.map(|(name, _)| name) {
            Some("route-worker") => Some(LookupPolicy::Lightning),
            Some("route-shadow") => Some(LookupPolicy::Shadow(client.clone())),
            Some("route-directed") => Some(LookupPolicy::Directed(client.clone())),
            _ => None,
        };
        if variant.is_some_and(|(name, _)| name == "route-parse") {
            parser = Some(client.clone());
        }
        (client.clone(), client)
    } else {
        (
            Arc::new(LocalLlama::new(model_port)?),
            Arc::new(LocalLlama::new(embedding_port)?),
        )
    };
    let service = AskService {
        db,
        settings,
        model,
        embedder,
        key_configured: true,
        image_verifier: None,
    };
    let open = |path: &std::path::Path| fs::OpenOptions::new().create(true).append(true).open(path);
    let attempts_path = path.with_extension("attempts.jsonl");
    if routing && attempts_path.try_exists()? {
        use std::io::BufRead;
        for line in std::io::BufReader::new(fs::File::open(&attempts_path)?).lines() {
            let event: serde_json::Value = serde_json::from_str(&line?)?;
            if event.get("run") != run.as_ref() {
                return Err(
                    "attempt history mismatch. Archive both files before restarting".into(),
                );
            }
        }
    }
    let mut output = Output {
        paper: String::new(),
        predictions: open(&path)?,
        attempts: routing.then(|| open(&attempts_path)).transpose()?,
        excluded: 0,
        indexing: false,
    };
    let mut complete = prior.len();
    eprintln!("Scorable predictions: {complete}/{total}");
    for (id, mut article) in articles {
        if article.qas.is_empty() {
            continue;
        }
        if tables {
            add_tables(&id, &mut article)?;
        }
        output.paper.clone_from(&id);
        let pending: Vec<_> = article.qas.iter().map(|q| q.question_id.clone()).collect();
        let experiment = variant.map(|(label, mode)| Experiment {
            references: references.clone(),
            arm: label,
            run: run.clone(),
            parser: parser.clone(),
            lookup: lookup.clone(),
            decision_reviewer: decision_reviewer.clone(),
            adaptive: match mode {
                SuperMode::Adaptive => AdaptiveMode::Original,
                SuperMode::Audited if label == "adaptive2-repair" => AdaptiveMode::Repair,
                SuperMode::Audited if label == "route-witness" || lookup.is_some() => {
                    AdaptiveMode::Witness
                }
                SuperMode::Audited => AdaptiveMode::Audited,
                _ => AdaptiveMode::Off,
            },
        });
        if Instant::now() >= deadline {
            for q in pending {
                output.record(
                    experiment.as_ref(),
                    &q,
                    "session_deadline",
                    &serde_json::Value::Null,
                )?;
            }
            continue;
        }
        output.indexing = true;
        eprintln!("Indexing {id}");
        match run_paper(
            service.clone(),
            (variant.is_some_and(|(name, _)| {
                matches!(name, "recovery-vision" | "route-parse" | "route-vision")
            }))
            .then_some(id.as_str()),
            topic,
            article,
            &mut output,
            deadline,
            experiment.as_ref(),
        )
        .await
        {
            Ok(count) => complete += count,
            Err(error) if output.indexing => {
                eprintln!("paper {id} failed: {error}");
                for q in pending {
                    output.record(
                        experiment.as_ref(),
                        &q,
                        "paper_error",
                        &serde_json::Value::Null,
                    )?;
                }
            }
            Err(error) => return Err(error),
        }
        eprintln!(
            "Scorable predictions: {complete}/{total} excluded={}",
            output.excluded
        );
    }
    if complete == 0 || complete + output.excluded != total {
        return Err(format!("Incomplete predictions: {complete}/{total}").into());
    }
    Ok(())
}
