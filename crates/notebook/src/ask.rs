//! Question answering with topic isolation, streaming, and durable citation snapshots.
use crate::{prompt::AnswerSources, validate::ValidatedAnswer};
use domain::{
    dto::AnswerEvent,
    enums::{MessageRole, Outcome, PaperStatus, UsageOperation},
    error::AppError,
    ids::{ConversationId, PaperId, TopicId},
    settings::Settings,
};
use futures::StreamExt;
use llm::traits::{CallContext, Embedder, InputMessage, LanguageModel, ModelError, TextEvent};
use search::hybrid::{Retrieval, RetrievalConfig, RetrievedPassage, Retriever, SearchError};
use std::{borrow::Cow, sync::Arc};
use store::{
    conversations::{ConversationRepo, Message},
    db::Db,
    papers::PaperRepo,
    passages::PassageRepo,
    topics::TopicRepo,
    usage::{UsageRepo, month_bounds},
};
use time::OffsetDateTime;
use tokio::sync::mpsc::Sender;

/// Per-request providers and settings, shared by analysis and Q&A.
#[derive(Clone)]
pub struct AskService {
    pub db: Db,
    pub settings: Arc<Settings>,
    pub model: Arc<dyn LanguageModel>,
    pub embedder: Arc<dyn Embedder>,
    pub key_configured: bool,
}

async fn emit(tx: &Sender<AnswerEvent>, event: AnswerEvent) -> Result<(), AppError> {
    tx.send(event)
        .await
        .map_err(|_| ModelError::Cancelled.into())
}

// A conjunction alone can introduce a new topic. Require a question about a
// prior subject, e.g. "How is it trained?" or "What are its limitations?".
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

fn retrieval_query<'a>(question: &'a str, history: &[Message]) -> Cow<'a, str> {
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

impl AskService {
    /// Prevent an unavailable or over-budget request before asking for an embedding.
    pub async fn check_budget(&self) -> Result<(), AppError> {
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

    async fn retrieve(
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
            let Some(p) = passages
                .for_paper(id)
                .await?
                .into_iter()
                .find(|p| !p.is_reference)
            else {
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
        let (conversation_id, scope) = if let Some(id) = conversation {
            let saved = repo.get(id).await?;
            if saved.summary.topic_id != topic {
                return Err(AppError::not_found("conversation"));
            }
            if !scope.is_empty() && scope != saved.scope_paper_ids {
                return Err(AppError::validation(
                    "scope",
                    "Start a new conversation to change the paper selection.",
                ));
            }
            if saved.scope_paper_ids.is_empty() && repo.was_scoped(id).await? {
                return Err(AppError::validation(
                    "scope",
                    "The selected papers were removed. Start a new conversation.",
                ));
            }
            let skip = saved.messages.len().saturating_sub(12);
            history.extend(saved.messages.into_iter().skip(skip));
            (id, saved.scope_paper_ids)
        } else {
            let id = repo
                .create(topic, scope.clone(), question.chars().take(90).collect())
                .await?;
            (id, scope)
        };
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
        let result = self
            .answer(topic, &scope, question, history, purpose, tx)
            .await;
        match result {
            Ok(answer) => {
                let citations = answer.snapshots();
                repo.finish_answer(
                    conversation_id,
                    message_id,
                    answer.text,
                    answer.outcome,
                    answer.flags.clone(),
                    citations,
                )
                .await?;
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
                repo.finish_answer(
                    conversation_id,
                    message_id,
                    error.to_string(),
                    outcome,
                    vec![],
                    vec![],
                )
                .await?;
                Err(error)
            }
        }
    }

    async fn answer(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        question: &str,
        history: Vec<Message>,
        purpose: Option<&'static str>,
        tx: &Sender<AnswerEvent>,
    ) -> Result<ValidatedAnswer, AppError> {
        let hits = if purpose.is_some() {
            self.analysis_passages(topic, scope, question).await?
        } else {
            self.retrieve(topic, scope, &retrieval_query(question, &history))
                .await?
        };
        let sources = AnswerSources::new(&hits);
        emit(
            tx,
            AnswerEvent::Sources {
                sources: sources.previews(),
            },
        )
        .await?;
        if hits.is_empty() {
            return Ok(ValidatedAnswer::not_found());
        }
        self.check_budget().await?;
        let context = CallContext {
            topic_id: Some(topic),
            model: self.settings.models.answer_model.clone(),
            operation: if purpose.is_some() {
                UsageOperation::Analysis
            } else {
                UsageOperation::Answer
            },
        };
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
        let mut request = sources.request(context, &turns, question);
        if let Some(instructions) = purpose {
            request.instructions.push('\n');
            request.instructions.push_str(instructions)
        }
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
                    emit(tx, AnswerEvent::Delta { text: delta }).await?;
                }
                TextEvent::Completed(_) if !text.trim().is_empty() => {
                    let answer = sources.validate(&text)?;
                    if let Some(instructions) = purpose
                        && answer.outcome == Outcome::Answered
                    {
                        crate::analysis::validate_sections(&answer, instructions)?;
                    }
                    return Ok(answer);
                }
                TextEvent::Completed(_) => break,
            }
        }
        Err(AppError::ModelUnavailable {
            reason: "The answer stream ended without a complete response. Please retry.".into(),
        })
    }
}
