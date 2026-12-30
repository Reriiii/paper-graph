#[path = "audit.rs"]
mod audit;
#[path = "compare.rs"]
pub(super) mod compare;
// Bounded QASPER dev diagnostics through the normal single-paper chat policy.
use super::{Article, Paragraph, RunError, document, identity, metrics, visuals};
use domain::{
    dto::{AnswerEvent, CitationView},
    enums::{MetadataSource, PaperStatus},
    ids::{PaperId, TopicId},
    settings::{
        BGE_M3, ChatEmbedding, ChatReranker, ChatRetrieval, ModelProvider, NVIDIA_EMBED,
        NVIDIA_RERANK, NvidiaModel, Settings,
    },
    values::TopicName,
};
use ingest::{
    chunk::{ChunkConfig, chunk, full_text},
    embed::{EmbedConfig, embed_paper_local},
    pipeline::StageError,
};
use llm::{bge::BgeCohere, nvidia::Nvidia};
use notebook::{agent::diagnostics, ask::AskService};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{IsTerminal, Write},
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

const DEV: &str = "2ae7ee62a65b1c4225791c70de80c2aad4e8998cf1fd4f09a53103db4f21af93";
const USAGE: &str = "agentic_eval --chat [--offset 0] [--timeout 140] (--free-nvidia [--keyword | --local-retrieval] --limit 1..200 | --limit 1..50 [--visuals | --replay FILE.jsonl])";

fn chat_limit(free_nvidia: bool) -> usize {
    if free_nvidia { 200 } else { 50 }
}

struct Options {
    limit: usize,
    offset: usize,
    timeout: u64,
    replay: Option<PathBuf>,
    visuals: bool,
    free_nvidia: bool,
    keyword: bool,
    local: bool,
}

impl Options {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, RunError> {
        let mut o = Self {
            limit: 0,
            offset: 0,
            timeout: 140,
            replay: None,
            visuals: false,
            free_nvidia: false,
            keyword: false,
            local: false,
        };
        while let Some(flag) = args.next() {
            if flag == "--local-retrieval" {
                o.local = true;
                continue;
            }
            if flag == "--keyword" {
                o.keyword = true;
                continue;
            }
            if flag == "--free-nvidia" {
                o.free_nvidia = true;
                continue;
            }
            if flag == "--visuals" {
                o.visuals = true;
                continue;
            }
            let value = args.next().ok_or(USAGE)?;
            match flag.as_str() {
                "--limit" => o.limit = value.parse()?,
                "--offset" => o.offset = value.parse()?,
                "--timeout" => o.timeout = value.parse()?,
                "--replay" => o.replay = Some(value.into()),
                _ => return Err(USAGE.into()),
            }
        }
        if (o.visuals && o.replay.is_some())
            || (o.keyword && !o.free_nvidia)
            || (o.local && (!o.free_nvidia || o.keyword))
            || (o.free_nvidia && (o.visuals || o.replay.is_some()))
            || !(1..=chat_limit(o.free_nvidia)).contains(&o.limit)
            || !(1..=300).contains(&o.timeout)
        {
            return Err(USAGE.into());
        }
        Ok(o)
    }
}

#[derive(Default)]
struct Stats {
    done: usize,
    answered: usize,
    refused: usize,
    timeouts: usize,
    errors: usize,
    mapping_errors: usize,
    keyword_questions: usize,
    local_questions: usize,
    local_reranks: usize,
    raw_evidence: f64,
    categories: BTreeMap<String, usize>,
    locations: BTreeMap<String, usize>,
    answer: f64,
    evidence: f64,
}

impl Stats {
    fn record(&mut self, status: &str, scores: [f64; 2]) {
        self.done += 1;
        match status {
            "answered" => self.answered += 1,
            "not_found" => self.refused += 1,
            "timeout" | "index_timeout" => {
                self.timeouts += 1;
                return;
            }
            _ => {
                self.errors += 1;
                return;
            }
        }
        self.answer += scores[0] * 100.;
        self.evidence += scores[1] * 100.;
    }

    fn scores(&self, n: usize) -> Value {
        if n == 0 {
            return Value::Null;
        }
        json!({"answer_f1":self.answer/n as f64,"evidence_f1":self.evidence/n as f64})
    }

    fn summary(&self, total: usize) -> Value {
        let valid = self.answered + self.refused;
        json!({"planned":total,"processed":self.done,"keyword_questions":self.keyword_questions,"local_questions":self.local_questions,"local_reranks":self.local_reranks,"categories":self.categories,"reference_locations":self.locations,"raw_evidence_f1":self.raw_evidence / total as f64,"scored":valid,"answered":self.answered,
            "refused":self.refused,"timeouts":self.timeouts,"errors":self.errors,"mapping_errors":self.mapping_errors,
            "completed_only":self.scores(valid),"full_slice":self.scores(total)})
    }

    fn bar(&self, total: usize, phase: &str, seconds: u64) -> String {
        let n = self.done * 16 / total;
        let denom = self.done.max(1) as f64;
        format!(
            "[{}{}] {}/{} A-F1:{:.1} E-F1:{:.1} ok:{} ref:{} TO:{} err:{} {phase} {seconds}s",
            "#".repeat(n),
            "-".repeat(16 - n),
            self.done,
            total,
            self.answer / denom,
            self.evidence / denom,
            self.answered,
            self.refused,
            self.timeouts,
            self.errors
        )
    }
}

