//! Persists scoped conversations, ordered messages, and citation snapshots.

use std::{collections::HashSet, fmt, str::FromStr};

use domain::{
    dto::{AnswerActivity, CitationView},
    enums::{AnswerFlag, MessageRole, Outcome},
    ids::{CitationId, ConversationId, MessageId, NoteId, PaperId, PassageId, TopicId},
};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params, types::FromSql};
use time::OffsetDateTime;

use crate::{
    db::{Db, StoreError},
    passages::current_citation,
    timestamp,
};

const CONVERSATION_NOT_FOUND: StoreError = StoreError::NotFound {
    entity: "conversation",
};
const MAX_QUOTE_CHARS: usize = 300;

/// Conversation metadata for a topic's history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationSummary {
    /// The conversation's ID.
    pub id: ConversationId,
    /// The topic that owns the conversation.
    pub topic_id: TopicId,
    /// The editable display title.
    pub title: String,
    /// When the conversation was created.
    pub created_at: OffsetDateTime,
}

/// Conversation metadata, its current paper scope, and its history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversation {
    /// The conversation's metadata.
    pub summary: ConversationSummary,
    /// True even if all members of an originally fixed scope have been removed.
    pub scope_is_fixed: bool,
    /// The selected papers still in the topic.
    pub scope_paper_ids: Vec<PaperId>,
    /// Messages in ascending ordinal order.
    pub messages: Vec<Message>,
}

/// A stored user or assistant turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// The message's ID.
    pub id: MessageId,
    /// The conversation that owns the message.
    pub conversation_id: ConversationId,
    /// The message's zero-based position in the conversation.
    pub ordinal: i64,
    /// Who wrote the message.
    pub role: MessageRole,
    /// The user text or the assistant's validated answer.
    pub content: String,
    /// The answer outcome, when available for an assistant turn.
    pub outcome: Option<Outcome>,
    /// Citation validation findings.
    pub flags: Vec<AnswerFlag>,
    /// The model that generated the answer, when recorded.
    pub model: Option<String>,
    /// Optional activity for turns saved by newer versions.
    pub activity: Option<AnswerActivity>,
    /// The SQLite ID of the usage record, when recorded and still available.
    pub usage_record_id: Option<i64>,
    /// Citations in insertion order.
    pub citations: Vec<Citation>,
}

/// The single entity that owns a citation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CitationParent {
    /// A message containing the marker.
    Message(MessageId),
    /// A note containing the marker.
    Note(NoteId),
}

/// A citation's marker, optional live passage, and saved display text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCitation {
    /// The marker label, `S1` through `S10`.
    pub marker: String,
    /// The live passage, if available.
    pub passage_id: Option<PassageId>,
    /// The paper title at answer time.
    pub snapshot_paper_title: String,
    /// The page or page range at answer time.
    pub snapshot_page: String,
    /// The excerpt at answer time. Storage keeps at most 300 Unicode scalar values.
    pub snapshot_quote: String,
}

/// Authorized papers and their original file identities at the start of a turn.
/// Kept in memory only. An image label can survive replacement of the PDF.
pub struct SourceSnapshot {
    topic: TopicId,
    scope: Vec<PaperId>,
    identities: std::collections::HashMap<PaperId, SourceIdentity>,
}

#[derive(PartialEq)]
struct SourceIdentity {
    title: String,
    created: String,
    updated: String,
    digest: Option<String>,
    stored: Option<String>,
}

