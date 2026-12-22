//! Conversation data returned to the notebook UI.
use crate::{
    dto::{AnswerActivity, CitationView},
    enums::{AnswerFlag, MessageRole, Outcome},
    ids::{ConversationId, MessageId, PaperId, TopicId},
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationSummary {
    pub id: ConversationId,
    pub topic_id: TopicId,
    pub title: String,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationView {
    pub summary: ConversationSummary,
    #[serde(default)]
    pub scope_mode: Option<ConversationScope>,
    pub scope_paper_ids: Vec<PaperId>,
    pub messages: Vec<MessageView>,
}

/// Whether a conversation follows topic readiness or keeps its selected papers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationScope {
    AllReady,
    Fixed,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MessageView {
    pub id: MessageId,
    pub role: MessageRole,
    pub content: String,
    pub outcome: Option<Outcome>,
    pub flags: Vec<AnswerFlag>,
    pub citations: Vec<CitationView>,
    #[serde(default)]
    pub activity: Option<AnswerActivity>,
}