struct Monitor {
    events: fs::File,
    stats: Stats,
    total: usize,
}

impl Monitor {
    fn event(
        &mut self,
        id: &str,
        phase: &str,
        start: Instant,
        details: Value,
    ) -> Result<(), RunError> {
        let line = json!({(if phase.starts_with("Index") { "paper" } else { "question_id" }):id,"stage":phase,"elapsed_ms":start.elapsed().as_millis(),
            "unix_ms":time::OffsetDateTime::now_utc().unix_timestamp_nanos()/1_000_000,"details":details});
        writeln!(self.events, "{line}")?;
        self.events.flush()?;
        let bar = self.stats.bar(self.total, phase, start.elapsed().as_secs());
        if std::io::stderr().is_terminal() {
            eprint!("\r{bar:<106}");
        } else {
            eprintln!("{bar}");
        }
        Ok(())
    }
}

fn key(name: &str) -> Result<String, RunError> {
    let key = std::env::var(name).ok().or_else(|| {
        fs::read_to_string(".env").ok()?.lines().find_map(|line| {
            let (k, v) = line.trim().trim_start_matches("export ").split_once('=')?;
            (k.trim() == name).then(|| {
                v.split(" #")
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .trim_matches(['\'', '"'])
                    .to_owned()
            })
        })
    });
    key.filter(|v| !v.trim().is_empty())
        .ok_or_else(|| format!("Missing {name} in environment or .env").into())
}

async fn service(
    model: Arc<dyn super::LanguageModel>,
    embedder: Arc<dyn super::Embedder>,
    free_nvidia: bool,
) -> Result<(AskService, TopicId), RunError> {
    let db = Db::open_in_memory()?;
    let topic = TopicRepo::new(db.clone())
        .create(TopicName::new("QASPER dev")?, None)
        .await?;
    let mut settings = Settings::default();
    settings.models.provider = ModelProvider::Nvidia;
    settings.models.nvidia_model = NvidiaModel::Super;
    settings.models.free_only = free_nvidia;
    settings.models.bge_cohere = !free_nvidia;
    settings.retrieval.passages_per_answer = 10;
    Ok((
        AskService {
            db,
            settings: Arc::new(settings),
            model,
            embedder,
            key_configured: true,
            image_verifier: None,
        },
        topic,
    ))
}

fn use_local(service: &mut AskService, keyword: bool) {
    let settings = Arc::make_mut(&mut service.settings);
    settings.retrieval.chat = Some(ChatRetrieval {
        embedding: if keyword {
            ChatEmbedding::Keyword
        } else {
            ChatEmbedding::Sparse
        },
        reranker: if keyword {
            ChatReranker::Off
        } else {
            ChatReranker::Local
        },
        ..ChatRetrieval::automatic(settings.retrieval.passages_per_answer)
    });
}

fn local_index(service: &AskService) -> bool {
    service
        .settings
        .chat_retrieval()
        .is_some_and(|c| matches!(c.embedding, ChatEmbedding::Keyword | ChatEmbedding::Sparse))
}

async fn index(
    service: &mut AskService,
    topic: TopicId,
    title: &str,
    doc: &extract::pdf::ExtractedDocument,
    timeout: Duration,
) -> Result<PaperId, RunError> {
    let papers = PaperRepo::new(service.db.clone());
    let passages = PassageRepo::new(service.db.clone());
    let paper = papers
        .insert(NewPaper::new(
            title,
            PaperStatus::Processing,
            MetadataSource::Pdf,
        ))
        .await?;
    TopicRepo::new(service.db.clone())
        .add_paper(topic, paper)
        .await?;
    passages
        .replace_for_paper(paper, chunk(doc, &ChunkConfig::default())?)
        .await?;
    if !local_index(service) {
        let policy = service
            .settings
            .chat_retrieval()
            .ok_or("missing chat retrieval")?;
        let model = policy.embedding.id();
        let config = EmbedConfig {
            model: model.into(),
        };
        let result = tokio::time::timeout(
            timeout,
            embed_paper_local(service.embedder.as_ref(), &passages, paper, &config),
        )
        .await;
        let free = service.settings.models.free_only;
        match result {
            Ok(Ok(_))
                if passages
                    .missing_model_embeddings(paper, Some(model))
                    .await?
                    .is_empty() => {}
            Ok(Ok(_) | Err(StageError::EmbeddingUnavailable | StageError::InvalidEmbeddings))
            | Err(_)
                if free =>
            {
                use_local(service, false)
            }
            Ok(Ok(_)) => return Err("incomplete vector index".into()),
            Ok(Err(error)) => return Err(error.into()),
            Err(error) => return Err(error.into()),
        }
    }
    papers.set_status(paper, PaperStatus::Ready, None).await?;
    Ok(paper)
}