fn source_identities(
    db: &Connection,
    topic: TopicId,
    scope: &[PaperId],
) -> Result<std::collections::HashMap<PaperId, SourceIdentity>, StoreError> {
    let mut statement = db.prepare(
        "SELECT p.id,p.created_at,p.updated_at,p.content_hash,f.stored_name,p.title
         FROM topic_paper t JOIN paper p ON p.id=t.paper_id
         LEFT JOIN paper_file f ON f.paper_id=p.id
         WHERE t.topic_id=?1 AND p.status='ready'
         AND (?2='[]' OR p.id IN (SELECT value FROM json_each(?2)))",
    )?;
    let rows = statement.query_map(params![topic.get(), encode_scope(scope)], |row| {
        Ok((
            PaperId::new(row.get(0)?),
            SourceIdentity {
                created: row.get(1)?,
                updated: row.get(2)?,
                digest: row.get(3)?,
                stored: row.get(4)?,
                title: row.get(5)?,
            },
        ))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

impl SourceSnapshot {
    /// Ready papers inside this turn's authorized selection.
    pub fn ready_titles(&self) -> impl ExactSizeIterator<Item = (PaperId, &str)> {
        self.identities
            .iter()
            .map(|(&id, source)| (id, source.title.as_str()))
    }

    /// Resolve All sources for this turn only. Never narrow a fixed selection.
    #[must_use]
    pub fn sole_ready_source(&self) -> Option<PaperId> {
        if self.scope.is_empty() && self.identities.len() == 1 {
            self.identities.keys().next().copied()
        } else {
            None
        }
    }

    /// Whether both selections refer to the same source in the same topic.
    #[must_use]
    pub fn same_source(&self, other: &Self, paper: PaperId) -> bool {
        self.topic == other.topic
            && self
                .identities
                .get(&paper)
                .is_some_and(|stamp| other.identities.get(&paper) == Some(stamp))
    }

    fn valid(
        &self,
        db: &Connection,
        topic: TopicId,
        scope: &[PaperId],
        citations: &[CitationView],
    ) -> Result<bool, StoreError> {
        if self.topic != topic || self.scope != scope {
            return Ok(false);
        }
        let cited: Vec<_> = citations
            .iter()
            .filter_map(|c| c.paper_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        if cited.is_empty() {
            return Ok(citations.is_empty());
        }
        let current = source_identities(db, topic, &cited)?;
        Ok(cited.iter().all(|id| {
            self.identities
                .get(id)
                .is_some_and(|old| current.get(id) == Some(old))
        }))
    }
}

enum AnswerCitations {
    Snapshots(Vec<NewCitation>),
    Current(SourceSnapshot, Vec<CitationView>),
}

/// A stored citation and its parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Citation {
    /// The citation's ID.
    pub id: CitationId,
    /// The message or note that owns the citation.
    pub parent: CitationParent,
    /// The persisted citation data. The passage is cleared if its source is deleted.
    pub source: NewCitation,
}

/// Reads and writes conversation history through a shared database handle.
#[derive(Debug, Clone)]
pub struct ConversationRepo {
    db: Db,
}

impl ConversationRepo {
    /// Creates a conversation repository for the given database.
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// Creates a conversation. An empty scope selects the whole topic.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] if the topic is absent or a scoped paper
    /// is outside the topic, or an error if the timestamp or database write fails.
    pub async fn create(
        &self,
        topic: TopicId,
        scope: Vec<PaperId>,
        title: String,
    ) -> Result<ConversationId, StoreError> {
        self.create_scoped(topic, scope, title, false).await
    }

    /// Creates a graph-launched conversation with two ready topic papers.
    ///
    /// # Errors
    /// Returns an error if the pair is invalid, either paper is unavailable, or the write fails.
    pub async fn create_for_graph_pair(
        &self,
        topic: TopicId,
        pair: [PaperId; 2],
        title: String,
    ) -> Result<ConversationId, StoreError> {
        self.create_scoped(topic, pair.to_vec(), title, true).await
    }

    async fn create_scoped(
        &self,
        topic: TopicId,
        ids: Vec<PaperId>,
        title: String,
        require_ready: bool,
    ) -> Result<ConversationId, StoreError> {
        let scope = (!ids.is_empty()).then(|| encode_scope(&ids));
        self.db
            .call(move |db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                if !transaction
                    .prepare("SELECT 1 FROM topic WHERE id = ?1")?
                    .exists([topic.get()])?
                {
                    return Err(StoreError::NotFound { entity: "topic" });
                }
                check_scope(&transaction, topic, scope.as_deref())?;
                if require_ready
                    && (!matches!(ids.as_slice(), [a, b] if a != b)
                        || crate::papers::ready_body_ids(&transaction, topic, &ids)? != ids)
                {
                    return Err(StoreError::NotFound {
                        entity: "ready topic paper in the selected pair",
                    });
                }
                let now = timestamp::encode(OffsetDateTime::now_utc())?;
                let id = transaction
                    .prepare(
                        "INSERT INTO conversation (topic_id, scope_paper_ids, title, created_at)
                         VALUES (?1, ?2, ?3, ?4)",
                    )?
                    .insert(params![topic.get(), scope, title, now])?;
                transaction.commit()?;
                Ok(ConversationId::new(id))
            })
            .await
    }

    /// Updates the source selection for future replies. An absent list uses all ready papers.
    ///
    /// # Errors
    ///
    /// Returns a not-found error if the conversation or a selected paper is outside the topic.
    pub async fn set_scope(
        &self,
        id: ConversationId,
        topic: TopicId,
        scope: Option<Vec<PaperId>>,
    ) -> Result<(), StoreError> {
        let scope = scope.as_deref().map(encode_scope);
        self.db
            .call(move |db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                check_scope(&transaction, topic, scope.as_deref())?;
                let changed = transaction.execute(
                    "UPDATE conversation SET scope_paper_ids = ?3 WHERE id = ?1 AND topic_id = ?2",
                    params![id.get(), topic.get(), scope],
                )?;
                require_conversation_change(changed)?;
                transaction.commit()?;
                Ok(())
            })
            .await
    }

    /// Lists conversations with the latest message first by message ID.
    ///
    /// Message IDs provide the activity order. Conversations with no messages
    /// follow in descending conversation ID order.
    ///
    /// # Errors
    ///
    /// Returns an error if the query fails or a stored value cannot be decoded.
    pub async fn list(&self, topic: TopicId) -> Result<Vec<ConversationSummary>, StoreError> {
        self.db
            .call(move |db| {
                let mut statement = db.prepare(
                    "SELECT c.id, c.topic_id, c.title, c.created_at
                     FROM conversation AS c WHERE c.topic_id = ?1
                     ORDER BY COALESCE((
                         SELECT MAX(m.id) FROM message AS m WHERE m.conversation_id = c.id
                     ), 0) DESC, c.id DESC",
                )?;
                statement
                    .query_and_then([topic.get()], read_summary)?
                    .collect()
            })
            .await
    }

    /// Reads a conversation with its scope, messages, and citations in order.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] if the conversation is absent, or an
    /// error if the query fails or a stored value cannot be decoded.
    pub async fn get(&self, id: ConversationId) -> Result<Conversation, StoreError> {
        self.db
            .call(move |db| {
                let transaction = db.transaction()?;
                let summary = {
                    let mut statement = transaction.prepare(
                        "SELECT id, topic_id, title, created_at FROM conversation WHERE id = ?1",
                    )?;
                    statement
                        .query_and_then([id.get()], read_summary)?
                        .next()
                        .transpose()?
                        .ok_or(CONVERSATION_NOT_FOUND)?
                };
                let scope_is_fixed = scope_is_fixed(&transaction, id)?;
                let scope_paper_ids = read_scope(&transaction, id)?;
                let messages = read_messages(&transaction, id)?;
                transaction.commit()?;
                Ok(Conversation {
                    summary,
                    scope_is_fixed,
                    scope_paper_ids,
                    messages,
                })
            })
            .await
    }

    /// Replaces the conversation's display title.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] if the conversation is absent, or
    /// a database error if the update fails.
    pub async fn rename(&self, id: ConversationId, title: String) -> Result<(), StoreError> {
        self.db
            .call(move |db| {
                let changed = db.execute(
                    "UPDATE conversation SET title = ?1 WHERE id = ?2",
                    params![title, id.get()],
                )?;
                require_conversation_change(changed)
            })
            .await
    }

    /// Deletes a conversation and cascades to its messages and their citations.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] if the conversation is absent, or
    /// a database error if the delete fails.
    pub async fn delete(&self, id: ConversationId) -> Result<(), StoreError> {
        self.db
            .call(move |db| {
                let changed = db.execute("DELETE FROM conversation WHERE id = ?1", [id.get()])?;
                require_conversation_change(changed)
            })
            .await
    }

    /// Appends a message and returns its ID.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] if the conversation is absent,
    /// [`StoreError::Corrupt`] if a user turn includes answer metadata,
    /// or a database error if the insert fails.
    pub async fn append_message(
        &self,
        conversation: ConversationId,
        role: MessageRole,
        content: String,
        outcome: Option<Outcome>,
        flags: Vec<AnswerFlag>,
    ) -> Result<MessageId, StoreError> {
        if role == MessageRole::User && (outcome.is_some() || !flags.is_empty()) {
            return Err(corrupt(
                "answer outcome and flags require an assistant message",
            ));
        }
        self.db
            .call(move |db| {
                let mut flags_json = String::from("[]");
                let mut seen = HashSet::new();
                for flag in flags.into_iter().filter(|flag| seen.insert(*flag)) {
                    flags_json = db.query_row(
                        "SELECT json_insert(?1, '$[#]', ?2)",
                        params![flags_json, flag.as_str()],
                        |row| row.get(0),
                    )?;
                }
                db.query_row(
                    "INSERT INTO message (conversation_id, ordinal, role, content, outcome, flags)
                     SELECT c.id, COALESCE((
                         SELECT MAX(m.ordinal) + 1 FROM message AS m WHERE m.conversation_id = c.id
                     ), 0), ?2, ?3, ?4, ?5
                     FROM conversation AS c WHERE c.id = ?1
                     RETURNING id",
                    params![
                        conversation.get(),
                        role.as_str(),
                        content,
                        outcome.as_ref().map(Outcome::as_str),
                        flags_json,
                    ],
                    |row| row.get(0).map(MessageId::new),
                )
                .optional()?
                .ok_or(CONVERSATION_NOT_FOUND)
            })
            .await
    }

    /// Resolve an in-progress assistant turn and its citation snapshots atomically.
    pub async fn finish_answer(
        &self,
        conversation: ConversationId,
        id: MessageId,
        content: String,
        outcome: Outcome,
        flags: Vec<AnswerFlag>,
        citations: Vec<NewCitation>,
    ) -> Result<(), StoreError> {
        self.finish(
            conversation,
            id,
            content,
            outcome,
            flags,
            (AnswerCitations::Snapshots(citations), None),
        )
        .await?;
        Ok(())
    }

    /// Capture the authorized selection before retrieval or local image reading.
    ///
    /// # Errors
    /// Returns a storage error if the topic evidence cannot be read.
    pub async fn source_snapshot(
        &self,
        topic: TopicId,
        scope: &[PaperId],
    ) -> Result<SourceSnapshot, StoreError> {
        let scope = scope.to_vec();
        self.db
            .call(move |db| {
                let identities = source_identities(db, topic, &scope)?;
                Ok(SourceSnapshot {
                    topic,
                    scope,
                    identities,
                })
            })
            .await
    }

    /// Resolve an answer if all its evidence is still current and in its active scope.
    /// Returns false without changing the turn if the evidence became unavailable.
    ///
    /// # Errors
    /// Returns a storage error if the scope or turn cannot be read or written.
    pub async fn finish_assisted_answer(
        &self,
        (conversation, id): (ConversationId, MessageId),
        content: String,
        outcome: Outcome,
        flags: Vec<AnswerFlag>,
        evidence: Option<(SourceSnapshot, Vec<CitationView>)>,
        activity: Option<AnswerActivity>,
    ) -> Result<bool, StoreError> {
        self.finish(
            conversation,
            id,
            content,
            outcome,
            flags,
            (
                match evidence {
                    Some((snapshot, citations)) => AnswerCitations::Current(snapshot, citations),
                    None if outcome != Outcome::Answered => AnswerCitations::Snapshots(Vec::new()),
                    None => return Err(corrupt("missing answer evidence")),
                },
                activity,
            ),
        )
        .await
    }

    async fn finish(
        &self,
        conversation: ConversationId,
        id: MessageId,
        content: String,
        outcome: Outcome,
        flags: Vec<AnswerFlag>,
        (citations, activity): (AnswerCitations, Option<AnswerActivity>),
    ) -> Result<bool, StoreError> {
        self.db.call(move |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let citations = match citations {
                AnswerCitations::Snapshots(citations) => citations,
                AnswerCitations::Current(snapshot, citations) => {
                    let (topic, fixed) = tx.query_row(
                        "SELECT topic_id, scope_paper_ids IS NOT NULL FROM conversation WHERE id=?1",
                        [conversation.get()],
                        |row| Ok((TopicId::new(row.get(0)?), row.get::<_, bool>(1)?)),
                    )?;
                    let scope = if fixed { read_scope(&tx, conversation)? } else { Vec::new() };
                    if fixed == snapshot.scope.is_empty()
                        || !snapshot.valid(&tx, topic, &scope, &citations)?
                    {
                        return Ok(false);
                    }
                    let mut snapshots = Vec::with_capacity(citations.len());
                    for citation in citations {
                        if (fixed && citation.paper_id.is_none_or(|paper| !scope.contains(&paper)))
                            || !current_citation(&tx, topic, &citation)? {
                            return Ok(false);
                        }
                        snapshots.push(NewCitation {
                            marker: citation.marker,
                            passage_id: citation.passage_id,
                            snapshot_paper_title: citation.paper_title,
                            snapshot_page: citation.page,
                            snapshot_quote: citation.quote,
                        });
                    }
                    snapshots
                }
            };
            let flags = serde_json::to_string(&flags).map_err(|_| corrupt("invalid answer flags"))?;
            let model = activity.as_ref().map(|a| a.model.as_str());
            let metadata = activity.as_ref().map(serde_json::to_string).transpose()
                .map_err(|_| corrupt("invalid answer activity"))?;
            if tx.execute(
                "UPDATE message SET content=?1,outcome=?2,flags=?3,model=?6,activity=?7
                 WHERE conversation_id=?4 AND id=?5 AND role='assistant' AND outcome IS NULL",
                params![content, outcome.as_str(), flags, conversation.get(), id.get(), model, metadata],
            )? != 1 {
                return Err(CONVERSATION_NOT_FOUND);
            }
            let mut insert = tx.prepare(
                "INSERT INTO citation(message_id,marker,passage_id,snapshot_paper_title,snapshot_page,snapshot_quote)
                 VALUES (?1,?2,?3,?4,?5,?6)",
            )?;
            for citation in citations {
                insert.execute(params![
                    id.get(),
                    citation.marker,
                    citation.passage_id.map(PassageId::get),
                    citation.snapshot_paper_title,
                    citation.snapshot_page,
                    citation.snapshot_quote.chars().take(MAX_QUOTE_CHARS).collect::<String>(),
                ])?;
            }
            drop(insert);
            tx.commit()?;
            Ok(true)
        }).await
    }

    /// A scope whose papers were all removed must never expand to the entire topic.
    pub async fn was_scoped(&self, id: ConversationId) -> Result<bool, StoreError> {
        self.db.call(move |db| scope_is_fixed(db, id)).await
    }

    /// Inserts a batch of citations for one parent and returns their IDs in input order.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] if the parent is absent, or a database
    /// error if an insert fails. A failed insert rolls back the whole batch.
    pub async fn add_citations(
        &self,
        parent: CitationParent,
        citations: Vec<NewCitation>,
    ) -> Result<Vec<CitationId>, StoreError> {
        self.db
            .call(move |db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let (message, note) = match parent {
                    CitationParent::Message(id) => {
                        if !transaction
                            .prepare("SELECT 1 FROM message WHERE id = ?1")?
                            .exists([id.get()])?
                        {
                            return Err(StoreError::NotFound { entity: "message" });
                        }
                        (Some(id.get()), None)
                    }
                    CitationParent::Note(id) => {
                        if !transaction
                            .prepare("SELECT 1 FROM note WHERE id = ?1")?
                            .exists([id.get()])?
                        {
                            return Err(StoreError::NotFound { entity: "note" });
                        }
                        (None, Some(id.get()))
                    }
                };
                let mut ids = Vec::with_capacity(citations.len());
                {
                    let mut statement = transaction.prepare(
                        "INSERT INTO citation
                             (message_id, note_id, marker, passage_id, snapshot_paper_title,
                              snapshot_page, snapshot_quote)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    )?;
                    for mut citation in citations {
                        if let Some((end, _)) =
                            citation.snapshot_quote.char_indices().nth(MAX_QUOTE_CHARS)
                        {
                            citation.snapshot_quote.truncate(end);
                        }
                        let id = statement.insert(params![
                            message,
                            note,
                            citation.marker,
                            citation.passage_id.map(PassageId::get),
                            citation.snapshot_paper_title,
                            citation.snapshot_page,
                            citation.snapshot_quote,
                        ])?;
                        ids.push(CitationId::new(id));
                    }
                }
                transaction.commit()?;
                Ok(ids)
            })
            .await
    }
}

