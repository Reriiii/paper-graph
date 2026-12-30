//! Question answering with topic isolation, streaming, and durable citation snapshots.
use crate::{
    agent::AgentPolicy,
    chart_answer::{chart_gap_question, country_max_condition},
    count_difference::{count_operands, is_count_comparison},
    prompt::AnswerSources,
    reasoning::{Decision, Gap, RatePlan, TurnBudget},
    validate::{RecoveryClaims, ValidatedAnswer, is_model_refusal, scope as answer_scope},
    visual::{
        ImageVerifier, VisualProperty, boxed_url_question, visual_page_question, visual_question,
    },
};
use domain::{
    dto::{
        AnswerActivity, AnswerEvent, AnswerStage, AnswerStep, PdfVisual, SourceRef, pdf_url_label,
    },
    enums::{MessageRole, Outcome, PaperStatus, UsageOperation},
    error::AppError,
    ids::{ConversationId, PaperId, PassageId, TopicId},
    settings::Settings,
};
use futures::StreamExt;
use llm::traits::{
    CallContext, Embedder, GenerationRequest, InputMessage, LanguageModel, ModelError, TextEvent,
};
use search::hybrid::{
    Retrieval, RetrievalConfig, RetrievedPassage, Retriever, SearchError, missing_part_question,
    question_part_count,
};
use std::{borrow::Cow, collections::HashSet, sync::Arc};
use store::{
    conversations::{ConversationRepo, Message, SourceSnapshot},
    db::Db,
    papers::PaperRepo,
    passages::PassageRepo,
    topics::TopicRepo,
    usage::{UsageRepo, month_bounds},
};
use time::OffsetDateTime;
use tokio::sync::mpsc::Sender;

mod review;

/// Per-request providers and settings, shared by analysis and Q&A.
#[derive(Clone)]
pub struct AskService {
    pub db: Db,
    pub settings: Arc<Settings>,
    pub model: Arc<dyn LanguageModel>,
    pub embedder: Arc<dyn Embedder>,
    pub key_configured: bool,
    /// Explicitly configured vision verifier for page-directed image questions.
    pub image_verifier: Option<Arc<dyn ImageVerifier>>,
}

/// A single, lazy selection within the authorized scope and turn deadline.
pub type AutoSelection = Box<
    dyn FnOnce(
            Vec<PaperId>,
            Arc<Settings>,
        ) -> futures::future::BoxFuture<'static, Result<Arc<Settings>, AppError>>
        + Send,
>;

enum TurnScope {
    Regular(Vec<PaperId>, Option<AutoSelection>),
    GraphPair([PaperId; 2]),
    Agent(Vec<PaperId>, AgentPolicy),
}

/// Outcome before the final answer is committed to the conversation.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttemptReason {
    NoEvidence,
    ImageOnly,
    ModelRefusal,
    RejectedDraft,
    VerifiedEvidence,
    AmbiguousEvidence,
    MissingOperand,
    IncompleteSet,
    RevokedEvidence,
    ContextLimit,
    Accepted,
}

/// Public benchmark data only. Never transported in AnswerEvent or application logs.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct BenchmarkAttempt {
    pub reason: AttemptReason,
    pub draft: Option<String>,
    /// A deterministic result before adding citation markers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked_value: Option<String>,
    pub passages: Vec<PassageId>,
    pub page_ranges: Vec<(i64, i64)>,
}

struct TurnOutput<'a> {
    tx: &'a Sender<AnswerEvent>,
    trace: Option<&'a mut Vec<BenchmarkAttempt>>,
    activity: Option<(std::time::Instant, Vec<AnswerStep>)>,
}

impl TurnOutput<'_> {
    fn progress(&mut self, stage: AnswerStage) {
        if let Some(step) = self.step(stage) {
            // A slow client must never block the answer.
            let _ = self.tx.try_send(AnswerEvent::Progress { step });
        }
    }

    fn step(&mut self, stage: AnswerStage) -> Option<AnswerStep> {
        let (start, steps) = self.activity.as_mut()?;
        if steps.len() >= 64 || steps.last().is_some_and(|last| last.stage == stage) {
            return None;
        }
        let step = AnswerStep {
            stage,
            elapsed_ms: start.elapsed().as_millis() as u64,
        };
        steps.push(step);
        Some(step)
    }

    fn record(
        &mut self,
        sources: &AnswerSources<'_>,
        reason: AttemptReason,
        draft: Option<String>,
    ) {
        if let Some(trace) = &mut self.trace {
            trace.push(BenchmarkAttempt {
                reason,
                draft,
                checked_value: None,
                passages: sources.passages.iter().map(|p| p.passage_id).collect(),
                page_ranges: sources
                    .passages
                    .iter()
                    .map(|p| (p.page_start, p.page_end))
                    .collect(),
            });
        }
    }
}

struct AnswerChecks<'a> {
    question: &'a str,
    compared: Option<[PaperId; 2]>,
    numeric: bool,
    requested_difference: bool,
    expected_parts: usize,
    purpose: Option<&'static str>,
}

struct PartialAnswer {
    answer: ValidatedAnswer,
    missing: Vec<usize>,
    previews: Vec<SourceRef>,
    new_sources: HashSet<PassageId>,
    question: String,
}

fn retrieval_error(error: SearchError) -> AppError {
    match error {
        SearchError::Store(error) => error.into(),
        error => AppError::ModelUnavailable {
            reason: error.to_string(),
        },
    }
}

async fn emit(tx: &Sender<AnswerEvent>, event: AnswerEvent) -> Result<(), AppError> {
    tx.send(event)
        .await
        .map_err(|_| ModelError::Cancelled.into())
}

async fn verified_visual_answer(
    topic: TopicId,
    verifier: &dyn ImageVerifier,
    passage: RetrievedPassage,
    property: VisualProperty,
    question: &str,
    output: &mut TurnOutput<'_>,
) -> Result<Option<ValidatedAnswer>, AppError> {
    let (Some(visual), Ok(page)) = (
        PdfVisual::from_quote(&passage.text),
        u32::try_from(passage.page_start),
    ) else {
        return Ok(None);
    };
    output.progress(AnswerStage::Opening);
    let Some(text) = verifier
        .inspect(topic, passage.paper_id, page, visual, property, question)
        .await?
        .and_then(|observed| property.answer(&observed))
    else {
        return Ok(None);
    };
    if answer_scope::open_question(question)
        && answer_scope::binary(text.split('[').next().unwrap_or_default())
    {
        return Ok(None);
    }
    cite_visual(passage, &text, output).await
}

async fn cite_visual(
    passage: RetrievedPassage,
    text: &str,
    output: &mut TurnOutput<'_>,
) -> Result<Option<ValidatedAnswer>, AppError> {
    let passages = [passage];
    let sources = AnswerSources::new(&passages);
    let answer = sources.validate(text)?;
    emit(
        output.tx,
        AnswerEvent::Sources {
            sources: sources.previews(),
        },
    )
    .await?;
    Ok(Some(answer))
}

// A conjunction alone can introduce a new topic. Require a question about a
// prior subject, e.g. "How is it trained?" or "What are its limitations?".
const SOURCE_QUESTION: &str =
    "Which paper do you mean? Please select one source or reply with its full title.";
const SOURCE_QUESTION_VI: &str =
    "Bạn muốn hỏi về bài nào? Hãy chọn một nguồn hoặc trả lời bằng tên đầy đủ của bài.";

enum SourceChoice {
    Selection,
    Named(PaperId),
    Resume(PaperId, String),
    Previous(PaperId),
    Clarify,
}