async fn ask(
    service: &AskService,
    topic: TopicId,
    paper: PaperId,
    q: &super::Question,
    monitor: &mut Monitor,
    timeout: u64,
) -> Result<Value, RunError> {
    let started = Instant::now();
    let (tx, mut rx) = mpsc::channel(128);
    let mut phase = "Searching".to_owned();
    let mut raw = String::new();
    let mut first_visible_ms = None;
    let mut stages = Vec::new();
    let mut out = json!({"outcome":"error"});
    let turn = async {
        let send = async {
            let res = service
                .run(topic, None, q.question.clone(), vec![paper], None, &tx)
                .await;
            drop(tx);
            res
        };
        let receive = async {
            loop {
                let event = tokio::select! {
                    msg=rx.recv()=>match msg {Some(msg)=>msg,None=>break},
                    ()=tokio::time::sleep(Duration::from_secs(1))=>{
                        if std::io::stderr().is_terminal(){
                            eprint!("\r{:<106}",monitor.stats.bar(monitor.total,&phase,started.elapsed().as_secs()));
                        }
                        continue;
                    }
                };
                match event {
                    AnswerEvent::Progress { step } => {
                        phase = format!("{:?}", step.stage);
                        monitor.event(&q.question_id, &phase, started, json!(step))?;
                        stages.push(step);
                    }
                    AnswerEvent::Delta { text } => {
                        if !text.is_empty() {
                            first_visible_ms.get_or_insert_with(|| started.elapsed().as_millis());
                        }
                        raw.push_str(&text);
                    }
                    AnswerEvent::Completed {
                        outcome,
                        citations,
                        flags,
                    } => {
                        out = json!({"outcome":outcome,"citations":citations,"flags":flags,"raw_answer":raw});
                    }
                    _ => {}
                }
            }
            Ok::<_, RunError>(())
        };
        let (result, logged) = tokio::join!(send, receive);
        logged?;
        Ok::<_, RunError>(result)
    };
    let ((result, timing), decisions) =
        diagnostics::capture(diagnostics::with_replay(llm::timing::capture(
            tokio::time::timeout(Duration::from_secs(timeout), Box::pin(turn)),
        )))
        .await;
    match result {
        Err(_) => out = json!({"outcome":"timeout"}),
        Ok(res) => {
            if let Err(error) = res? {
                // Only the variant name belongs in logs. Provider error bodies may contain secrets.
                let kind = serde_json::to_value(&error)?
                    .as_object()
                    .and_then(|o| o.keys().next())
                    .cloned();
                out = json!({"outcome":"error","kind":kind});
            }
        }
    }
    out["decisions"] = Value::Array(decisions);
    out["timing"] = json!(timing);
    out["first_visible_ms"] = json!(first_visible_ms);
    out["elapsed_ms"] = json!(started.elapsed().as_millis());
    out["stages"] = json!(stages);
    Ok(out)
}

// Replay lacks local passage IDs. Accept only unique verbatim matches in the selected paper.
fn quote_start(body: &str, offset: i64, quote: &str) -> Option<i64> {
    if quote.trim().is_empty() {
        return None;
    }
    let pos = body.find(quote)?;
    if body.rfind(quote)? != pos {
        return None;
    }
    Some(offset + body[..pos].chars().count() as i64)
}

async fn project(
    citations: &[CitationView],
    paper: Option<(&AskService, PaperId)>,
    title: &str,
    body: &str,
    paragraphs: &[Paragraph],
) -> Result<Vec<String>, RunError> {
    let mut evidence = BTreeSet::new();
    for c in citations {
        if c.paper_title != title || c.page != "1" {
            return Err("citation source mismatch".into());
        }
        let start = if let Some((service, id)) = paper {
            let p = PassageRepo::new(service.db.clone())
                .get(c.passage_id.ok_or("no passage")?)
                .await?;
            if c.paper_id != Some(id) || p.paper_id != id {
                return Err("foreign passage".into());
            }
            quote_start(&p.text, p.char_start, &c.quote)
        } else {
            quote_start(body, 0, &c.quote)
        }
        .ok_or("missing or ambiguous quote")?;
        let end = start + c.quote.chars().count() as i64;
        let mut matched = false;
        for (lo, hi, label) in paragraphs {
            let from = start.max(*lo);
            let to = end.min(*hi);
            if from < to
                && c.quote
                    .chars()
                    .skip((from - start) as usize)
                    .take((to - from) as usize)
                    .any(|c| !c.is_whitespace())
            {
                matched = true;
                evidence.insert(label.clone());
            }
        }
        if !matched {
            return Err("quote outside body paragraphs".into());
        }
    }
    Ok(evidence.into_iter().collect())
}