fn require_conversation_change(changed: usize) -> Result<(), StoreError> {
    if changed == 0 {
        return Err(CONVERSATION_NOT_FOUND);
    }
    Ok(())
}

fn encode_scope(scope: &[PaperId]) -> String {
    let ids: Vec<_> = scope.iter().map(ToString::to_string).collect();
    format!("[{}]", ids.join(","))
}

fn check_scope(db: &Connection, topic: TopicId, scope: Option<&str>) -> Result<(), StoreError> {
    // Paper IDs render as JSON integers. SQLite validates the entire list in one query.
    let missing = db
        .prepare(
            "SELECT 1 FROM json_each(?1) AS scoped
         WHERE NOT EXISTS (
             SELECT 1 FROM topic_paper WHERE topic_id = ?2 AND paper_id = scoped.value
         )",
        )?
        .exists(params![scope, topic.get()])?;
    if missing {
        return Err(StoreError::NotFound {
            entity: "paper in topic",
        });
    }
    Ok(())
}

fn read_summary(row: &Row<'_>) -> Result<ConversationSummary, StoreError> {
    Ok(ConversationSummary {
        id: ConversationId::new(column(row, "id")?),
        topic_id: TopicId::new(column(row, "topic_id")?),
        title: column(row, "title")?,
        created_at: timestamp::decode(&column::<String>(row, "created_at")?)?,
    })
}