async fn resolve_source(
    db: &Db,
    topic: TopicId,
    snapshot: &SourceSnapshot,
    question: &str,
    history: &[Message],
) -> Result<SourceChoice, AppError> {
    use SourceChoice::{Clarify, Named, Previous, Selection};

    let words = |s: &str| {
        format!(
            " {} ",
            s.to_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        )
    };
    let q = words(question);
    // Only a reply to our immediately preceding clarification may replay a question.
    if let [.., user, answer] = history
        && user.role == MessageRole::User
        && answer.role == MessageRole::Assistant
        && answer.outcome == Some(Outcome::NotFound)
        && matches!(
            answer.content.as_str(),
            SOURCE_QUESTION | SOURCE_QUESTION_VI
        )
        && !q.trim().is_empty()
    {
        let mut exact = snapshot
            .ready_titles()
            .filter(|(_, title)| words(title) == q);
        if let Some((id, _)) = exact.next() {
            return Ok(if exact.next().is_none() {
                SourceChoice::Resume(id, user.content.clone())
            } else {
                Clarify
            });
        }
    }
    if snapshot.ready_titles().len() < 2 {
        return Ok(Selection);
    }
    let mentions = |terms: &[&str]| terms.iter().any(|term| q.contains(&format!(" {term} ")));
    if mentions(&[
        "papers",
        "studies",
        "documents",
        "compare",
        "versus",
        "vs",
        "across sources",
        "related to",
        "cited by",
        "liên quan đến",
        "so sánh",
        "các bài",
        "hai bài",
        "từng bài",
        "mỗi bài",
        "các nghiên cứu",
        "hai tài liệu",
    ]) {
        return Ok(Selection);
    }
    let mut named = snapshot.ready_titles().filter(|(_, title)| {
        let name = words(title);
        (name.trim().contains(' ')
            || question
                .to_lowercase()
                .contains(&format!("\"{}\"", title.to_lowercase())))
            && q.contains(&name)
    });
    if let Some((id, _)) = named.next() {
        return Ok(if named.next().is_some() {
            Clarify
        } else {
            Named(id)
        });
    }
    // In "Explain transformers and their variants" the pronoun has a local subject.
    let subject = q.split_once(" and ").map_or(q.as_str(), |(first, _)| first);
    if !is_follow_up(question)
        && !subject
            .split_whitespace()
            .any(|w| matches!(w, "they" | "their"))
        && !mentions(&[
            "the authors",
            "this paper",
            "the paper",
            "this study",
            "the study",
            "the baseline",
            "họ",
            "các tác giả",
            "nhóm tác giả",
            "bài này",
            "bài báo này",
            "nghiên cứu này",
            "tài liệu này",
        ])
    {
        return Ok(Selection);
    }
    let Some(last) = history
        .last()
        .filter(|m| m.role == MessageRole::Assistant && m.outcome == Some(Outcome::Answered))
    else {
        return Ok(Clarify);
    };
    let Some(first) = last.citations.first() else {
        return Ok(Clarify);
    };
    let mut matches = snapshot
        .ready_titles()
        .filter(|(_, title)| *title == first.source.snapshot_paper_title);
    let Some((id, title)) = matches.next() else {
        return Ok(Clarify);
    };
    if matches.next().is_some() {
        return Ok(Clarify);
    }
    let repo = PassageRepo::new(db.clone());
    for citation in &last.citations {
        let source = &citation.source;
        if source.snapshot_paper_title != title
            || !repo
                .current_citation(
                    topic,
                    &domain::dto::CitationView {
                        marker: source.marker.clone(),
                        paper_id: Some(id),
                        passage_id: source.passage_id,
                        paper_title: title.into(),
                        page: source.snapshot_page.clone(),
                        quote: source.snapshot_quote.clone(),
                    },
                )
                .await?
        {
            return Ok(Clarify);
        }
    }
    Ok(Previous(id))
}

fn is_follow_up(question: &str) -> bool {
    let mut words = question
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase);
    let mut first = words.next();
    if matches!(first.as_deref(), Some("and" | "but")) {
        first = words.next();
    }
    matches!(
        first.as_deref(),
        Some("how" | "what" | "why" | "when" | "where" | "who")
    ) && matches!(
        words.next().as_deref(),
        Some("is" | "are" | "was" | "were" | "do" | "does" | "did" | "can")
    ) && matches!(
        words.next().as_deref(),
        Some("it" | "its" | "they" | "their")
    )
}

const SPLIT_QUESTION: &str = "Which proportion do you need for each dataset? Reply train/test for training count divided by test count, or train/total for the training share of all samples.";

fn ambiguous_split(question: &str) -> bool {
    let q = question.to_ascii_lowercase();
    q.contains("proportion")
        && [
            "training and test sets",
            "training and testing sets",
            "train and test sets",
        ]
        .iter()
        .any(|s| q.contains(s))
        && [
            "one proportion",
            "single proportion",
            "one number",
            "one value",
            "per dataset",
            "each dataset",
            "dictionary",
        ]
        .iter()
        .any(|s| q.contains(s))
        && ![
            "total",
            "each set",
            "separately",
            "respectively",
            "train/",
            "training/",
            "divided by",
            "relative to",
            "out of",
            "train to test",
            "training to test",
        ]
        .iter()
        .any(|s| q.contains(s))
}

fn retrieval_query<'a>(question: &'a str, history: &[Message]) -> Cow<'a, str> {
    if let [.., user, answer] = history
        && user.role == MessageRole::User
        && answer.role == MessageRole::Assistant
        && answer.outcome == Some(Outcome::NotFound)
        && answer.content == SPLIT_QUESTION
        && ambiguous_split(&user.content)
    {
        let denominator = match question.trim_end_matches('.').to_ascii_lowercase().as_str() {
            "train/test" => Some("train/test (training count divided by test count)"),
            "train/total" => Some("train/total (training count divided by total count)"),
            _ => None,
        };
        if let Some(ratio) = denominator {
            return Cow::Owned(format!("{}\nUse {ratio}.", user.content));
        }
    }
    if is_follow_up(question) {
        // Follow a chain of pronouns to one answered user question. Never use
        // generated answers as search terms or look past an unsuccessful turn.
        let (_, pairs) = history.as_rchunks::<2>();
        for [user, answer] in pairs.iter().rev() {
            if user.role != MessageRole::User
                || answer.role != MessageRole::Assistant
                || answer.outcome != Some(Outcome::Answered)
            {
                break;
            }
            if !is_follow_up(&user.content) {
                let mut query = format!("{question}\n");
                query.extend(user.content.chars().take(256));
                return Cow::Owned(query);
            }
        }
    }
    Cow::Borrowed(question)
}

fn asks_author_count(question: &str) -> bool {
    let lower = question.trim().to_lowercase();
    let request =
        lower
            .split_once(" your answer should be ")
            .map_or(lower.as_str(), |(q, format)| {
                if matches!(
                    format.trim_end_matches('.'),
                    "an integer" | "a python integer" | "a number"
                ) {
                    q
                } else {
                    ""
                }
            });
    let request = request.trim_end_matches(['?', '.']);
    let request = match request.rsplit_once(". ") {
        Some((context, request))
            if context.contains("a paper ") && !context.contains(['?', '!']) =>
        {
            request
        }
        _ => request,
    };
    matches!(
        request,
        "how many authors"
            | "how many authors does this paper have"
            | "how many authors are there"
            | "how many authors wrote this paper"
            | "how many authors are on this paper"
            | "tell me the number of authors of this paper"
            | "what is the number of authors of this paper"
            | "có bao nhiêu tác giả"
            | "bài này có bao nhiêu tác giả"
            | "bài báo này có bao nhiêu tác giả"
            | "bài báo có bao nhiêu tác giả"
            | "có bao nhiêu tác giả trong bài báo này"
    )
}