pub(super) async fn run(args: impl Iterator<Item = String>) -> Result<(), RunError> {
    let o = Options::parse(args)?;
    let corpus = identity::corpus("dev");
    if identity::fingerprint(&corpus)? != DEV {
        return Err("Expected unmodified public QASPER dev v0.3".into());
    }
    let docs: BTreeMap<String, Value> = serde_json::from_slice(&fs::read(&corpus)?)?;
    let cases = docs
        .iter()
        .flat_map(|(id, doc)| {
            doc["qas"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
                .map(move |(n, _)| (id, n))
        })
        .skip(o.offset)
        .take(o.limit)
        .collect::<Vec<_>>();
    if cases.len() != o.limit {
        return Err("Requested slice extends past QASPER dev".into());
    }
    let mut image_count = 0;
    if o.visuals {
        for paper in cases.iter().map(|(id, _)| *id).collect::<BTreeSet<_>>() {
            let article: Article = serde_json::from_value(docs[paper].clone())?;
            image_count += visuals::check(
                std::path::Path::new(visuals::ROOT),
                paper,
                &article.figures_and_tables,
            )?;
        }
        eprintln!(
            "{image_count} dev images. Up to {} extra NVIDIA requests.",
            image_count * 2
        );
    }
    let replay = if let Some(path) = &o.replay {
        let rows = fs::read_to_string(path)?
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(serde_json::from_str)
            .collect::<Result<Vec<Value>, _>>()?;
        if rows.len() != cases.len()
            || rows.iter().zip(&cases).any(|(r, (p, n))| {
                r["visuals"] == true
                    || r["paper"] != **p
                    || r["question_id"] != docs[*p]["qas"][*n]["question_id"]
                    || !matches!(
                        r["outcome"].as_str(),
                        Some(
                            "answered"
                                | "not_found"
                                | "timeout"
                                | "error"
                                | "index_timeout"
                                | "index_error"
                        )
                    )
                    || !r["elapsed_ms"].is_u64()
            })
        {
            return Err("Replay records or count do not match the requested slice".into());
        }
        Some(rows)
    } else {
        None
    };
    let mut live = if replay.is_some() {
        None
    } else {
        let mut client = Nvidia::new(Some(&key("NVIDIA_API_KEY")?))?;
        if o.free_nvidia {
            client.enable_free_only();
        }
        let client = Arc::new(client);
        let embedder: Arc<dyn super::Embedder> = if o.free_nvidia {
            client.clone()
        } else {
            Arc::new(BgeCohere::new(Some(&key("COHERE_API_KEY")?))?)
        };
        let (mut svc, topic) = service(client, embedder, o.free_nvidia).await?;
        if o.keyword || o.local {
            use_local(&mut svc, o.keyword);
        }
        Some((svc, topic))
    };
    let stamp = time::OffsetDateTime::now_utc().unix_timestamp_nanos();
    let dir = corpus.parent().ok_or("bad corpus path")?.join("runs");
    fs::create_dir_all(&dir)?;
    let dir = dir.join(format!("dev-{}-{}-{stamp}", o.offset, o.limit));
    fs::create_dir(&dir)?;
    let mut monitor = Monitor {
        stats: Stats::default(),
        events: fs::File::create(dir.join("events.jsonl"))?,
        total: o.limit,
    };
    let mut results = fs::File::create(dir.join("results.jsonl"))?;
    let mut predictions = fs::File::create(dir.join("predictions.jsonl"))?;
    let arm = if live.is_some() { "chat" } else { "replay" };
    let run = json!({"arm":arm,"dataset":DEV,"split":"dev","executable":identity::fingerprint(&std::env::current_exe()?)?});
    let (embedding, rerank) = if o.keyword {
        ("keyword", "off")
    } else if o.local {
        (ChatEmbedding::Sparse.id(), "local-terms")
    } else if o.free_nvidia {
        (NVIDIA_EMBED, NVIDIA_RERANK)
    } else {
        (BGE_M3, "Cohere")
    };
    let manifest = json!({"run":run,"offset":o.offset,"limit":o.limit,"timeout_s":o.timeout,
        "visuals":o.visuals,"images":image_count,"schema":2,"projection":"trimmed","reader":"Nemotron Super","embedding":embedding,"rerank":rerank,"free_nvidia":o.free_nvidia,"passages":10,
        "questions":cases.iter().map(|(paper,n)|json!({"paper":paper,"question_id":docs[*paper]["qas"][*n]["question_id"]})).collect::<Vec<_>>()});
    fs::write(dir.join("run.json"), serde_json::to_vec_pretty(&manifest)?)?;
    eprintln!(
        "QASPER dev | {arm} | {} questions | logs: {}",
        o.limit,
        dir.display()
    );
    eprintln!("Running F1 includes errors as zero. ref=refusal TO=timeout");
    for group in cases.chunk_by(|a, b| a.0 == b.0) {
        let Some(&(paper, _)) = group.first() else {
            continue;
        };
        let mut article: Article = serde_json::from_value(docs[paper].clone())?;
        let mut visual_failure = None;
        let mut verified = Vec::new();
        if o.visuals
            && let Some((svc, topic)) = &live
        {
            let start = Instant::now();
            let n = article.figures_and_tables.len();
            monitor.event(paper, "Index visuals", start, json!({"images":n}))?;
            let (out, timing) = llm::timing::capture(tokio::time::timeout(
                Duration::from_secs(o.timeout),
                visuals::attach(
                    svc.model.as_ref(),
                    *topic,
                    paper,
                    &mut article,
                    &mut verified,
                    |i, file| {
                        monitor.event(
                            paper,
                            &format!("Index visual {i}/{n}"),
                            start,
                            json!({"file":file}),
                        )
                    },
                ),
            ))
            .await;
            visual_failure = match out {
                Ok(Ok(())) => None,
                Ok(Err(_)) => Some("index_error"),
                Err(_) => Some("index_timeout"),
            };
            monitor.event(
                paper,
                "Index visual results",
                start,
                json!({"images":n,"verified":verified,"error":visual_failure,"timing":timing}),
            )?;
            eprintln!("\nVerified {}/{n} images", verified.len());
        }
        let figures = if o.visuals {
            article.figures_and_tables.as_slice()
        } else {
            &[]
        };
        let (mut doc, paragraphs) = document(article.summary, article.full_text, figures)?;
        if o.visuals {
            // Keep each verified row isolated like the normal PDF table adapter.
            for block in doc.pages.iter_mut().flat_map(|page| &mut page.blocks) {
                if let Some((caption, _)) = block.text.split_once('\n')
                    && figures.iter().any(|f| f.caption.trim() == caption)
                {
                    block.kind = extract::pdf::BlockKind::TableRow;
                }
            }
        }
        let body = full_text(&doc);
        let mut indexed = None;
        let mut index_status = visual_failure.unwrap_or("index_error");
        if visual_failure.is_none()
            && let Some((service, topic)) = &mut live
        {
            let start = Instant::now();
            monitor.event(paper, "Indexing", start, Value::Null)?;
            let previous = local_index(service);
            let (res, timing) = llm::timing::capture(index(
                service,
                *topic,
                &article.title,
                &doc,
                Duration::from_secs(o.timeout),
            ))
            .await;
            let phase = match res {
                Ok(id) => {
                    indexed = Some(id);
                    if !previous && local_index(service) {
                        eprintln!(
                            "Embedding unavailable. Switching to local sparse retrieval and ranking for the remaining run."
                        );
                        "Index local fallback"
                    } else {
                        "Indexed"
                    }
                }
                Err(_) if o.free_nvidia => {
                    monitor.event(paper, "Index failed", start, json!(timing))?;
                    return Err(format!(
                        "Index failed for {paper}. Stopped before --offset {}. See events.jsonl.",
                        o.offset + monitor.stats.done
                    )
                    .into());
                }
                Err(e) if e.is::<tokio::time::error::Elapsed>() => {
                    index_status = "index_timeout";
                    "Index timeout"
                }
                Err(_) => "Index failed",
            };
            monitor.event(paper, phase, start, json!(timing))?;
            eprintln!();
        }
        let target = live.as_ref().zip(indexed).map(|((svc, _), id)| (svc, id));
        for &(_, n) in group {
            let question = article.qas.get(n).ok_or("missing question")?;
            let id = &question.question_id;
            let start = Instant::now();
            eprintln!(
                "{} | {} | {}",
                monitor.stats.done + 1,
                paper,
                question.question
            );
            monitor.event(id, "Started", start, Value::Null)?;
            let mut row = match (&live, target, &replay) {
                (_, _, Some(rows)) => {
                    let mut row = rows[monitor.stats.done].clone();
                    if let Some(fields) = row.as_object_mut() {
                        fields.retain(|key, _| {
                            matches!(
                                key.as_str(),
                                "outcome"
                                    | "elapsed_ms"
                                    | "raw_answer"
                                    | "citations"
                                    | "flags"
                                    | "stages"
                                    | "timing"
                                    | "kind"
                                    | "first_visible_ms"
                                    | "decisions"
                            )
                        });
                    }
                    row
                }
                (Some((service, topic)), Some((_, p)), _) => {
                    ask(service, *topic, p, question, &mut monitor, o.timeout).await?
                }
                _ => json!({"outcome":index_status,"elapsed_ms":0}),
            };
            row["paper"] = json!(paper);
            if let Some((svc, _)) = target {
                let policy = svc.settings.chat_retrieval().ok_or("missing chat policy")?;
                let keyword = policy.embedding == ChatEmbedding::Keyword;
                let used = |stage: &str| {
                    row["decisions"]
                        .as_array()
                        .is_some_and(|items| items.iter().any(|item| item["stage"] == stage))
                };
                let sparse = policy.embedding == ChatEmbedding::Sparse || used("local_sparse");
                let local_rank = used("local_rerank");
                row["local_sparse"] = json!(sparse);
                row["local_rerank"] = json!(local_rank);
                monitor.stats.local_questions += usize::from(sparse);
                monitor.stats.local_reranks += usize::from(local_rank);
                row["keyword_only"] = json!(keyword);
                monitor.stats.keyword_questions += usize::from(keyword);
            }
            row["visuals"] = json!(o.visuals);
            if o.visuals {
                row["verified_images"] = json!(verified);
            }
            row["question_id"] = json!(id);
            row["question"] = json!(question.question);
            let gold = docs[paper]["qas"][n]["answers"]
                .as_array()
                .ok_or("missing answers")?;
            let mut scores = [0.; 2];
            if matches!(row["outcome"].as_str(), Some("answered" | "not_found")) {
                let citations: Vec<CitationView> =
                    serde_json::from_value(row["citations"].clone())?;
                let refusal = row["outcome"] == "not_found";
                let answer = if refusal {
                    "Unanswerable".into()
                } else {
                    super::strip_markers(row["raw_answer"].as_str().ok_or("missing answer")?)
                        .trim()
                        .to_owned()
                };
                if refusal != citations.is_empty() || answer.is_empty() {
                    return Err("invalid completed answer".into());
                }
                let evidence =
                    project(&citations, target, &article.title, &body, &paragraphs).await;
                let mapped = evidence.is_ok();
                let raw = evidence.unwrap_or_default();
                let mut pred = json!({"question_id":id,"outcome":row["outcome"],"raw_answer":row["raw_answer"],
                    "predicted_answer":answer,"predicted_evidence":raw,
                    "trace":{"question":question.question,"citations":citations,"arm":arm,"run":run,
                        "timing":row["timing"],"elapsed_ms":row["elapsed_ms"],"stages":row["stages"]}});
                let exact = if mapped {
                    metrics::score(&pred, gold)[1] * 100.
                } else {
                    0.
                };
                monitor.stats.raw_evidence += exact;
                row["raw_evidence_f1"] = json!(exact);
                row["raw_predicted_evidence"] = json!(raw);
                pred["predicted_evidence"] = json!(audit::trimmed(&raw));
                scores = metrics::score(&pred, gold);
                if !mapped {
                    scores[1] = 0.;
                    monitor.stats.mapping_errors += 1;
                    row["mapping_error"] = json!(true);
                }
                row["predicted_answer"] = pred["predicted_answer"].clone();
                row["predicted_evidence"] = pred["predicted_evidence"].clone();
                if mapped {
                    writeln!(predictions, "{pred}")?;
                    predictions.flush()?;
                }
            }
            let status = row["outcome"].as_str().unwrap_or("error").to_owned();
            monitor.stats.record(&status, scores);
            row["answer_f1"] = json!(scores[0] * 100.);
            row["evidence_f1"] = json!(scores[1] * 100.);
            let diagnosis = audit::diagnose(&row, gold, &paragraphs)?;
            *monitor
                .stats
                .categories
                .entry(
                    diagnosis["category"]
                        .as_str()
                        .unwrap_or("unknown")
                        .to_owned(),
                )
                .or_default() += 1;
            for state in diagnosis["locations"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|loc| loc["state"].as_str())
            {
                *monitor.stats.locations.entry(state.to_owned()).or_default() += 1;
            }
            row["diagnosis"] = diagnosis;
            row["gold"] = json!(gold);
            writeln!(results, "{row}")?;
            results.flush()?;
            let summary = monitor.stats.summary(o.limit);
            fs::write(
                dir.join("summary.json"),
                serde_json::to_vec_pretty(&summary)?,
            )?;
            monitor.event(id, &status, start, summary)?;
            eprintln!(
                "\n  {} ms | A-F1 {:.1} | E-F1 {:.1}",
                row["elapsed_ms"],
                scores[0] * 100.,
                scores[1] * 100.
            );
        }
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&monitor.stats.summary(o.limit))?
    );
    println!("Logs: {}", dir.display());
    if monitor.stats.errors + monitor.stats.timeouts + monitor.stats.mapping_errors > 0 {
        return Err("Incomplete run. See results.jsonl".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use llm::stub::{HashEmbedder, StubLanguageModel};

    #[tokio::test]
    #[ignore = "requires the public QASPER dev v0.3 corpus"]
    async fn compare_local_retrieval_offline() -> Result<(), RunError> {
        use search::hybrid::{Retrieval, RetrievalConfig, Retriever};
        let corpus = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(identity::corpus("dev"));
        assert_eq!(identity::fingerprint(&corpus)?, DEV);
        let docs: BTreeMap<String, Value> = serde_json::from_slice(&fs::read(corpus)?)?;
        let (mut svc, topic) = service(
            Arc::new(StubLanguageModel::new()),
            Arc::new(HashEmbedder),
            true,
        )
        .await?;
        use_local(&mut svc, true);
        let mut offset = 0;
        let mut labeled = 0;
        let mut counts = [[0usize; 2]; 2];
        let mut visible = [0usize; 2];
        let mut paragraphs_seen = [0usize; 2];
        for doc in docs.values() {
            let qas = doc["qas"].as_array().ok_or("missing questions")?;
            let start = offset;
            offset += qas.len();
            if start >= 800 {
                break;
            }
            if offset <= 600 {
                continue;
            }
            let a: Article = serde_json::from_value(doc.clone())?;
            let (body, paragraphs) = document(a.summary, a.full_text, &[])?;
            let id = index(&mut svc, topic, &a.title, &body, Duration::from_secs(5)).await?;
            for (i, qa) in qas.iter().enumerate() {
                if !(600..800).contains(&(start + i)) {
                    continue;
                }
                let query = qa["question"].as_str().ok_or("missing question")?;
                let mut hits = [0; 2];
                for (j, keyword) in [true, false].into_iter().enumerate() {
                    use_local(&mut svc, keyword);
                    // Force abstention so the first read can be measured without a provider.
                    svc.model = Arc::new(
                        StubLanguageModel::new()
                            .with_json(json!({"action":"abstain","value":"","ids":[]}))
                            .with_json(json!({"action":"abstain","value":"","ids":[]})),
                    );
                    let (tx, _rx) = mpsc::channel(128);
                    let (outcome, events) = diagnostics::capture(diagnostics::with_replay(
                        svc.run(topic, None, query.into(), vec![id], None, &tx),
                    ))
                    .await;
                    outcome?;
                    let gold = qa["answers"].as_array().ok_or("missing answers")?;
                    let read = audit::diagnose(&json!({"decisions":events}), gold, &paragraphs)?;
                    let matched = read["locations"]
                        .as_array()
                        .ok_or("missing locations")?
                        .iter()
                        .filter(|l| l["windows"][0] == true)
                        .count();
                    visible[j] += usize::from(matched > 0);
                    paragraphs_seen[j] += matched;
                    let retriever = Retriever::new(
                        svc.db.clone(),
                        svc.embedder.clone(),
                        RetrievalConfig::from(svc.settings.as_ref()),
                    );
                    let rows = match retriever.retrieve(topic, &[id], query).await? {
                        Retrieval::Hits { passages, .. } => passages,
                        Retrieval::NotRelevant { .. } => Vec::new(),
                    };
                    let spans = rows
                        .iter()
                        .map(|p| json!({"start":p.char_start,"end":p.char_end}))
                        .collect::<Vec<_>>();
                    let turn = json!({"decisions":[{"stage":"selected","rows":spans}]});
                    let audit = audit::diagnose(&turn, gold, &paragraphs)?;
                    let labels = audit["locations"].as_array().ok_or("missing locations")?;
                    if j == 0 && !labels.is_empty() {
                        labeled += 1;
                    }
                    hits[j] = usize::from(labels.iter().any(|v| v["selected"] == true));
                }
                counts[hits[0]][hits[1]] += 1;
            }
        }
        assert_eq!(counts.iter().flatten().sum::<usize>(), 200);
        assert_eq!(labeled, 189);
        assert_eq!(counts[1][0], 0, "lost a keyword evidence hit");
        eprintln!(
            "first window [keyword, local] questions={visible:?} paragraphs={paragraphs_seen:?}"
        );
        assert!(visible.iter().all(|&n| n >= 146), "first read below v0.6.1");
        eprintln!(
            "labeled={labeled} both={} keyword_only={} local_only={} neither={}",
            counts[1][1], counts[1][0], counts[0][1], counts[0][0]
        );
        Ok(())
    }

    #[test]
    fn selection_is_bounded() -> Result<(), RunError> {
        let parse = |args: &str| Options::parse(args.split_whitespace().map(str::to_owned));
        for args in [
            "",
            "--limit 0",
            "--limit 2 --replay input --visuals",
            "--limit 51",
            "--keyword --limit 1",
            "--local-retrieval --limit 1",
            "--free-nvidia --keyword --local-retrieval --limit 1",
            "--keyword --free-nvidia --limit 1 --visuals",
            "--free-nvidia --limit 201",
            "--free-nvidia --limit 1 --visuals",
            "--free-nvidia --limit 1 --replay file",
            "--limit 2 --timeout 0",
            "--limit 2 --timeout 301",
            "--limit 1 --offset -2",
        ] {
            assert!(parse(args).is_err());
        }
        let free = parse("--free-nvidia --limit 200 --offset 600 --timeout 180")?;
        assert!(parse("--free-nvidia --local-retrieval --limit 1")?.local);
        assert!(parse("--free-nvidia --keyword --limit 200 --offset 600 --timeout 180")?.keyword);
        assert_eq!((free.limit, free.offset, free.timeout), (200, 600, 180));
        let options = parse("--limit 2 --offset 190")?;
        assert_eq!(
            (options.limit, options.offset, options.timeout),
            (2, 190, 140)
        );
        Ok(())
    }

    #[test]
    fn timeouts_are_not_abstentions() {
        let mut stats = Stats::default();
        stats.record("timeout", [1., 1.]);
        assert!(stats.summary(2)["completed_only"].is_null());
        let refusal = json!({"predicted_answer":"Unanswerable","predicted_evidence":[]});
        stats.record(
            "not_found",
            metrics::score(&refusal, &[json!({"answer":{"unanswerable":true}})]),
        );
        let summary = stats.summary(2);
        assert_eq!(summary["completed_only"]["answer_f1"], 100.);
        assert_eq!(summary["full_slice"]["evidence_f1"], 50.);
        assert_eq!(summary["timeouts"], 1);
        assert!(stats.bar(2, "done", 2).contains("2/2 A-F1:50.0"));
    }

    #[tokio::test]
    async fn embedding_outage_keeps_text_and_skips_next_vector_call() -> Result<(), RunError> {
        use llm::traits::{EmbeddingRequest, EmbeddingResponse, ModelError};
        use std::sync::atomic::{AtomicUsize, Ordering};
        struct Down(AtomicUsize);
        impl super::super::Embedder for Down {
            fn embed<'a>(
                &'a self,
                _: &'a EmbeddingRequest,
            ) -> futures::future::BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
                self.0.fetch_add(1, Ordering::Relaxed);
                Box::pin(async {
                    Err(ModelError::Unavailable {
                        reason: "deployment unavailable".into(),
                    })
                })
            }
        }
        let down = Arc::new(Down(AtomicUsize::new(0)));
        let (mut svc, topic) =
            service(Arc::new(StubLanguageModel::new()), down.clone(), true).await?;
        let (doc, _) = document("Test paper with searchable text.".into(), vec![], &[])?;
        let deadline = Duration::from_secs(2);
        assert!(
            index(&mut svc, TopicId::new(999), "Bad topic", &doc, deadline)
                .await
                .is_err()
        );
        assert!(!local_index(&svc));
        for title in ["First", "Second"] {
            let id = index(&mut svc, topic, title, &doc, deadline).await?;
            assert!(local_index(&svc));
            assert!(
                PassageRepo::new(svc.db.clone())
                    .missing_model_count(topic, &[id], NVIDIA_EMBED)
                    .await?
                    > 0
            );
        }
        assert_eq!(down.0.load(Ordering::Relaxed), 1);
        Ok(())
    }

    #[tokio::test]
    async fn grounded_chat_replays_same_evidence() -> Result<(), RunError> {
        for (free, outage) in [(false, false), (true, false), (true, true)] {
            exercise_chat(free, outage).await?;
        }
        Ok(())
    }

    async fn exercise_chat(free: bool, outage: bool) -> Result<(), RunError> {
        let model = StubLanguageModel::new()
            .with_json(json!({"action":"answer","value":"Cedar","ids":[1]}))
            .with_json(json!({"verdict":"publish","gap":""}))
            .with_json(json!({"action":"abstain","value":"","ids":[]}));
        let (mut svc, topic) = service(Arc::new(model), Arc::new(HashEmbedder), free).await?;
        let policy = svc.settings.chat_retrieval().ok_or("no chat policy")?;
        assert_eq!(svc.settings.models.free_only, free);
        assert_eq!(
            policy.embedding.id(),
            if free { NVIDIA_EMBED } else { BGE_M3 }
        );
        assert_eq!(
            policy.reranker.id(),
            Some(if free {
                NVIDIA_RERANK
            } else {
                domain::settings::COHERE_RERANK
            })
        );
        let text = "Cedar was trained using annotated samples in Hà Nội.";
        let (doc, paras) = document(format!("  {text} "), vec![], &[])?;
        if outage {
            svc.embedder = Arc::new(Nvidia::new(None)?);
        }
        let id = index(&mut svc, topic, "Test", &doc, Duration::from_secs(10)).await?;
        assert_eq!(local_index(&svc), outage);
        if outage {
            let policy = svc.settings.chat_retrieval().ok_or("missing fallback")?;
            assert_eq!(policy.reranker, ChatReranker::Local);
            assert_eq!(policy.embedding, ChatEmbedding::Sparse);
        }
        let q = super::super::Question {
            question_id: "case".into(),
            question: "What was trained using annotated samples?".into(),
        };
        let temp = std::env::temp_dir().join(format!(
            "qasper-{}-{}.jsonl",
            std::process::id(),
            time::OffsetDateTime::now_utc().unix_timestamp_nanos()
        ));
        let mut monitor = Monitor {
            events: fs::File::create_new(&temp)?,
            stats: Stats::default(),
            total: 1,
        };
        let row = Box::pin(ask(&svc, topic, id, &q, &mut monitor, 10)).await?;
        let declined = Box::pin(ask(&svc, topic, id, &q, &mut monitor, 10)).await?;
        drop(monitor);
        let events = fs::read_to_string(&temp)?;
        fs::remove_file(temp)?;
        assert_eq!(row["outcome"], "answered", "{row}");
        assert!(events.contains("case"));
        let diagnostic =
            audit::diagnose(&declined, &[json!({"answer":{"evidence":[text]}})], &paras)?;
        assert_eq!(diagnostic["category"], "refused_on_answerable");
        assert_eq!(diagnostic["stop"], "reader_abstain");
        assert_eq!(diagnostic["locations"][0]["state"], "visible_uncited");
        let trace = row["decisions"].as_array().ok_or("missing fitted trace")?;
        for stage in ["hybrid", "selected", "window", "decision", "review"] {
            assert!(
                trace.iter().any(|e| e["stage"] == stage),
                "{stage}: {trace:?}"
            );
        }
        let span = &trace
            .iter()
            .find(|e| e["stage"] == "window")
            .ok_or("window")?["rows"][0];
        assert_eq!(span["start"], 0);
        assert_eq!(span["end"], 10 + text.chars().count());
        let citations: Vec<CitationView> = serde_json::from_value(row["citations"].clone())?;
        for target in [Some((&svc, id)), None] {
            assert_eq!(
                audit::trimmed(
                    &project(&citations, target, "Test", &full_text(&doc), &paras).await?
                ),
                [text]
            );
        }
        assert_eq!(quote_start("đé abc", 9, "abc"), Some(12));
        assert_eq!(quote_start("abc abc", 0, "abc"), None);
        assert_eq!(quote_start("aaa", 0, "aa"), None);
        Ok(())
    }
}