fn scope_is_fixed(db: &Connection, id: ConversationId) -> Result<bool, StoreError> {
    Ok(db.query_row(
        "SELECT scope_paper_ids IS NOT NULL FROM conversation WHERE id = ?1",
        [id.get()],
        |row| row.get(0),
    )?)
}

fn read_scope(db: &Connection, id: ConversationId) -> Result<Vec<PaperId>, StoreError> {
    let mut statement = db.prepare(
        "SELECT scoped.type, scoped.value, membership.paper_id IS NOT NULL AS in_topic
         FROM conversation AS c JOIN json_each(c.scope_paper_ids) AS scoped
         LEFT JOIN topic_paper AS membership
             ON membership.topic_id = c.topic_id AND membership.paper_id = scoped.value
         WHERE c.id = ?1 ORDER BY scoped.key",
    )?;
    statement
        .query_and_then([id.get()], |row| {
            if column::<String>(row, "type")? != "integer" {
                return Err(corrupt("conversation scope must contain integer paper IDs"));
            }
            let paper = PaperId::new(column(row, "value")?);
            let in_topic: bool = column(row, "in_topic")?;
            Ok(in_topic.then_some(paper))
        })?
        .filter_map(Result::transpose)
        .collect()
}

fn read_messages(db: &Connection, id: ConversationId) -> Result<Vec<Message>, StoreError> {
    let mut statement = db.prepare(
        "SELECT id, ordinal, role, content, outcome, model, usage_record_id, activity
         FROM message WHERE conversation_id = ?1 ORDER BY ordinal",
    )?;
    statement
        .query_and_then([id.get()], |row| {
            let message = MessageId::new(column(row, "id")?);
            let role = parse_enum(&column::<String>(row, "role")?)?;
            let outcome = column::<Option<String>>(row, "outcome")?
                .as_deref()
                .map(parse_enum)
                .transpose()?;
            Ok(Message {
                id: message,
                conversation_id: id,
                ordinal: column(row, "ordinal")?,
                role,
                content: column(row, "content")?,
                outcome,
                flags: read_flags(db, message)?,
                model: column(row, "model")?,
                activity: column::<Option<String>>(row, "activity")?
                    .map(|raw| {
                        serde_json::from_str(&raw).map_err(|_| corrupt("invalid answer activity"))
                    })
                    .transpose()?,
                usage_record_id: column(row, "usage_record_id")?,
                citations: read_message_citations(db, message)?,
            })
        })?
        .collect()
}