// Require the entire printed line in publication order. A substring match could
// count an incomplete metadata list or a reference to a different paper.
fn matches_byline(line: &str, authors: &[String]) -> bool {
    use store::authors::normalize_name;
    let Some((last, others)) = authors.split_last() else {
        return false;
    };
    if line.len() > 1024
        || authors.iter().any(|a| {
            a.contains([',', '&', ';', '@', '\n'])
                || a.split_whitespace().count() < 2
                || a.to_lowercase().contains("et al")
        })
    {
        return false;
    }
    let line = normalize_name(line);
    let prefix = normalize_name(&others.join(", "));
    let last = normalize_name(last);
    if others.is_empty() {
        return line == last;
    }
    line.strip_prefix(&prefix)
        .and_then(|end| end.strip_suffix(&last))
        .is_some_and(|separator| {
            matches!(
                separator,
                ", " | " & " | ", & " | " and " | ", and " | " và "
            )
        })
}

impl AskService {
    /// Prevent an unavailable or over-budget request before asking for an embedding.
    pub async fn check_budget(&self) -> Result<(), AppError> {
        if self.settings.models.is_local() {
            return Ok(());
        }
        if !self.key_configured {
            return Err(ModelError::MissingApiKey.into());
        }
        let limit_usd = self.settings.budget.monthly_limit_usd;
        let (start, end) = month_bounds(OffsetDateTime::now_utc());
        if limit_usd > 0.0
            && UsageRepo::new(self.db.clone())
                .month_total_usd(start, end)
                .await?
                >= limit_usd
        {
            return Err(AppError::BudgetExceeded { limit_usd });
        }
        Ok(())
    }

    pub(crate) async fn retrieve(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        query: &str,
    ) -> Result<Vec<RetrievedPassage>, AppError> {
        let retriever = Retriever::new(
            self.db.clone(),
            self.embedder.clone(),
            RetrievalConfig::from(self.settings.as_ref()),
        );
        match retriever.retrieve(topic, scope, query).await {
            Ok(Retrieval::Hits { passages, .. }) => Ok(passages),
            Ok(Retrieval::NotRelevant { .. }) => Ok(vec![]),
            Err(SearchError::Store(e)) => Err(e.into()),
            Err(error) => Err(AppError::ModelUnavailable {
                reason: error.to_string(),
            }),
        }
    }

    /// Broad summaries also need representative passages when a generic question has no keyword hits.
    pub async fn analysis_passages(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        query: &str,
    ) -> Result<Vec<RetrievedPassage>, AppError> {
        let members = TopicRepo::new(self.db.clone()).papers_in(topic).await?;
        if scope.iter().any(|id| !members.contains(id)) {
            return Err(AppError::not_found("paper in this topic"));
        }
        let mut hits = self.retrieve(topic, scope, query).await?;
        let mut chosen = Vec::new();
        let papers = PaperRepo::new(self.db.clone());
        let passages = PassageRepo::new(self.db.clone());
        let ids = if scope.is_empty() {
            members.as_slice()
        } else {
            scope
        };
        for &id in ids {
            if chosen.len() >= 10 {
                break;
            }
            if let Some(index) = hits.iter().position(|p| p.paper_id == id) {
                chosen.push(hits.remove(index));
                continue;
            }
            let paper = papers.get(id).await?;
            if paper.status != PaperStatus::Ready {
                continue;
            }
            let Some(p) = passages.for_paper(id).await?.into_iter().find(|p| {
                !p.is_reference
                    && p.section.as_deref() != Some(domain::dto::IMAGE_REGION_SECTION)
                    && !p.text.trim().is_empty()
            }) else {
                continue;
            };
            chosen.push(RetrievedPassage {
                paper_id: id,
                passage_id: p.id,
                paper_title: paper.title,
                year: paper.year.map(|y| y.get()),
                page_start: p.page_start,
                page_end: p.page_end,
                section: p.section,
                text: p.text,
                char_start: p.char_start,
                char_end: p.char_end,
                score: 0.0,
                fts_rank: None,
                vector_rank: None,
                cosine: None,
            });
        }
        chosen.extend(hits.into_iter().take(10usize.saturating_sub(chosen.len())));
        Ok(chosen)
    }

    /// Deliver exactly one completed answer or return a terminal error to the transport.
    pub async fn run(
        &self,
        topic: TopicId,
        conversation: Option<ConversationId>,
        question: String,
        scope: Vec<PaperId>,
        purpose: Option<&'static str>,
        tx: &Sender<AnswerEvent>,
    ) -> Result<(), AppError> {
        self.run_turn(
            topic,
            conversation,
            question,
            TurnScope::Regular(scope, None),
            purpose,
            TurnOutput {
                tx,
                trace: None,
                activity: None,
            },
        )
        .await
    }

    /// Resolve automatic model preferences only for questions that require remote work.
    pub async fn run_auto(
        &self,
        topic: TopicId,
        conversation: Option<ConversationId>,
        question: String,
        scope: Vec<PaperId>,
        select: AutoSelection,
        tx: &Sender<AnswerEvent>,
    ) -> Result<(), AppError> {
        self.run_turn(
            topic,
            conversation,
            question,
            TurnScope::Regular(scope, Some(select)),
            None,
            TurnOutput {
                tx,
                trace: None,
                activity: None,
            },
        )
        .await
    }

    /// Opt in to local evidence search and semantic review for a new conversation.
    ///
    /// # Errors
    /// Returns a scope, budget, storage, cancellation or generation error.
    pub async fn run_agentic(
        &self,
        topic: TopicId,
        question: String,
        scope: Vec<PaperId>,
        options: impl Into<AgentPolicy>,
        tx: &Sender<AnswerEvent>,
    ) -> Result<(), AppError> {
        let options = options.into();
        if options.deadline() <= std::time::Instant::now() {
            return Err(ModelError::Timeout.into());
        }
        if tx.is_closed() {
            return Err(ModelError::Cancelled.into());
        }
        if scope.is_empty()
            || scope.len() != scope.iter().collect::<HashSet<_>>().len()
            || PaperRepo::new(self.db.clone())
                .ready_body_ids(topic, &scope)
                .await?
                != scope
        {
            return Err(AppError::validation(
                "scope",
                "Select ready text sources in this topic.",
            ));
        }
        self.run_turn(
            topic,
            None,
            question,
            TurnScope::Agent(scope, options),
            None,
            TurnOutput {
                tx,
                trace: None,
                activity: None,
            },
        )
        .await
    }

    /// Replay one public benchmark question with private, per-call draft capture.
    /// Deterministic answers and visual routes do not generate a text attempt.
    ///
    /// # Errors
    /// Returns the same errors as a fresh scoped chat turn.
    pub async fn run_benchmark(
        &self,
        topic: TopicId,
        question: String,
        paper: PaperId,
        tx: &Sender<AnswerEvent>,
    ) -> Result<Vec<BenchmarkAttempt>, AppError> {
        let mut attempts = Vec::new();
        self.run_turn(
            topic,
            None,
            question,
            TurnScope::Regular(vec![paper], None),
            None,
            TurnOutput {
                tx,
                trace: Some(&mut attempts),
                activity: None,
            },
        )
        .await?;
        Ok(attempts)
    }

    /// Start a new chat with the exact ready paper pair selected in the topic graph.
    ///
    /// # Errors
    /// Returns an error if either paper has become unavailable or the turn cannot finish.
    pub async fn run_graph_pair(
        &self,
        topic: TopicId,
        pair: [PaperId; 2],
        question: String,
        tx: &Sender<AnswerEvent>,
    ) -> Result<(), AppError> {
        let ready = PaperRepo::new(self.db.clone())
            .ready_body_ids(topic, &pair)
            .await?;
        if let Some(unavailable) = pair.iter().find(|id| !ready.contains(id)) {
            return Err(AppError::validation(
                "scope",
                format!("Paper {unavailable} is unavailable or has no ready text in this topic."),
            ));
        }
        self.run_turn(
            topic,
            None,
            question,
            TurnScope::GraphPair(pair),
            None,
            TurnOutput {
                tx,
                trace: None,
                activity: None,
            },
        )
        .await
    }

