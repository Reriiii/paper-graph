//! Generate a short, cited similarity explanation only when a user opens the link.
use crate::{ask::AskService, prompt::AnswerSources};
use domain::{
    dto::{ConnectionDetail, ConnectionEvidence, GraphEdgeIdentity},
    enums::{ConnectionKind, Outcome, UsageOperation},
    error::AppError,
    ids::ConnectionId,
};
use futures::StreamExt;
use llm::traits::{CallContext, TextEvent};
use store::connections::ConnectionRepo;

impl AskService {
    /// Read a connection and, when needed, explain it using one source per endpoint.
    /// Invalid or unavailable output leaves the score visible and permits retrying.
    ///
    /// # Errors
    /// Returns a storage error if reading or caching the connection fails.
    pub async fn describe_connection(
        &self,
        id: ConnectionId,
        expected: Option<GraphEdgeIdentity>,
    ) -> Result<ConnectionDetail, AppError> {
        let repo = ConnectionRepo::new(self.db.clone());
        let (topic, detail) = if let Some(expected) = expected {
            (expected.topic_id, repo.detail_scoped(expected).await?)
        } else {
            repo.detail(id).await?
        };
        let [from, to] = detail.papers.each_ref().map(|paper| paper.paper_id);
        let ConnectionEvidence::Similar { description, .. } = &detail.evidence else {
            return Ok(detail);
        };
        if description.is_some() || self.check_budget().await.is_err() {
            return Ok(detail);
        }
        let ids = detail.papers.each_ref().map(|p| p.paper_id);
        let question = "Describe what these two papers share in one short sentence, citing both sources [S1, S2].";
        let hits = self.analysis_passages(topic, &ids, question).await?;
        let Some(pair) = hits
            .get(..2)
            .filter(|pair| pair.iter().map(|p| p.paper_id).eq(ids))
        else {
            return Ok(detail);
        };
        let sources = AnswerSources::new(pair);
        let request = sources.request(
            CallContext {
                operation: UsageOperation::LinkDescription,
                topic_id: Some(topic),
                model: self.settings.models.utility_model.clone(),
            },
            &[],
            question,
        );
        if self.check_budget().await.is_err() {
            return Ok(detail);
        }
        let mut stream = self.model.stream_text(request);
        let mut output = String::new();
        while let Some(event) = stream.next().await {
            match event {
                Ok(TextEvent::Delta(delta)) if output.len().saturating_add(delta.len()) <= 4096 => {
                    output.push_str(&delta)
                }
                Ok(TextEvent::Completed(_)) => {
                    let Ok(answer) = sources.validate(&output) else {
                        break;
                    };
                    if answer.outcome == Outcome::Answered
                        && answer.flags.is_empty()
                        && pair.iter().all(|p| {
                            answer
                                .citations
                                .iter()
                                .any(|c| c.passage_id == Some(p.passage_id))
                        })
                    {
                        let mut candidate = detail.clone();
                        if let ConnectionEvidence::Similar {
                            description,
                            cited_passage_ids,
                            ..
                        } = &mut candidate.evidence
                        {
                            *description = Some(answer.text);
                            *cited_passage_ids = pair.iter().map(|p| p.passage_id).collect();
                        }
                        let identity = GraphEdgeIdentity {
                            topic_id: topic,
                            connection_id: id,
                            kind: ConnectionKind::Similar,
                            from,
                            to,
                        };
                        match repo
                            .cache_description_scoped(
                                identity,
                                candidate.clone(),
                                &answer.citations,
                            )
                            .await
                        {
                            Ok(()) => return Ok(candidate),
                            Err(store::db::StoreError::NotFound { .. }) => return Ok(detail),
                            Err(error) => return Err(error.into()),
                        }
                    }
                    break;
                }
                _ => break,
            }
        }
        Ok(detail)
    }
}