fn read_flags(db: &Connection, message: MessageId) -> Result<Vec<AnswerFlag>, StoreError> {
    let mut statement = db.prepare(
        "SELECT flag.type, flag.value
         FROM message AS m JOIN json_each(m.flags) AS flag
         WHERE m.id = ?1 ORDER BY flag.key",
    )?;
    statement
        .query_and_then([message.get()], |row| {
            if column::<String>(row, "type")? != "text" {
                return Err(corrupt("message flags must contain flag names"));
            }
            parse_enum(&column::<String>(row, "value")?)
        })?
        .collect()
}

fn read_message_citations(
    db: &Connection,
    message: MessageId,
) -> Result<Vec<Citation>, StoreError> {
    let mut statement = db.prepare(
        "SELECT id, marker, passage_id, snapshot_paper_title, snapshot_page, snapshot_quote
         FROM citation WHERE message_id = ?1 ORDER BY id",
    )?;
    statement
        .query_and_then([message.get()], |row| {
            Ok(Citation {
                id: CitationId::new(column(row, "id")?),
                parent: CitationParent::Message(message),
                source: NewCitation {
                    marker: column(row, "marker")?,
                    passage_id: column::<Option<i64>>(row, "passage_id")?.map(PassageId::new),
                    snapshot_paper_title: column(row, "snapshot_paper_title")?,
                    snapshot_page: column(row, "snapshot_page")?,
                    snapshot_quote: column(row, "snapshot_quote")?,
                },
            })
        })?
        .collect()
}

fn column<T: FromSql>(row: &Row<'_>, name: &str) -> Result<T, StoreError> {
    row.get(name)
        .map_err(|error| corrupt(format!("conversation query column {name} ({error})")))
}

fn parse_enum<T: FromStr>(value: &str) -> Result<T, StoreError>
where
    T::Err: fmt::Display,
{
    value
        .parse::<T>()
        .map_err(|error| corrupt(error.to_string()))
}