    async fn check_chat_index(&self, topic: TopicId, scope: &[PaperId]) -> Result<(), AppError> {
        if let Some(choice) = self.settings.retrieval.chat
            && !matches!(
                choice.embedding,
                domain::settings::ChatEmbedding::Keyword
                    | domain::settings::ChatEmbedding::Auto
                    | domain::settings::ChatEmbedding::Sparse
            )
            && Some(choice.embedding.id()) != self.settings.models.local_vector_model()
            && PassageRepo::new(self.db.clone())
                .missing_model_count(topic, scope, choice.embedding.id())
                .await?
                > 0
        {
            return Err(AppError::validation(
                "embedding",
                "Prepare the selected embedding index in Retrieval before sending.",
            ));
        }
        Ok(())
    }

    async fn run_turn(
        &self,
        topic: TopicId,
        conversation: Option<ConversationId>,
        question: String,
        mut turn_scope: TurnScope,
        purpose: Option<&'static str>,
        mut output: TurnOutput<'_>,
    ) -> Result<(), AppError> {
        let started = std::time::Instant::now();
        let tx = output.tx;
        let question = question.trim();
        if question.is_empty() || question.chars().count() > 8000 {
            return Err(AppError::validation(
                "question",
                "Enter a question of up to 8,000 characters.",
            ));
        }
        self.check_budget().await?;
        let repo = ConversationRepo::new(self.db.clone());
        let mut history = Vec::new();
        let mut agent = None;
        let select = match &mut turn_scope {
            TurnScope::Regular(_, select) => select.take(),
            _ => None,
        };
        let (conversation_id, scope) = match (turn_scope, conversation) {
            (TurnScope::Agent(scope, options), _) => {
                agent = Some(options);
                let id = repo
                    .create(topic, scope.clone(), question.chars().take(90).collect())
                    .await?;
                (id, scope)
            }
            (TurnScope::GraphPair(pair), _) => {
                self.check_chat_index(topic, &pair).await?;
                let id = repo
                    .create_for_graph_pair(topic, pair, question.chars().take(90).collect())
                    .await?;
                (id, pair.to_vec())
            }
            (TurnScope::Regular(scope, _), Some(id)) => {
                let saved = repo.get(id).await?;
                if saved.summary.topic_id != topic {
                    return Err(AppError::not_found("conversation"));
                }
                if !scope.is_empty() && scope != saved.scope_paper_ids {
                    return Err(AppError::validation(
                        "scope",
                        "Update the conversation’s source selection before sending.",
                    ));
                }
                if saved.scope_paper_ids.is_empty() && saved.scope_is_fixed {
                    return Err(AppError::validation(
                        "scope",
                        "Select ready papers or use all ready sources before sending.",
                    ));
                }
                self.check_chat_index(topic, &saved.scope_paper_ids).await?;
                let skip = saved.messages.len().saturating_sub(12);
                history.extend(saved.messages.into_iter().skip(skip));
                (id, saved.scope_paper_ids)
            }
            (TurnScope::Regular(scope, _), None) => {
                self.check_chat_index(topic, &scope).await?;
                let id = repo
                    .create(topic, scope.clone(), question.chars().take(90).collect())
                    .await?;
                (id, scope)
            }
        };
        if agent.is_none() && purpose.is_none() && output.trace.is_none() {
            output.activity = Some((started, Vec::new()));
        }
        let interactive = agent.is_none() && self.settings.models.is_nvidia() && purpose.is_none();
        if interactive {
            agent = Some(AgentPolicy::Standard(crate::agent::AgentOptions {
                deadline: started + std::time::Duration::from_secs(300),
                reviewer: self
                    .settings
                    .retrieval
                    .chat
                    .and_then(|c| c.reviewer)
                    .map(|model| (self.model.clone(), model.id().to_owned())),
                progress: |_| {},
            }));
        }
        let snapshot = repo.source_snapshot(topic, &scope).await?;
        repo.append_message(
            conversation_id,
            MessageRole::User,
            question.to_owned(),
            None,
            vec![],
        )
        .await?;
        let message_id = repo
            .append_message(
                conversation_id,
                MessageRole::Assistant,
                String::new(),
                None,
                vec![],
            )
            .await?;
        emit(
            tx,
            AnswerEvent::Started {
                conversation_id,
                message_id,
            },
        )
        .await?;
        output.step(AnswerStage::Searching);
        let deadline = agent.as_ref().map_or_else(
            || std::time::Instant::now() + std::time::Duration::from_secs(300),
            AgentPolicy::deadline,
        );
        let mut resolved = self.clone();
        let mut local = false;
        let work = async {
            if interactive && ambiguous_split(question) {
                let mut clarification = ValidatedAnswer::not_found();
                clarification.text = SPLIT_QUESTION.into();
                return Ok(clarification);
            }
            let choice = if interactive {
                resolve_source(&self.db, topic, &snapshot, question, &history).await?
            } else {
                SourceChoice::Selection
            };
            let (turn_scope, query) = match choice {
                SourceChoice::Selection => (None, retrieval_query(question, &history)),
                SourceChoice::Previous(id) => (Some(id), retrieval_query(question, &history)),
                SourceChoice::Named(id) => (Some(id), Cow::Borrowed(question)),
                SourceChoice::Resume(id, original) => (Some(id), Cow::Owned(original)),
                SourceChoice::Clarify => {
                    local = true;
                    let mut answer = ValidatedAnswer::not_found();
                    answer.text = if ValidatedAnswer::vietnamese(question) {
                        SOURCE_QUESTION_VI
                    } else {
                        SOURCE_QUESTION
                    }
                    .into();
                    return Ok(answer);
                }
            };
            let scope = turn_scope
                .as_ref()
                .map_or(scope.as_slice(), std::slice::from_ref);
            let single = snapshot.sole_ready_source();
            let local_scope = single.as_ref().map_or(scope, std::slice::from_ref);
            // Explicit agent evaluations exercise the requested policy alone.
            if (agent.is_none() || interactive)
                && let Some(answer) = self
                    .document_answer(topic, local_scope, question, &query, purpose, &mut output)
                    .await?
            {
                local = true;
                return Ok(answer);
            }
            if let Some(select) = select {
                output.progress(AnswerStage::CheckingModels);
                resolved.settings = select(scope.to_vec(), self.settings.clone()).await?;
                resolved.check_chat_index(topic, scope).await?;
                if self
                    .settings
                    .chat_retrieval()
                    .is_some_and(|c| c.embedding == domain::settings::ChatEmbedding::Auto)
                    && let Some(choice) = resolved.settings.chat_retrieval()
                {
                    match choice.embedding {
                        domain::settings::ChatEmbedding::Keyword => {
                            output.progress(AnswerStage::KeywordFallback)
                        }
                        domain::settings::ChatEmbedding::Sparse => {
                            output.progress(AnswerStage::SparseFallback)
                        }
                        _ => {}
                    }
                }
                output.progress(AnswerStage::Searching);
            }
            match agent {
                Some(AgentPolicy::Experiment(options)) => {
                    resolved
                        .investigate_experiment(topic, scope, &query, &options)
                        .await
                }
                Some(AgentPolicy::Standard(options)) => {
                    resolved
                        .investigate(topic, scope, &query, &options, interactive, |stage| {
                            output.progress(stage);
                        })
                        .await
                }
                None => {
                    resolved
                        .answer(topic, scope, question, history, purpose, &mut output)
                        .await
                }
            }
        };
        let result = tokio::select! {
            biased;
            () = tx.closed() => Err(ModelError::Cancelled.into()),
            () = tokio::time::sleep_until(deadline.into()) => Err(ModelError::Timeout.into()),
            answer = work => answer,
        };
        let activity = output.activity.take().map(|(start, steps)| AnswerActivity {
            retrieval: if local {
                None
            } else {
                resolved.settings.chat_retrieval()
            },
            model: if local {
                "Document evidence".into()
            } else {
                resolved.settings.reader().to_owned()
            },
            steps,
            elapsed_ms: start.elapsed().as_millis() as u64,
        });
        match result {
            Ok(mut answer) => {
                if answer.outcome == Outcome::Answered && !crate::validate::has_claim(&answer.text)
                {
                    answer = ValidatedAnswer::not_found();
                }
                if purpose.is_none() {
                    answer.scope_refusal(question, scope.len());
                }
                // Only the validated, persisted message can leave the server.
                if !repo
                    .finish_assisted_answer(
                        (conversation_id, message_id),
                        answer.text.clone(),
                        answer.outcome,
                        answer.flags.clone(),
                        Some((snapshot, answer.citations.clone())),
                        activity.clone(),
                    )
                    .await?
                {
                    if let Some(last) = output.trace.as_mut().and_then(|trace| trace.last_mut()) {
                        last.checked_value = None;
                        last.reason = AttemptReason::RevokedEvidence;
                    }
                    answer = ValidatedAnswer::not_found();
                    answer.scope_refusal(question, scope.len());
                    repo.finish_assisted_answer(
                        (conversation_id, message_id),
                        answer.text.clone(),
                        answer.outcome,
                        answer.flags.clone(),
                        None,
                        activity,
                    )
                    .await?;
                }
                emit(tx, AnswerEvent::Delta { text: answer.text }).await?;
                emit(
                    tx,
                    AnswerEvent::Completed {
                        outcome: answer.outcome,
                        citations: answer.citations,
                        flags: answer.flags,
                    },
                )
                .await
            }
            Err(error) => {
                let outcome = if matches!(error, AppError::BudgetExceeded { .. }) {
                    Outcome::RefusedBudget
                } else {
                    Outcome::Error
                };
                repo.finish_assisted_answer(
                    (conversation_id, message_id),
                    error.to_string(),
                    outcome,
                    vec![],
                    None,
                    activity,
                )
                .await?;
                Err(error)
            }
        }
    }

