//! Upload and search a public PDF through the production ingestion stages.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use domain::{
    dto::AnswerEvent,
    enums::{JobStage, MetadataSource, PaperStatus},
    settings::Settings,
    values::TopicName,
};
use extract::{pdf::Limits, subprocess::ChildCommand};
use futures::{StreamExt, future::BoxFuture, stream::BoxStream};
use ingest::{
    embed::{EmbedConfig, embed_paper_local},
    metadata::MetadataResolver,
    pipeline::{ExtractConfig, Pipeline, StageError},
};
use llm::{
    local::LocalLlama,
    stub::{HashEmbedder, StubLanguageModel},
    traits::{
        GenerationRequest, JsonResponse, JsonSchema, LanguageModel, ModelError, ModelInfo,
        TextEvent,
    },
};
use notebook::ask::AskService;
use search::hybrid::{Retrieval, RetrievalConfig, Retriever};
use store::{
    authors::AuthorRepo,
    db::Db,
    files::FileStore,
    papers::{NewPaper, PaperRepo},
    passages::PassageRepo,
    topics::TopicRepo,
};

type RunError = Box<dyn std::error::Error + Send + Sync>;

#[derive(serde::Serialize)]
struct ProbeCall {
    instructions: String,
    raw_answer: String,
}

struct ProbeModel {
    inner: LocalLlama,
    calls: Mutex<Vec<ProbeCall>>,
}

impl LanguageModel for ProbeModel {
    fn stream_text(
        &self,
        request: GenerationRequest,
    ) -> BoxStream<'_, Result<TextEvent, ModelError>> {
        let index = self.calls.lock().ok().map(|mut calls| {
            let index = calls.len();
            calls.push(ProbeCall {
                instructions: request.instructions.clone(),
                raw_answer: String::new(),
            });
            index
        });
        self.inner
            .stream_text(request)
            .inspect(move |event| {
                if let (Some(index), Ok(TextEvent::Delta(text))) = (index, event)
                    && let Ok(mut calls) = self.calls.lock()
                    && let Some(call) = calls.get_mut(index)
                    && call.raw_answer.len().saturating_add(text.len()) <= 1_000_000
                {
                    call.raw_answer.push_str(text);
                }
            })
            .boxed()
    }

    fn generate_json(
        &self,
        request: GenerationRequest,
        schema: JsonSchema,
    ) -> BoxFuture<'_, Result<JsonResponse, ModelError>> {
        self.inner.generate_json(request, schema)
    }

    fn list_models(&self) -> BoxFuture<'_, Result<Vec<ModelInfo>, ModelError>> {
        self.inner.list_models()
    }
}

#[tokio::main]
async fn main() -> Result<(), RunError> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [mode, run_dir, port, embed_port, question] = args.as_slice()
        && mode == "answer"
    {
        return answer(
            Path::new(run_dir),
            port,
            embed_port,
            question.to_owned(),
            10,
            None,
        )
        .await;
    }
    if let [mode, run_dir, port, embed_port, budget, output, question] = args.as_slice()
        && mode == "answer"
    {
        let budget: i64 = budget.parse()?;
        if !(1..=10).contains(&budget) {
            return Err("answer probe passage budget must be between 1 and 10".into());
        }
        return answer(
            Path::new(run_dir),
            port,
            embed_port,
            question.to_owned(),
            budget,
            Some(Path::new(output)),
        )
        .await;
    }
    let [pdf, digest, worker, models, run_dir, query] = args.as_slice() else {
        return Err(
            "usage: ingestion_probe PDF SHA256 WORKER OCR_MODELS_OR_DASH NEW_OUTPUT_DIR QUESTION"
                .into(),
        );
    };
    let run_dir = Path::new(run_dir);
    let pdf = Path::new(pdf);
    let limits = Limits::default();
    let metadata = tokio::fs::metadata(pdf).await?;
    if !metadata.is_file() || metadata.len() > limits.max_file_bytes {
        return Err("PDF exceeds the input budget or is not a regular file".into());
    }
    std::fs::create_dir(run_dir)?;
    let db = Db::open(&run_dir.join("run.sqlite"))?;
    let papers = PaperRepo::new(db.clone());
    let files = FileStore::new(db.clone(), run_dir.join("files"));
    let topic = TopicRepo::new(db.clone())
        .create(TopicName::new("Ingestion benchmark")?, None)
        .await?;
    let doc_name = pdf
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("invalid PDF name")?;
    let paper = papers
        .insert(NewPaper::new(
            doc_name.to_owned(),
            PaperStatus::Processing,
            MetadataSource::Pdf,
        ))
        .await?;
    TopicRepo::new(db.clone()).add_paper(topic, paper).await?;
    let upload = run_dir.join("upload.tmp");
    let size = tokio::fs::copy(pdf, &upload).await?;
    files
        .store_file(paper, &upload, digest, doc_name, size)
        .await?;

    let embedder = Arc::new(HashEmbedder);
    let pipeline = Pipeline::new(
        papers.clone(),
        files,
        PassageRepo::new(db.clone()),
        ExtractConfig {
            command: ChildCommand {
                program: Path::new(worker).canonicalize()?,
                leading_args: vec!["extract".into()],
            },
            ocr_model_dir: (models != "-").then(|| PathBuf::from(models)),
            limits,
            timeout: Duration::from_secs(120),
        },
        Arc::new(MetadataResolver::new(
            vec![],
            Arc::new(StubLanguageModel::new()),
            "offline".into(),
        )),
        AuthorRepo::new(db.clone()),
        run_dir.join("extracted"),
        Default::default(),
        embedder.clone(),
        EmbedConfig {
            model: "offline".into(),
        },
    );
    let mut slices = 0;
    loop {
        slices += 1;
        match pipeline.run(paper, JobStage::Extract).await {
            Err(StageError::OcrPending) => eprintln!("OCR time slice {slices} saved progress"),
            result => {
                result?;
                break;
            }
        }
    }
    pipeline.run(paper, JobStage::Chunk).await?;
    papers.set_status(paper, PaperStatus::Ready, None).await?;
    let mut settings = Settings::default();
    settings.models.provider = domain::settings::ModelProvider::LlamaCpp;
    let retriever = Retriever::new(db, embedder, RetrievalConfig::from(&settings));
    let hits = match retriever.retrieve(topic, &[paper], query).await? {
        Retrieval::Hits { passages, .. } => passages.into_iter().map(|p| {
            serde_json::json!({"page_start": p.page_start, "page_end": p.page_end, "passage_id": p.passage_id})
        }).collect::<Vec<_>>(),
        Retrieval::NotRelevant { .. } => Vec::new(),
    };
    let report = serde_json::to_string_pretty(&serde_json::json!({
        "file": doc_name, "ocr_requested": models != "-", "query": query, "slices": slices, "hits": hits,
        "indexed_passages": PassageRepo::new(papers.db().clone()).count_for_paper(paper).await?
    }))?;
    std::fs::write(run_dir.join("retrieval.json"), &report)?;
    println!("{report}");
    Ok(())
}