fn corrupt(what: impl Into<String>) -> StoreError {
    StoreError::Corrupt { what: what.into() }
}

#[cfg(test)]
mod tests {
    use rusqlite::ffi::SQLITE_CONSTRAINT_CHECK;

    use super::*;
    use crate::{papers::PaperRepo, topics::TopicRepo};

    async fn topic(db: &Db, name: &str) -> Result<TopicId, StoreError> {
        let name = name.to_owned();
        db.call(move |db| {
            let at = timestamp::encode(OffsetDateTime::now_utc())?;
            let id = db
                .prepare(
                    "INSERT INTO topic (name, name_key, created_at, updated_at)
                     VALUES (?1, lower(?1), ?2, ?2)",
                )?
                .insert(params![name, at])?;
            Ok(TopicId::new(id))
        })
        .await
    }

    async fn paper(db: &Db, topic: TopicId, title: &str) -> Result<PaperId, StoreError> {
        let title = title.to_owned();
        db.call(move |db| {
            let at = timestamp::encode(OffsetDateTime::now_utc())?;
            let transaction = db.transaction()?;
            let id = transaction
                .prepare(
                    "INSERT INTO paper (title, status, metadata_source, created_at, updated_at)
                     VALUES (?1, 'metadata_only', 'user', ?2, ?2)",
                )?
                .insert(params![title, at])?;
            transaction.execute(
                "INSERT INTO topic_paper (topic_id, paper_id, added_at) VALUES (?1, ?2, ?3)",
                params![topic.get(), id, at],
            )?;
            transaction.commit()?;
            Ok(PaperId::new(id))
        })
        .await
    }

    async fn note(db: &Db, topic: TopicId) -> Result<NoteId, StoreError> {
        db.call(move |db| {
            let at = timestamp::encode(OffsetDateTime::now_utc())?;
            let id = db
                .prepare(
                    "INSERT INTO note (topic_id, kind, title, created_at, updated_at)
                     VALUES (?1, 'answer', 'Saved answer', ?2, ?2)",
                )?
                .insert(params![topic.get(), at])?;
            Ok(NoteId::new(id))
        })
        .await
    }

    async fn append_user(
        repo: &ConversationRepo,
        conversation: ConversationId,
    ) -> Result<MessageId, StoreError> {
        repo.append_message(
            conversation,
            MessageRole::User,
            "Question?".into(),
            None,
            vec![],
        )
        .await
    }

    async fn append_answer(
        repo: &ConversationRepo,
        conversation: ConversationId,
    ) -> Result<MessageId, StoreError> {
        repo.append_message(
            conversation,
            MessageRole::Assistant,
            "Answer [S1].".into(),
            Some(Outcome::Answered),
            vec![],
        )
        .await
    }

    fn citation(marker: &str) -> NewCitation {
        NewCitation {
            marker: marker.into(),
            passage_id: None,
            snapshot_paper_title: "Original title".into(),
            snapshot_page: "2–3".into(),
            snapshot_quote: "Saved excerpt.".into(),
        }
    }

    #[tokio::test]
    async fn conversation_lifecycle_orders_by_latest_message_and_cascades_on_delete()
    -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let repo = ConversationRepo::new(db.clone());
        let first_topic = topic(&db, "First topic").await?;
        let second_topic = topic(&db, "Second topic").await?;
        let first = repo.create(first_topic, vec![], "First".into()).await?;
        let second = repo.create(first_topic, vec![], "Second".into()).await?;
        let third = repo.create(first_topic, vec![], "Third".into()).await?;
        repo.create(second_topic, vec![], "Other topic".into())
            .await?;

        let listed_ids =
            |rows: Vec<ConversationSummary>| rows.into_iter().map(|row| row.id).collect::<Vec<_>>();
        assert_eq!(
            listed_ids(repo.list(first_topic).await?),
            [third, second, first]
        );
        append_user(&repo, first).await?;
        append_user(&repo, second).await?;
        assert_eq!(
            listed_ids(repo.list(first_topic).await?),
            [second, first, third]
        );
        let answer = append_answer(&repo, first).await?;
        assert_eq!(
            listed_ids(repo.list(first_topic).await?),
            [first, second, third]
        );

        repo.add_citations(CitationParent::Message(answer), vec![citation("S1")])
            .await?;
        let before = repo.get(first).await?.summary;
        repo.rename(first, "Renamed".into()).await?;
        let renamed = repo.get(first).await?;
        assert_eq!(
            renamed.summary,
            ConversationSummary {
                id: first,
                topic_id: first_topic,
                title: "Renamed".into(),
                created_at: before.created_at,
            }
        );
        assert!(renamed.scope_paper_ids.is_empty());
        assert!(!renamed.scope_is_fixed);