    async fn document_answer(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        question: &str,
        query: &str,
        purpose: Option<&'static str>,
        output: &mut TurnOutput<'_>,
    ) -> Result<Option<ValidatedAnswer>, AppError> {
        let tx = output.tx;
        let retriever = Retriever::new(
            self.db.clone(),
            self.embedder.clone(),
            RetrievalConfig::from(self.settings.as_ref()),
        );
        if purpose.is_none()
            && query == question
            && asks_author_count(question)
            && let [paper] = scope
        {
            let authors = store::authors::AuthorRepo::new(self.db.clone())
                .authors_of(*paper)
                .await?;
            if !authors.is_empty()
                && let Some(rows) = retriever.ordered_body(topic, scope).await?
            {
                for row in rows
                    .iter()
                    .take_while(|row| row.page_start == 1 && row.page_end == 1)
                {
                    if let Some(line) = row.text.lines().find(|line| matches_byline(line, &authors))
                    {
                        let sources = AnswerSources::new(std::slice::from_ref(row));
                        let mut answer = sources.validate(&format!("{} [S1]", authors.len()))?;
                        if let [citation] = answer.citations.as_mut_slice() {
                            citation.quote = line.trim().to_owned();
                            output.progress(AnswerStage::Calculating);
                            output.record(&sources, AttemptReason::VerifiedEvidence, None);
                            emit(
                                tx,
                                AnswerEvent::Sources {
                                    sources: sources.previews(),
                                },
                            )
                            .await?;
                            return Ok(Some(answer));
                        }
                    }
                }
            }
        }
        let collection = if purpose.is_none() && query == question {
            crate::collection::Plan::parse(question)
        } else {
            None
        };
        if collection.is_some() && scope.len() != 1 {
            output.record(&AnswerSources::new(&[]), AttemptReason::IncompleteSet, None);
            let mut answer = ValidatedAnswer::not_found();
            answer.text = "Select one paper so I can verify the complete set of entries.".into();
            return Ok(Some(answer));
        }
        if purpose.is_none()
            && query == question
            && let Some(chart) = crate::visual::Decrease::parse(question)
        {
            let mut refusal = ValidatedAnswer::not_found();
            if scope.len() != 1 {
                refusal.text = "Select one paper to verify the chart.".into();
                return Ok(Some(refusal));
            }
            let Some((page, key, n)) = retriever
                .ordered_body(topic, scope)
                .await?
                .and_then(|body| chart.target(&body))
            else {
                refusal.text =
                    "I couldn't identify a unique chart and the full set of positions.".into();
                return Ok(Some(refusal));
            };
            let Some(verifier) = &self.image_verifier else {
                refusal.text = format!(
                    "I found {key} on PDF page {page}. Visual verification is disabled, so I couldn't check the values."
                );
                return Ok(Some(refusal));
            };
            let Some(passage) = retriever
                .page_snapshot(topic, scope, Some(page), Some(key.clone()))
                .await
                .map_err(|e| retrieval_error(SearchError::Store(e)))?
            else {
                return Ok(Some(refusal));
            };
            output.progress(AnswerStage::InspectingPage(page));
            let observed = verifier
                .inspect(
                    topic,
                    passage.paper_id,
                    page,
                    PdfVisual::Page,
                    VisualProperty::Series,
                    &chart.prompt(&key, n),
                )
                .await?;
            let Some(value) = observed.and_then(|s| chart.calculate(&s, n)) else {
                refusal.text = format!(
                    "I couldn't verify all {n} pairs of values in {key} on PDF page {page}."
                );
                return Ok(Some(refusal));
            };
            output.progress(AnswerStage::Calculating);
            return cite_visual(passage, &format!("{value} [S1]"), output).await;
        }
        // Prefer complete numeric evidence even when a local vision reader is available.
        if purpose.is_none()
            && query == question
            && let Some(answer) =
                crate::agent::pdf_comparison(&retriever, topic, scope, question).await?
        {
            output.progress(AnswerStage::Calculating);
            return Ok(Some(answer));
        }
        let mut missing_embedded_count = false;
        if purpose.is_none()
            && let Some((page, color)) = boxed_url_question(question)
        {
            output.progress(AnswerStage::Opening);
            let matches = retriever
                .boxed_urls(topic, scope, page, color)
                .await
                .map_err(|error| retrieval_error(SearchError::Store(error)))?;
            match matches.as_slice() {
                [] => {}
                [passage] => {
                    let url = passage
                        .text
                        .split_once('\n')
                        .and_then(|(_, url)| pdf_url_label(url));
                    if let Some(url) = url {
                        let sources = AnswerSources::new(&matches);
                        let answer = sources.validate(&format!("`{url}` [S1]."))?;
                        emit(
                            tx,
                            AnswerEvent::Sources {
                                sources: sources.previews(),
                            },
                        )
                        .await?;
                        return Ok(Some(answer));
                    }
                    return Ok(Some(ValidatedAnswer::not_found()));
                }
                _ => return Ok(Some(ValidatedAnswer::not_found())),
            }
        }
        if purpose.is_none()
            && collection.is_none()
            && let Some(verifier) = &self.image_verifier
            && let Some((page, property)) = visual_question(question)
        {
            output.progress(AnswerStage::Opening);
            let passage = retriever
                .image_region(topic, scope, page)
                .await
                .map_err(|error| retrieval_error(SearchError::Store(error)))?;
            if let Some(passage) = passage {
                if let Some(answer) = verified_visual_answer(
                    topic,
                    verifier.as_ref(),
                    passage,
                    property,
                    question,
                    output,
                )
                .await?
                {
                    return Ok(Some(answer));
                }
                let mut refusal = ValidatedAnswer::not_found();
                refusal.text =
                    "I couldn’t verify the requested detail in the original PDF image.".into();
                return Ok(Some(refusal));
            }
            missing_embedded_count = property == VisualProperty::Count;
        }
        if purpose.is_none()
            && let Some((labels, condition)) = chart_gap_question(question)
        {
            output.progress(AnswerStage::Calculating);
            let rows = retriever
                .chart_series(topic, scope)
                .await
                .map_err(|error| retrieval_error(SearchError::Store(error)))?;
            let sources = AnswerSources::new(&rows);
            if let Some(answer) = sources.country_chart_gap(labels, &condition)? {
                emit(
                    tx,
                    AnswerEvent::Sources {
                        sources: sources.previews(),
                    },
                )
                .await?;
                return Ok(Some(answer));
            }
            return Ok(Some(ValidatedAnswer::not_found()));
        }
        if purpose.is_none()
            && let Some(condition) = country_max_condition(question)
        {
            output.progress(AnswerStage::Calculating);
            let rows = retriever
                .chart_series(topic, scope)
                .await
                .map_err(|error| retrieval_error(SearchError::Store(error)))?;
            let sources = AnswerSources::new(&rows);
            if let Some(answer) = sources.country_chart_max(&condition)? {
                emit(
                    tx,
                    AnswerEvent::Sources {
                        sources: sources.previews(),
                    },
                )
                .await?;
                return Ok(Some(answer));
            }
        }
        if purpose.is_none()
            && let Some((metric, operands)) = count_operands(question)
        {
            output.progress(AnswerStage::Calculating);
            let rows = retriever
                .count_rows(topic, scope, metric, operands)
                .await
                .map_err(|error| retrieval_error(SearchError::Store(error)))?;
            let sources = AnswerSources::new(&rows);
            if let Some(answer) = sources.verify_count_difference(question) {
                emit(
                    tx,
                    AnswerEvent::Sources {
                        sources: sources.previews(),
                    },
                )
                .await?;
                return Ok(Some(answer));
            }
        }
        if purpose.is_none()
            && collection.is_none()
            && let Some(verifier) = &self.image_verifier
            && let Some(target) = if let Some(target) = visual_page_question(question) {
                Some(target)
            } else if query == question
                && let Some(part) = crate::visual::diagram_part(question)
                && let Some(body) = retriever.ordered_body(topic, scope).await?
            {
                crate::visual::diagram_target(&part, &body)
            } else {
                None
            }
            && let Some(passage) = retriever
                .page_snapshot(topic, scope, target.page, target.caption)
                .await
                .map_err(|error| retrieval_error(SearchError::Store(error)))?
            && let Some(answer) = verified_visual_answer(
                topic,
                verifier.as_ref(),
                passage,
                target.property,
                question,
                output,
            )
            .await?
        {
            return Ok(Some(answer));
        }
        if missing_embedded_count {
            let mut refusal = ValidatedAnswer::not_found();
            refusal.text = "I couldn’t verify a count from the original PDF. Select one paper and specify its PDF page.".into();
            return Ok(Some(refusal));
        }
        if retriever.image_only(topic, scope).await? {
            if purpose.is_none()
                && query == question
                && collection.is_none()
                && let [paper] = scope
                && let Some(verifier) = &self.image_verifier
                && let Some(property) = crate::visual::sole_page_property(question)
                && PaperRepo::new(self.db.clone())
                    .get(*paper)
                    .await?
                    .page_count
                    == Some(1)
                && let Some(passage) = retriever.page_snapshot(topic, scope, Some(1), None).await?
                && let Some(answer) = verified_visual_answer(
                    topic,
                    verifier.as_ref(),
                    passage,
                    property,
                    question,
                    output,
                )
                .await?
            {
                return Ok(Some(answer));
            }
            output.record(&AnswerSources::new(&[]), AttemptReason::ImageOnly, None);
            emit(
                tx,
                AnswerEvent::Sources {
                    sources: Vec::new(),
                },
            )
            .await?;
            let mut answer = ValidatedAnswer::not_found();
            answer.text = if self.image_verifier.is_some() && purpose.is_none() {
                "This paper has images but no searchable text. Specify a PDF page number for a visual question, or import an OCR copy."
            } else {
                "This paper has images but no searchable text. Import a copy with OCR so I can search it."
            }.into();
            return Ok(Some(answer));
        }
        if let Some(plan) = collection {
            output.progress(AnswerStage::Calculating);
            let scan = retriever.ordered_body(topic, scope).await?;
            let limit = RetrievalConfig::from(self.settings.as_ref()).top_n;
            if let Some(checked) = plan.execute(scan.as_deref().unwrap_or_default(), limit)? {
                let sources = AnswerSources::new(&checked.passages);
                output.record(&sources, AttemptReason::VerifiedEvidence, None);
                if let Some(last) = output.trace.as_mut().and_then(|trace| trace.last_mut()) {
                    last.checked_value = Some(checked.value);
                }
                emit(
                    tx,
                    AnswerEvent::Sources {
                        sources: sources.previews(),
                    },
                )
                .await?;
                return Ok(Some(checked.answer));
            }
            output.record(&AnswerSources::new(&[]), AttemptReason::IncompleteSet, None);
            let mut answer = ValidatedAnswer::not_found();
            answer.text =
                "I couldn't verify the complete set of entries in the selected source.".into();
            return Ok(Some(answer));
        }
        Ok(None)
    }