async fn answer(
    run_dir: &Path,
    port: &str,
    embed_port: &str,
    question: String,
    budget: i64,
    output: Option<&Path>,
) -> Result<(), RunError> {
    let path = run_dir.join("run.sqlite");
    if !path.is_file() || !run_dir.join("retrieval.json").is_file() {
        return Err("probe must finish ingestion before answering".into());
    }
    let db = Db::open(&path)?;
    let topics = TopicRepo::new(db.clone());
    let topic = topics
        .list()
        .await?
        .first()
        .ok_or("missing probe topic")?
        .id;
    let papers = topics.papers_in(topic).await?;
    let mut settings = Settings::default();
    settings.retrieval.passages_per_answer = budget;
    settings.models.provider = domain::settings::ModelProvider::LlamaCpp;
    let embed_port = embed_port.parse()?;
    settings.models.local_embedding_port = Some(embed_port);
    let embedder = Arc::new(llm::local::LocalLlama::new(embed_port)?);
    let passages = PassageRepo::new(db.clone());
    for paper in &papers {
        embed_paper_local(
            embedder.as_ref(),
            &passages,
            *paper,
            &EmbedConfig {
                model: settings.models.local_embedding_model.clone(),
            },
        )
        .await?;
    }
    let model = Arc::new(ProbeModel {
        inner: LocalLlama::new(port.parse()?)?,
        calls: Mutex::new(Vec::new()),
    });
    let service = AskService {
        db,
        settings: Arc::new(settings),
        model: model.clone(),
        embedder,
        key_configured: false,
        image_verifier: None,
    };
    let (tx, mut rx) = tokio::sync::mpsc::channel(64);
    let (result, events) = tokio::join!(
        async {
            let result = service.run(topic, None, question, papers, None, &tx).await;
            drop(tx);
            result
        },
        async {
            let mut events = Vec::<AnswerEvent>::new();
            while let Some(event) = rx.recv().await {
                events.push(event);
            }
            events
        }
    );
    result?;
    for event in &events {
        if let AnswerEvent::Completed { citations, .. } = event {
            for citation in citations {
                if !passages.current_citation(topic, citation).await? {
                    return Err(
                        "the answer contains a citation that no longer resolves in the index"
                            .into(),
                    );
                }
            }
        }
    }
    let result = serde_json::to_string_pretty(&events)?;
    if let Some(path) = output {
        use std::io::Write;
        std::fs::File::create_new(path)?.write_all(result.as_bytes())?;
        let calls = model.calls.lock().map_err(|_| "probe trace unavailable")?;
        serde_json::to_writer_pretty(
            std::fs::File::create_new(path.with_extension("model.json"))?,
            &*calls,
        )?;
    } else {
        std::fs::write(run_dir.join("answer-events.json"), &result)?;
    }
    println!("{result}");
    Ok(())
}