        repo.delete(first).await?;
        assert!(matches!(
            repo.get(first).await,
            Err(StoreError::NotFound {
                entity: "conversation"
            })
        ));
        assert!(matches!(
            repo.rename(first, "Gone".into()).await,
            Err(StoreError::NotFound {
                entity: "conversation"
            })
        ));
        assert!(matches!(
            repo.delete(first).await,
            Err(StoreError::NotFound {
                entity: "conversation"
            })
        ));
        assert_eq!(listed_ids(repo.list(first_topic).await?), [second, third]);
        let children: (i64, i64) = db
            .call(move |db| {
                Ok(db.query_row(
                    "SELECT (SELECT COUNT(*) FROM message WHERE conversation_id = ?1),
                            (SELECT COUNT(*) FROM citation WHERE message_id = ?2)",
                    params![first.get(), answer.get()],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )?)
            })
            .await?;
        assert_eq!(children, (0, 0));
        Ok(())
    }

    #[tokio::test]
    async fn scope_requires_topic_membership_and_filters_removed_members() -> Result<(), StoreError>
    {
        let db = Db::open_in_memory()?;
        let repo = ConversationRepo::new(db.clone());
        let selected_topic = topic(&db, "Selected topic").await?;
        let other_topic = topic(&db, "Other topic").await?;
        let first = paper(&db, selected_topic, "First paper").await?;
        let second = paper(&db, selected_topic, "Second paper").await?;
        let outside = paper(&db, other_topic, "Outside scope").await?;

        assert!(matches!(
            repo.create(TopicId::new(-1), vec![], "Missing topic".into())
                .await,
            Err(StoreError::NotFound { entity: "topic" })
        ));
        for invalid in [outside, PaperId::new(-1)] {
            assert!(matches!(
                repo.create(selected_topic, vec![first, invalid], "Invalid scope".into())
                    .await,
                Err(StoreError::NotFound {
                    entity: "paper in topic"
                })
            ));
        }
        assert!(repo.list(selected_topic).await?.is_empty());

        let id = repo
            .create(selected_topic, vec![second, first], "Scoped".into())
            .await?;
        assert_eq!(repo.get(id).await?.scope_paper_ids, [second, first]);
        assert!(repo.get(id).await?.scope_is_fixed);
        TopicRepo::new(db)
            .remove_paper(selected_topic, second)
            .await?;
        assert_eq!(repo.get(id).await?.scope_paper_ids, [first]);
        Ok(())
    }

    #[tokio::test]
    async fn messages_keep_ordinals_and_round_trip_outcomes_and_flags() -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let selected_topic = topic(&db, "Topic").await?;
        let repo = ConversationRepo::new(db);
        let id = repo
            .create(selected_topic, vec![], "History".into())
            .await?;
        let user = append_user(&repo, id).await?;
        let flags = [
            AnswerFlag::HasUncitedParagraphs,
            AnswerFlag::InvalidCitationsRemoved,
        ];
        let mut expected = vec![(user, MessageRole::User, "Question?", None, vec![])];
        for outcome in [
            Outcome::Answered,
            Outcome::NotFound,
            Outcome::Error,
            Outcome::RefusedBudget,
        ] {
            let message = repo
                .append_message(
                    id,
                    MessageRole::Assistant,
                    "Answer".into(),
                    Some(outcome),
                    vec![flags[0], flags[1], flags[0]],
                )
                .await?;
            expected.push((
                message,
                MessageRole::Assistant,
                "Answer",
                Some(outcome),
                flags.to_vec(),
            ));
        }
        for (outcome, flags) in [(Some(Outcome::Error), vec![]), (None, flags.to_vec())] {
            assert!(matches!(
                repo.append_message(id, MessageRole::User, "Invalid".into(), outcome, flags)
                    .await,
                Err(StoreError::Corrupt { .. })
            ));
        }
        assert!(matches!(
            append_user(&repo, ConversationId::new(-1)).await,
            Err(StoreError::NotFound {
                entity: "conversation"
            })
        ));

        let history = repo.get(id).await?;
        let actual: Vec<_> = history
            .messages
            .iter()
            .map(|message| {
                (
                    message.id,
                    message.role,
                    message.content.as_str(),
                    message.outcome,
                    message.flags.clone(),
                )
            })
            .collect();
        assert_eq!(actual, expected);
        let positions: Vec<_> = history
            .messages
            .iter()
            .map(|message| (message.conversation_id, message.ordinal))
            .collect();
        assert_eq!(positions, [(id, 0), (id, 1), (id, 2), (id, 3), (id, 4)]);
        Ok(())
    }

    #[tokio::test]
    async fn invalid_stored_flags_return_corrupt() -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let selected_topic = topic(&db, "Topic").await?;
        let repo = ConversationRepo::new(db.clone());
        let id = repo
            .create(selected_topic, vec![], "History".into())
            .await?;
        let message = append_answer(&repo, id).await?;

        for json in [r#"["unknown_flag"]"#, "[1]"] {
            db.call(move |db| {
                db.execute(
                    "UPDATE message SET flags = ?1 WHERE id = ?2",
                    params![json, message.get()],
                )?;
                Ok(())
            })
            .await?;
            assert!(matches!(
                repo.get(id).await,
                Err(StoreError::Corrupt { .. })
            ));
        }
        Ok(())
    }

    #[tokio::test]
    async fn citations_keep_insertion_order_cap_unicode_quotes_and_roll_back_failed_batches()
    -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let selected_topic = topic(&db, "Topic").await?;
        let repo = ConversationRepo::new(db);
        let id = repo
            .create(selected_topic, vec![], "History".into())
            .await?;
        let answer = append_answer(&repo, id).await?;
        let parent = CitationParent::Message(answer);
        let capped = "🦀".repeat(300);
        let mut long = citation("S2");
        long.snapshot_quote = format!("{capped}界");
        let short = citation("S1");

        let ids = repo
            .add_citations(parent, vec![long.clone(), short.clone()])
            .await?;
        assert!(matches!(
            repo.add_citations(parent, vec![citation("S3"), citation("S99")])
                .await,
            Err(StoreError::Sqlite(_))
        ));

        long.snapshot_quote = capped;
        let history = repo.get(id).await?;
        let [message] = history.messages.as_slice() else {
            panic!("expected one message");
        };
        let [first, second] = ids.as_slice() else {
            panic!("expected two inserted citations");
        };
        assert_eq!(
            message.citations,
            [
                Citation {
                    id: *first,
                    parent,
                    source: long
                },
                Citation {
                    id: *second,
                    parent,
                    source: short
                },
            ]
        );
        Ok(())
    }

    #[tokio::test]
    async fn notes_accept_citations_and_sqlite_requires_exactly_one_parent()
    -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let selected_topic = topic(&db, "Topic").await?;
        let repo = ConversationRepo::new(db.clone());
        let id = repo
            .create(selected_topic, vec![], "History".into())
            .await?;
        let message = append_answer(&repo, id).await?;
        let note = note(&db, selected_topic).await?;

        assert!(matches!(
            repo.add_citations(CitationParent::Note(NoteId::new(-1)), vec![citation("S1")])
                .await,
            Err(StoreError::NotFound { entity: "note" })
        ));
        assert!(matches!(
            repo.add_citations(
                CitationParent::Message(MessageId::new(-1)),
                vec![citation("S1")]
            )
            .await,
            Err(StoreError::NotFound { entity: "message" })
        ));
        let ids = repo
            .add_citations(CitationParent::Note(note), vec![citation("S1")])
            .await?;
        let [inserted] = ids.as_slice() else {
            panic!("expected one inserted citation");
        };
        let inserted = *inserted;
        db.call(move |db| {
            let parents: (Option<i64>, Option<i64>) = db.query_row(
                "SELECT message_id, note_id FROM citation WHERE id = ?1",
                [inserted.get()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            assert_eq!(parents, (None, Some(note.get())));
            for (message, note) in [(None, None), (Some(message.get()), Some(note.get()))] {
                let result = db.execute(
                    "INSERT INTO citation
                         (message_id, note_id, marker, snapshot_paper_title, snapshot_page, snapshot_quote)
                     VALUES (?1, ?2, 'S1', 'Title', '1', 'Quote')",
                    params![message, note],
                );
                assert_eq!(
                    result.expect_err("invalid citation parent").sqlite_error().map(|error| error.extended_code.get()),
                    Some(SQLITE_CONSTRAINT_CHECK)
                );
            }
            Ok(())
        })
        .await?;
        Ok(())
    }

    #[tokio::test]
    async fn paper_deletion_keeps_snapshots_and_prunes_scopes_before_id_reuse()
    -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let selected_topic = topic(&db, "Topic").await?;
        let repo = ConversationRepo::new(db.clone());
        let first = paper(&db, selected_topic, "First paper").await?;
        let second = paper(&db, selected_topic, "Second paper").await?;
        let deleted = paper(&db, selected_topic, "Original title").await?;
        let passage = db
            .call(move |db| {
                let id = db
                    .prepare(
                        "INSERT INTO passage
                             (paper_id, ordinal, page_start, page_end, char_start, char_end, text)
                         VALUES (?1, 0, 2, 3, 0, 14, 'Saved excerpt.')",
                    )?
                    .insert([deleted.get()])?;
                Ok(PassageId::new(id))
            })
            .await?;
        let id = repo
            .create(
                selected_topic,
                vec![second, deleted, first],
                "Scoped".into(),
            )
            .await?;
        let single = repo
            .create(selected_topic, vec![deleted], "Single paper".into())
            .await?;
        let answer = append_answer(&repo, id).await?;
        let parent = CitationParent::Message(answer);
        let mut snapshot = citation("S1");
        snapshot.passage_id = Some(passage);
        let ids = repo.add_citations(parent, vec![snapshot.clone()]).await?;
        let [inserted] = ids.as_slice() else {
            panic!("expected one inserted citation");
        };
        let inserted = *inserted;
        let before = repo.get(id).await?;
        assert_eq!(before.scope_paper_ids, [second, deleted, first]);
        assert_eq!(
            before.messages[0].citations[0].source.passage_id,
            Some(passage)
        );

        PaperRepo::new(db.clone()).delete(deleted).await?;
        let after = repo.get(id).await?;
        assert_eq!(after.scope_paper_ids, [second, first]);
        snapshot.passage_id = None;
        assert_eq!(
            after.messages[0].citations,
            [Citation {
                id: inserted,
                parent,
                source: snapshot
            }]
        );
        assert!(repo.get(single).await?.scope_paper_ids.is_empty());
        assert!(repo.get(single).await?.scope_is_fixed);
        let stored_single_scope: Option<String> = db
            .call(move |db| {
                Ok(db.query_row(
                    "SELECT scope_paper_ids FROM conversation WHERE id = ?1",
                    [single.get()],
                    |row| row.get(0),
                )?)
            })
            .await?;
        assert_eq!(stored_single_scope.as_deref(), Some("[]"));
        assert!(repo.was_scoped(single).await?);

        let replacement = paper(&db, selected_topic, "Replacement paper").await?;
        assert_eq!(replacement, deleted);
        assert_eq!(repo.get(id).await?, after);
        Ok(())
    }
}