    async fn answer(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        question: &str,
        history: Vec<Message>,
        purpose: Option<&'static str>,
        output: &mut TurnOutput<'_>,
    ) -> Result<ValidatedAnswer, AppError> {
        let tx = output.tx;
        let retriever = Retriever::new(
            self.db.clone(),
            self.embedder.clone(),
            RetrievalConfig::from(self.settings.as_ref()),
        );
        let query = retrieval_query(question, &history).into_owned();
        let mut retrieval = if purpose.is_none() {
            Some(
                retriever
                    .retrieve_mode(topic, scope, &query, self.settings.graph.assisted_chat)
                    .await
                    .map_err(retrieval_error)?,
            )
        } else {
            None
        };
        let checks = AnswerChecks {
            question,
            compared: retrieval
                .as_ref()
                .and_then(|result| result.comparison_papers),
            numeric: retrieval
                .as_ref()
                .is_some_and(|result| result.detailed_comparison),
            requested_difference: purpose.is_none() && is_count_comparison(question),
            expected_parts: question_part_count(question),
            purpose,
        };
        let analysis_hits = if purpose.is_some() {
            self.analysis_passages(topic, scope, question).await?
        } else {
            Vec::new()
        };
        if let Some(result) = &mut retrieval {
            retriever
                .augment_evidence(topic, scope, &query, result, false)
                .await
                .map_err(retrieval_error)?;
            if checks.expected_parts == 1
                && checks.compared.is_none()
                && !checks.requested_difference
                && query == question
                && let Retrieval::Hits { passages, .. } = &mut result.retrieval
            {
                crate::evidence::rerank(question, passages);
                let visible = AnswerSources::new(passages).passages;
                if visible.len() >= 2
                    && let Some(row) = visible.first()
                    && visible.iter().all(|p| p.paper_id == row.paper_id)
                    && crate::verified::needs_header(question, &row.text)
                    && let Some(header) = retriever.overlapping_header(topic, scope, row).await?
                    && !visible.iter().any(|p| p.passage_id == header.passage_id)
                    && let Some(last) = visible.len().checked_sub(1)
                    && let Some(slot) = passages.get_mut(last)
                {
                    // Restore the original batch unless the replacement
                    // establishes a complete proof inside the prompt budget.
                    let displaced = std::mem::replace(slot, header);
                    if AnswerSources::new(passages)
                        .verified_lookup(question)?
                        .is_none()
                        && let Some(slot) = passages.get_mut(last)
                    {
                        *slot = displaced;
                    }
                }
            }
        }

        let turns: Vec<_> = history
            .into_iter()
            .filter_map(|m| match m.role {
                MessageRole::User => Some(InputMessage::User(m.content)),
                MessageRole::Assistant
                    if matches!(m.outcome, Some(Outcome::Answered | Outcome::NotFound)) =>
                {
                    Some(InputMessage::Assistant(m.content))
                }
                _ => None,
            })
            .collect();
        let normalized = question.to_ascii_lowercase();
        let rates = (purpose.is_none()
            && scope.len() == 1
            && query == question
            && checks.expected_parts == 1
            && checks.compared.is_none())
        .then(|| RatePlan::parse(&normalized))
        .flatten();
        let mut checked_candidates = false;
        let mut budget = TurnBudget::new(self.settings.retrieval.max_recovery_rounds);
        let mut first_partial: Option<PartialAnswer> = None;
        loop {
            if tx.is_closed() {
                return Err(ModelError::Cancelled.into());
            }
            let hits = match retrieval.as_ref().map(|result| &result.retrieval) {
                Some(Retrieval::Hits { passages, .. }) => passages.as_slice(),
                Some(Retrieval::NotRelevant { .. }) => &[],
                None => &analysis_hits,
            };
            let mut sources = AnswerSources::new(hits);
            let mut previous: Vec<_> = sources.passages.iter().map(|hit| hit.passage_id).collect();
            if let Some(plan) = &rates {
                emit(
                    tx,
                    AnswerEvent::Sources {
                        sources: sources.previews(),
                    },
                )
                .await?;
                let mut decision = plan.evaluate(&sources)?;
                if !checked_candidates && let Decision::Answer(answer) = &decision {
                    let candidates = retriever
                        .operand_candidates(topic, scope, plan.labels)
                        .await?;
                    if !candidates
                        .as_deref()
                        .is_some_and(|all| plan.confirmed(answer, all))
                    {
                        decision = Decision::Conflict;
                    }
                }
                if matches!(decision, Decision::Missing)
                    && budget.take(Gap::MissingOperand)
                    && let Some(candidates) = retriever
                        .operand_candidates(topic, scope, plan.labels)
                        .await?
                    && let Some(passages) = plan.expand(
                        &sources,
                        candidates,
                        RetrievalConfig::from(self.settings.as_ref()).top_n.min(10),
                    )
                {
                    checked_candidates = true;
                    output.record(&sources, AttemptReason::MissingOperand, None);
                    if let Some(result) = &mut retrieval {
                        let degraded =
                            matches!(result.retrieval, Retrieval::Hits { degraded: true, .. });
                        result.retrieval = Retrieval::Hits { passages, degraded };
                        continue;
                    }
                    return Ok(ValidatedAnswer::not_found());
                }
                let (answer, reason) = match decision {
                    Decision::Answer(answer) => (answer, AttemptReason::VerifiedEvidence),
                    Decision::Conflict => (
                        ValidatedAnswer::not_found(),
                        AttemptReason::AmbiguousEvidence,
                    ),
                    Decision::Missing => {
                        (ValidatedAnswer::not_found(), AttemptReason::MissingOperand)
                    }
                };
                output.record(&sources, reason, None);
                return Ok(answer);
            }
            let attempt = if sources.passages.is_empty() {
                output.record(&sources, AttemptReason::NoEvidence, None);
                Ok((ValidatedAnswer::not_found(), true, Vec::new()))
            } else {
                emit(
                    tx,
                    AnswerEvent::Sources {
                        sources: sources.previews(),
                    },
                )
                .await?;
                if checks.requested_difference
                    && let Some(answer) = sources.verify_count_difference(question)
                {
                    return Ok(answer);
                }
                if checks.purpose.is_none() && checks.compared.is_none() {
                    if checks.expected_parts == 1
                        && query == question
                        && let Some(answer) = sources.verified_lookup(question)?
                    {
                        let reason = if answer.outcome == Outcome::Answered {
                            AttemptReason::VerifiedEvidence
                        } else {
                            AttemptReason::AmbiguousEvidence
                        };
                        output.record(&sources, reason, None);
                        return Ok(answer);
                    }
                    if let Some(answer) = sources.chart_response_label(question)? {
                        return Ok(answer);
                    }
                }
                let context = CallContext {
                    topic_id: Some(topic),
                    model: self.settings.models.answer().to_owned(),
                    operation: if purpose.is_some() {
                        UsageOperation::Analysis
                    } else {
                        UsageOperation::Answer
                    },
                };
                let requested = first_partial
                    .as_ref()
                    .map_or(question, |partial| partial.question.as_str());
                let mut request = sources.request(context, &turns, requested);
                if let Some(instructions) = purpose {
                    request.instructions.push('\n');
                    request.instructions.push_str(instructions);
                } else if checks.expected_parts > 1 {
                    request.instructions.push_str("\nUse the shortest supported answer. Put each cited statement on its own line, with a current source marker in every sentence. For numerical findings, quote a complete source sentence or labelled table row verbatim on one line beginning with > and ending with a source marker. Leave comparisons unresolved when the supplied headings do not clearly identify both operands.");
                    if let Some(partial) = &first_partial {
                        let markers = sources
                            .passages
                            .iter()
                            .enumerate()
                            .filter(|(_, passage)| {
                                partial.new_sources.contains(&passage.passage_id)
                            })
                            .map(|(index, _)| format!("[S{}]", index + 1))
                            .collect::<Vec<_>>()
                            .join(", ");
                        request.instructions.push_str(&format!(
                            "\nAnswer only the question supplied in this message. Copy one or two complete sentences or source lines that directly answer it. Do not paraphrase, add list numbering, or infer missing icons or labels. Use > followed by the exact source text and its marker on each line. If the question contains multiple numbered parts, prefix each quotation with the matching Part N: label. Use only these new source markers: {markers}. Write NOT_FOUND if they do not contain a direct answer."
                        ));
                    } else {
                        request.instructions.push_str(&format!(
                            "\nThe question has {} parts in the order asked. Start every supported line with its part label, such as Part 1: or Part 2:. Keep the original numbers when earlier parts are missing. For an unsupported part, write Missing: Part N on its own line. Example: Part 1: The result is described in the appendix [S1].\nMissing: Part 2",
                            checks.expected_parts
                        ));
                    }
                } else {
                    request.instructions.push_str("\nStart with the shortest supported direct answer, using the prefix Answer: and a citation. Then put each additional cited statement on its own line. Every sentence needs its own current source marker. If parts of the question lack evidence, finish with a separate line beginning Missing:. For numerical findings, quote one complete source sentence or labelled table row verbatim, using a line beginning with > and ending with one source marker. Use one line for the whole quote. Leave comparisons unresolved when the supplied headings do not clearly identify both operands.");
                    let lower = requested.to_ascii_lowercase();
                    if answer_scope::open_question(requested) {
                        request.instructions.push_str("\nSupply the requested value, name or explanation. A bare yes or no is insufficient. Match every named subject and qualifier to the cited source. Never substitute a similar entity.");
                    }
                    if lower.contains(" or ")
                        && (lower.contains("which one ")
                            || lower.contains("which of the two ")
                            || lower.starts_with("did more "))
                    {
                        request.instructions.push_str("\nThis question asks you to choose between named alternatives. State the supported alternative by name. A bare yes or no does not answer it.");
                    }
                }
                if checks.compared.is_some() {
                    request.instructions.push_str(" Compare the two papers only where current passages support a comparison. When evidence is available from just one paper, explain the supported side and indicate the evidence gap for the other.");
                }
                if checks.numeric {
                    request.instructions.push_str(" For numerical findings, quote one complete sentence or a complete labeled table excerpt verbatim, including model, variant, dataset, metric, and condition wherever the source states them. Put each quantitative quotation in its own paragraph, on a single line prefixed with > and followed by exactly one current source marker. Do not paraphrase numerical results or include figures in commentary. Use qualitative prose for synthesis and describe gaps when table labels cannot be associated with values.");
                }
                if checks.requested_difference {
                    request.instructions.push_str(" The requested count difference could not be verified from labelled rows. Report any available count evidence as separate verbatim quotations and mark the difference as missing.");
                }
                let recovery = first_partial.as_ref().map(|partial| RecoveryClaims {
                    parts: &partial.missing,
                    new_sources: &partial.new_sources,
                });
                if !sources
                    .fit(
                        self.model.as_ref(),
                        &mut request,
                        &turns,
                        requested,
                        recovery.is_some(),
                    )
                    .await
                {
                    output.record(&sources, AttemptReason::ContextLimit, None);
                    Err(AppError::ModelUnavailable {
                        reason: "The question and required sources exceed the model context. Try a narrower selection.".into(),
                    })
                } else {
                    if previous.len() != sources.passages.len() {
                        previous.truncate(sources.passages.len());
                        emit(
                            tx,
                            AnswerEvent::Sources {
                                sources: sources.previews(),
                            },
                        )
                        .await?;
                    }
                    match self.check_budget().await {
                        Ok(()) => {
                            self.generate_answer(
                                &sources,
                                request,
                                &checks,
                                recovery.as_ref(),
                                output,
                            )
                            .await
                        }
                        Err(error) => Err(error),
                    }
                }
            };

            if let Some(mut partial) = first_partial.take() {
                if let Ok((answer, _, missing)) = attempt
                    && answer.outcome == Outcome::Answered
                    && partial.missing.iter().any(|part| !missing.contains(part))
                    && partial.answer.append_recovery(
                        answer,
                        partial.missing.iter().any(|part| missing.contains(part)),
                    )
                {
                    return Ok(partial.answer);
                }
                emit(
                    tx,
                    AnswerEvent::Sources {
                        sources: partial.previews,
                    },
                )
                .await?;
                return Ok(partial.answer);
            }
            let (answer, retry, missing) = attempt?;
            if checks.purpose.is_none()
                && checks.compared.is_none()
                && answer.outcome == Outcome::Answered
                && !missing.is_empty()
                && missing.len() < checks.expected_parts
                && let Some(followup) = missing_part_question(question, &missing)
                && budget.take(Gap::MissingPart)
            {
                let cited = answer
                    .citations
                    .iter()
                    .filter_map(|citation| citation.passage_id)
                    .collect();
                let new_hits = retriever
                    .recover_parts(topic, scope, question, sources.passages, &cited, &missing)
                    .await;
                if let Ok(Some(passages)) = new_hits {
                    let retry = AnswerSources::new(&passages);
                    let new_sources: HashSet<_> = retry
                        .passages
                        .iter()
                        .filter(|hit| !previous.contains(&hit.passage_id))
                        .map(|hit| hit.passage_id)
                        .collect();
                    let anchors_preserved = previous.iter().enumerate().all(|(index, id)| {
                        !cited.contains(id)
                            || retry
                                .passages
                                .get(index)
                                .is_some_and(|hit| hit.passage_id == *id)
                    });
                    let previews = sources.previews();
                    if !new_sources.is_empty()
                        && anchors_preserved
                        && let Some(result) = &mut retrieval
                    {
                        let degraded =
                            matches!(result.retrieval, Retrieval::Hits { degraded: true, .. });
                        result.retrieval = Retrieval::Hits { passages, degraded };
                        first_partial = Some(PartialAnswer {
                            answer,
                            missing,
                            previews,
                            new_sources,
                            question: followup,
                        });
                        continue;
                    }
                }
            }
            if retry
                && let Some(result) = &mut retrieval
                && budget.take(if previous.is_empty() {
                    Gap::NoHits
                } else {
                    Gap::Refusal
                })
                && retriever
                    .augment_evidence(topic, scope, &query, result, true)
                    .await
                    .map_err(retrieval_error)?
                && let Retrieval::Hits { passages, .. } = &result.retrieval
                && AnswerSources::new(passages)
                    .passages
                    .iter()
                    .any(|hit| !previous.contains(&hit.passage_id))
            {
                continue;
            }
            if previous.is_empty() {
                emit(
                    tx,
                    AnswerEvent::Sources {
                        sources: Vec::new(),
                    },
                )
                .await?;
            }
            return Ok(answer);
        }
    }

    async fn generate_answer(
        &self,
        sources: &AnswerSources<'_>,
        request: GenerationRequest,
        checks: &AnswerChecks<'_>,
        recovery: Option<&RecoveryClaims<'_>>,
        output: &mut TurnOutput<'_>,
    ) -> Result<(ValidatedAnswer, bool, Vec<usize>), AppError> {
        output.step(AnswerStage::Reading);
        let context = request.context.clone();
        let mut stream = self.model.stream_text(request);
        let mut text = String::new();
        while let Some(event) = stream.next().await {
            match event? {
                TextEvent::Delta(delta) => {
                    if text.len().saturating_add(delta.len()) > 1_000_000 {
                        return Err(AppError::ModelUnavailable {
                            reason: "The answer exceeded the size limit.".into(),
                        });
                    }
                    text.push_str(&delta);
                }
                TextEvent::Completed(_) if !text.trim().is_empty() => {
                    drop(stream);
                    output.step(AnswerStage::Reviewing);
                    let (mut answer, missing) = if checks.purpose.is_none() {
                        sources.validate_chat(
                            &text,
                            checks.requested_difference,
                            checks.expected_parts,
                            recovery,
                            checks.compared.is_none().then_some(checks.question),
                        )?
                    } else {
                        (sources.validate(&text)?, Vec::new())
                    };
                    if answer.outcome == Outcome::Answered {
                        if let Some(instructions) = checks.purpose {
                            crate::analysis::validate_sections(&answer, instructions)?;
                        }
                        if let Some(papers) = checks.compared {
                            let covered = papers
                                .iter()
                                .filter(|paper| {
                                    answer
                                        .citations
                                        .iter()
                                        .any(|citation| citation.paper_id.as_ref() == Some(paper))
                                })
                                .count();
                            match covered {
                                0 => answer = ValidatedAnswer::not_found(),
                                1 => answer.text.push_str("\n\nThis answer has cited evidence for only one of the selected papers."),
                                _ => {}
                            }
                        }
                    }
                    if answer.outcome == Outcome::Answered
                        && !self
                            .supports_draft(context, checks.question, sources, &answer)
                            .await?
                    {
                        answer = ValidatedAnswer::not_found();
                    }
                    let retry = is_model_refusal(&text);
                    if output.trace.is_some() {
                        let reason = if retry {
                            AttemptReason::ModelRefusal
                        } else if answer.outcome == Outcome::Answered {
                            AttemptReason::Accepted
                        } else {
                            AttemptReason::RejectedDraft
                        };
                        output.record(sources, reason, Some(text));
                    }
                    return Ok((answer, retry, missing));
                }
                TextEvent::Completed(_) => break,
            }
        }
        Err(AppError::ModelUnavailable {
            reason: "The answer stream ended without a complete response. Please retry.".into(),
        })
    }
}

pub(crate) async fn within_deadline<T>(
    limit: std::time::Duration,
    work: impl Future<Output = Result<T, AppError>>,
) -> Result<T, AppError> {
    tokio::time::timeout(limit, work)
        .await
        .unwrap_or_else(|_| Err(ModelError::Timeout.into()))
}

#[cfg(test)]
mod deadline_tests {
    use super::*;

    #[test]
    fn reject_partial_lists_and_qualified_counts() {
        let names = ["Ada Reid".to_owned(), "Jan Doe".to_owned()];
        assert!(!matches_byline("Ada Reid, Jan Doe & Ted Kim", &names));
        assert!(!matches_byline("Ada Reid et al.", &names));
        assert!(!matches_byline("Jan Doe & Ada Reid", &names));
        assert!(!asks_author_count(
            "How many authors have an affiliation in France?"
        ));
        assert!(!asks_author_count(
            "How many authors does this paper have and who are they?"
        ));
        assert!(asks_author_count(
            "A paper describes satellites. Tell me the number of authors of this paper. Your answer should be an integer."
        ));
    }

    #[tokio::test]
    async fn a_stalled_reader_has_a_terminal_error() {
        let result =
            within_deadline::<()>(std::time::Duration::from_millis(5), std::future::pending())
                .await;
        assert!(
            matches!(result,Err(AppError::ModelUnavailable{reason}) if reason==ModelError::Timeout.to_string())
        );
    }
}
