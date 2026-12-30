//! Data transferred between server functions and the browser client.
//!
//! DTO enums use Serde's external tagging. In JSON, a variant with fields is keyed by its
//! Rust variant name (for example, `{"Delta":{"text":"..."}}`). Unit variants use a string.
//! Producers validate domain constraints before creating these views.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::{
    enums::{
        AnswerFlag, ConnectionKind, ConnectionOrigin, JobStage, Outcome, PaperStatus,
        ReferenceSource, UsageOperation,
    },
    error::AppError,
    ids::{ConnectionId, ConversationId, MessageId, PaperId, PassageId, ReferenceId, TopicId},
    settings::{BudgetSettings, GraphSettings, IngestSettings, ModelSettings},
    values::{ConnectionLabel, TopicName},
};

/// An entry in the workspace's topic list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TopicSummary {
    /// Topic identifier.
    pub id: TopicId,
    /// Display name of the topic.
    pub name: TopicName,
    /// Number of papers currently in the topic.
    pub paper_count: u64,
    /// When the topic was last updated, encoded as RFC 3339.
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    /// The optional description entered by the user.
    #[serde(default)]
    pub description: Option<String>,
}

/// Bibliographic metadata and ingestion state for a library entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaperSummary {
    /// Paper identifier.
    pub id: PaperId,
    /// Display title of the paper.
    pub title: String,
    /// Author names in publication order.
    pub authors: Vec<String>,
    /// Publication year, when known.
    pub year: Option<i32>,
    /// Abstract, when known.
    #[serde(rename = "abstract")]
    pub abstract_text: Option<String>,
    /// Current ingestion status.
    pub status: PaperStatus,
    /// Current or failed ingestion stage, when available.
    pub stage: Option<JobStage>,
    /// User-facing explanation for a failed paper.
    pub failure_reason: Option<String>,
}

/// A topic membership displayed on a paper detail page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TopicRef {
    /// Topic identifier.
    pub id: TopicId,
    /// Display name of the topic.
    pub name: TopicName,
}

/// A bibliographic reference displayed on a paper detail page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReferenceSummary {
    /// Reference identifier.
    pub id: ReferenceId,
    /// Entry as written in the paper's bibliography.
    pub raw_text: String,
    /// Paper to link to when the reference matches a paper in the workspace.
    pub matched_paper_id: Option<PaperId>,
}

/// Metadata, topic memberships, and references for the paper detail page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaperDetail {
    /// The library fields, serialized at the top level of the detail object.
    #[serde(flatten)]
    pub summary: PaperSummary,
    /// Normalized lowercase DOI, when known.
    pub doi: Option<String>,
    /// Normalized arXiv identifier without a version suffix, when known.
    pub arxiv_id: Option<String>,
    /// OpenAlex work identifier, when known.
    pub openalex_id: Option<String>,
    /// Whether the original PDF is available to open.
    pub has_pdf: bool,
    /// Number of PDF pages, when known.
    pub page_count: Option<u32>,
    /// Topics that contain this paper.
    pub topics: Vec<TopicRef>,
    /// References in bibliography order, including entries with no workspace match.
    pub references: Vec<ReferenceSummary>,
}

/// The result for one uploaded file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UploadResult {
    /// The file was accepted for ingestion.
    Accepted {
        /// Paper associated with the file.
        paper_id: PaperId,
    },
    /// The same paper is already in the workspace.
    Duplicate {
        /// Existing paper the user may reuse.
        existing: PaperId,
    },
    /// The file was rejected.
    Rejected {
        /// Plain-language explanation of the rejection.
        reason: String,
    },
}

/// The result of importing a paper by identifier.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ImportResult {
    /// A new paper was added to the workspace.
    Accepted {
        /// Identifier of the new paper.
        paper_id: PaperId,
        /// Initial status, either [`PaperStatus::Processing`] or [`PaperStatus::MetadataOnly`].
        status: PaperStatus,
    },
    /// The identified paper is already in the workspace.
    Duplicate {
        /// Existing paper the user may reuse.
        existing: PaperId,
    },
}

/// An ingestion status update for the live library view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaperStatusEvent {
    /// Paper whose status changed.
    pub paper_id: PaperId,
    /// Current status of the paper.
    pub status: PaperStatus,
    /// Ingestion stage that this update describes.
    pub stage: JobStage,
    /// Plain-language explanation when the status is failed.
    pub failure_reason: Option<String>,
}

/// An exclusive-ended range in the paper's extracted text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharRange {
    /// Inclusive start, counted in Unicode scalar values.
    pub start: usize,
    /// Exclusive end, counted in Unicode scalar values.
    pub end: usize,
}

/// One page of extracted text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageText {
    /// One-based PDF page number.
    pub page: u32,
    /// The page's blocks in reading order, separated by two newlines.
    pub text: String,
    /// The page's start in the full paper text, counted in Unicode scalar values.
    /// Intersect a highlight with this page's text range, then subtract this start
    /// to obtain page-local offsets. The full text includes two separating
    /// newlines between the blocks of successive nonempty pages.
    pub char_start: usize,
}

/// The extracted pages and optional citation highlight for the paper viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaperText {
    /// PDF pages in order, including pages without text.
    pub pages: Vec<PageText>,
    /// Passage range in the same coordinate space as each page's start.
    pub highlight: Option<CharRange>,
}

/// A retrieved source preview sent before streaming answer text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceRef {
    /// Answer-local source marker such as `S1`.
    pub marker: String,
    /// Paper from which the source was retrieved.
    pub paper_id: PaperId,
    /// Display title of the paper.
    pub paper_title: String,
    /// Displayed page or page range.
    pub page: String,
    /// Short excerpt from the source.
    pub quote: String,
}

/// A validated citation with its display snapshot and optional live link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CitationView {
    /// Source marker as it appears in the cited text.
    pub marker: String,
    /// Paper to open if the cited passage is still available.
    pub paper_id: Option<PaperId>,
    /// Passage to highlight if it is still available.
    pub passage_id: Option<PassageId>,
    /// Title saved when the citation was created.
    pub paper_title: String,
    /// Page or page range saved when the citation was created.
    pub page: String,
    /// Excerpt of at most 300 characters saved when the citation was created.
    pub quote: String,
}

/// Reserved section for generated image provenance instead of searchable prose.
pub const IMAGE_REGION_SECTION: &str = "[paper-graph original image]";

/// Reserved section for URL evidence verified against PDF page geometry.
pub const BOXED_URL_SECTION: &str = "[paper-graph boxed URL]";

/// Reserved for values derived from native chart geometry by the PDF worker.
pub const VECTOR_SERIES_SECTION: &str = "[paper-graph vector series]";
/// Isolated, numbered PDF expression, kept verbatim.
pub const EQUATION_SECTION: &str = "[paper-graph equation]";
/// A single complete row recovered from PDF layout.
pub const TABLE_ROW_SECTION: &str = "[paper-graph table row]";

/// Read an HTTP(S) label that can be displayed verbatim as Markdown code.
pub fn pdf_url_label(text: &str) -> Option<&str> {
    let tail = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"))?;
    let host = tail.split(['/', '?', '#']).next()?;
    (text.len() <= 200
        && host.contains('.')
        && host.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b":/?#%+&=._~-".contains(&byte)))
    .then_some(text)
}

/// Marker stored with a visual passage to identify the exact original region.
pub const IMAGE_REGION_PREFIX: &str = "Original PDF image region ";

/// The first line of a generated passage that refers to a full original PDF page.
pub const PAGE_SNAPSHOT_LABEL: &str = "Original PDF page image.";

/// The original visual asset to inspect or show with a citation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfVisual {
    /// One embedded image identified by zero-based paint order.
    Embedded(usize),
    /// A render of the whole original page.
    Page,
}

impl PdfVisual {
    /// Decode a generated visual passage. The snapshot can include caption keys on later lines.
    pub fn from_quote(quote: &str) -> Option<Self> {
        if quote.lines().next() == Some(PAGE_SNAPSHOT_LABEL) {
            return Some(Self::Page);
        }
        image_region_order(quote).map(Self::Embedded)
    }
}

/// Normalize the label of a printed figure, chart, or table reference.
pub fn visual_caption_key(kind: &str, label: &str) -> Option<String> {
    let kind = match kind.to_ascii_lowercase().as_str() {
        "figure" | "fig." => "figure",
        "chart" => "chart",
        "table" => "table",
        _ => return None,
    };
    let label = label.trim_end_matches(['.', ',', ':', ')', ']']);
    let numbered = label.bytes().any(|b| b.is_ascii_digit())
        && label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'));
    let roman_table = kind == "table" && label.bytes().all(|b| b"ivxlcdmIVXLCDM".contains(&b));
    (!label.is_empty() && label.len() <= 12 && (numbered || roman_table))
        .then(|| format!("{kind} {}", label.to_ascii_lowercase()))
}

/// Read the zero-based paint order from a generated visual quote.
pub fn image_region_order(quote: &str) -> Option<usize> {
    let order = quote.strip_prefix(IMAGE_REGION_PREFIX)?.strip_suffix('.')?;
    let value: usize = order.parse().ok()?;
    (order == value.to_string()).then_some(value)
}

/// Current work on an answer, without any unverified content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnswerStage {
    /// Resolve automatic model choices only after local evidence checks.
    CheckingModels,
    /// Auto found no complete responsive embedding index in this scope.
    KeywordFallback,
    SparseFallback,
    /// Looking for relevant passages in the authorized scope.
    Searching,
    /// Number of passages returned by the initial search.
    Matched(usize),
    /// Looking for additional matching excerpts.
    SearchingMore,
    /// Opening adjacent evidence.
    Opening,
    /// Evaluating supported arithmetic.
    Calculating,
    /// Confirming labelled values on a specific original PDF page.
    InspectingPage(u32),
    /// Revising a candidate after a check.
    Revising,
    /// Retrieval continued with fewer ranking signals.
    Degraded,
    /// Reading the retrieved evidence.
    Reading,
    /// A stalled reader requested synthesis from the available evidence.
    Synthesizing,
    /// Checking a candidate against the evidence.
    Reviewing,
}

/// An observed operation and its offset from the beginning of the turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnswerStep {
    pub stage: AnswerStage,
    pub elapsed_ms: u64,
}

/// Presentation metadata kept separate from the answer and future prompts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnswerActivity {
    #[serde(default)]
    pub retrieval: Option<crate::settings::ChatRetrieval>,
    pub model: String,
    pub steps: Vec<AnswerStep>,
    pub elapsed_ms: u64,
}

/// An event in a streamed answer or analysis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AnswerEvent {
    /// The conversation and answer message are ready for the stream.
    Started {
        /// Conversation receiving the answer.
        conversation_id: ConversationId,
        /// Message receiving the answer.
        message_id: MessageId,
    },
    /// A stage change during reviewed chat.
    Progress {
        /// Work in progress.
        #[serde(flatten)]
        step: AnswerStep,
    },
    /// Retrieved source previews are available before text deltas.
    Sources {
        /// Sources and their assigned markers.
        sources: Vec<SourceRef>,
    },
    /// A fragment of the answer text, which may include unvalidated markers.
    Delta {
        /// Raw text fragment.
        text: String,
    },
    /// Streaming finished and citation validation is complete.
    Completed {
        /// Whether an answer was found in the sources.
        outcome: Outcome,
        /// Citations for validated markers.
        citations: Vec<CitationView>,
        /// Findings from citation validation.
        flags: Vec<AnswerFlag>,
    },
    /// An application failure ended the stream.
    Failed {
        /// User-facing application error.
        error: AppError,
    },
}

/// A ranked passage in search results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    /// Passage to highlight in the paper viewer.
    pub passage_id: PassageId,
    /// Paper containing the passage.
    pub paper_id: PaperId,
    /// Display title of the paper.
    pub paper_title: String,
    /// One-based first page of the passage.
    pub page_start: u32,
    /// Section heading, when known.
    pub section: Option<String>,
    /// Excerpt to show in the result list.
    pub snippet: String,
    /// Matching words, as ordered ranges of Unicode scalar values in the snippet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub highlights: Vec<CharRange>,
    /// Ranking score for this passage.
    pub score: f64,
}

/// A positioned paper in a topic's connection graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphNode {
    /// Paper represented by the node.
    pub paper_id: PaperId,
    /// Display title of the paper.
    pub title: String,
    /// Publication year, when known.
    pub year: Option<i32>,
    /// Number of connections incident to the node.
    pub degree: u32,
    /// Horizontal layout coordinate.
    pub x: f64,
    /// Vertical layout coordinate.
    pub y: f64,
    /// Whether the user fixed the node at this position.
    pub pinned: bool,
    /// Current ingestion status of the paper.
    pub status: PaperStatus,
}

/// A connection between two papers in a topic's graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphEdge {
    /// Connection identifier.
    pub id: ConnectionId,
    /// Kind of relationship.
    pub kind: ConnectionKind,
    /// First endpoint, the source when directed.
    pub from: PaperId,
    /// Second endpoint, the target when directed.
    pub to: PaperId,
    /// Whether the connection points from `from` to `to`.
    pub directed: bool,
    /// Label displayed for the connection.
    pub label: ConnectionLabel,
    /// Whether the connection is automatic or manual.
    pub origin: ConnectionOrigin,
    /// Distinct works cited by both papers, for a shared-reference connection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_work_count: Option<u32>,
}

impl GraphEdge {
    /// Scope an edge selection to its topic, kind, and endpoint order.
    #[must_use]
    pub const fn identity(&self, topic_id: TopicId) -> GraphEdgeIdentity {
        GraphEdgeIdentity {
            topic_id,
            connection_id: self.id,
            kind: self.kind,
            from: self.from,
            to: self.to,
        }
    }
}

/// The stored identity to verify before inspecting a graph connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GraphEdgeIdentity {
    /// Topic that owns the connection.
    pub topic_id: TopicId,
    /// Connection identifier in the selected graph view.
    pub connection_id: ConnectionId,
    /// Expected relationship kind.
    pub kind: ConnectionKind,
    /// Expected first endpoint, the source for a directed edge.
    pub from: PaperId,
    /// Expected second endpoint, the target for a directed edge.
    pub to: PaperId,
}

/// The data needed to display a topic's connection graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphView {
    /// Visible papers and their layout positions.
    pub nodes: Vec<GraphNode>,
    /// Visible connections between papers.
    pub edges: Vec<GraphEdge>,
    /// Current topic threshold for displaying similarity connections.
    pub similarity_threshold: f64,
}

/// A paper label with its link target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaperRef {
    /// Paper identifier.
    pub paper_id: PaperId,
    /// Display title of the paper.
    pub title: String,
}

/// A stored bibliography entry that witnesses a graph relationship.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedReferenceWitness {
    /// Current reference entry's identifier.
    pub reference_id: ReferenceId,
    /// Position or numeric marker in the original bibliography.
    pub ordinal: u32,
    /// Stored bibliography entry as written.
    pub raw_text: String,
    /// Where the entry was obtained.
    pub source: ReferenceSource,
}

/// The two bibliography entries backing one shared work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedReferenceMatch {
    /// Canonical namespaced identifier of the cited work.
    pub work_key: String,
    /// One entry per paper, in the same order as the edge's endpoints.
    pub entries: [SharedReferenceWitness; 2],
}

/// A page of distinct shared works for one connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedReferencePage {
    /// Total distinct shared works across all pages.
    pub work_count: u32,
    /// Page entries in canonical work-key order.
    pub matches: Vec<SharedReferenceMatch>,
    /// Offset for the next page, when more matches remain.
    pub next_offset: Option<u32>,
}

/// The explanation associated with a paper connection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ConnectionEvidence {
    /// Evidence from the bibliography of the citing paper.
    Cites {
        /// Reference used to match the cited paper.
        reference_id: ReferenceId,
        /// Sentence containing the citation, when located.
        citing_sentence: Option<String>,
        /// Passage containing the citation, when located.
        citing_passage_id: Option<PassageId>,
    },
    /// Exact identifiers appearing in both papers' bibliographies.
    SharedReferences {
        /// Positive count of distinct cited works.
        work_count: u32,
    },
    /// Evidence of content similarity between the papers.
    Similar {
        /// Cosine similarity score.
        score: f64,
        /// Generated explanation, when available.
        description: Option<String>,
        /// Passages referenced by the explanation.
        cited_passage_ids: Vec<PassageId>,
    },
    /// An association added by the user.
    Manual {
        /// User's explanation of the association, when supplied.
        note: Option<String>,
    },
}

/// Details displayed when the user selects a graph connection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectionDetail {
    /// Evidence explaining the connection.
    pub evidence: ConnectionEvidence,
    /// Endpoint papers, in the same order as the graph edge's `from` and `to` fields.
    pub papers: [PaperRef; 2],
    /// Current bibliography entry for a direct citation, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<SharedReferenceWitness>,
}

/// A single result for one aspect of one paper in a comparison.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Cell {
    /// A finding supported by validated citations.
    Cited {
        /// Finding about the requested aspect.
        text: String,
        /// Validated sources supporting the finding.
        citations: Vec<CitationView>,
    },
    /// The available material did not support a finding for the aspect.
    NotReported,
}

/// The result of comparing selected papers on specified aspects.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComparisonTable {
    /// Papers, in row order.
    pub rows: Vec<PaperRef>,
    /// Aspects, in column order.
    pub cols: Vec<String>,
    /// One row of cells per paper, with one cell per aspect in column order.
    pub cells: Vec<Vec<Cell>>,
    /// Whether validation replaced any unsupported findings with [`Cell::NotReported`].
    pub dropped_uncited_cells: bool,
}

/// Client-visible settings and API key presence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsView {
    #[serde(default)]
    pub chat_retrieval: Option<crate::settings::ChatRetrieval>,
    #[serde(default)]
    pub cohere_key_configured: bool,
    /// Configured model names and embedding dimensions.
    pub models: ModelSettings,
    /// Monthly spending limit.
    pub budget: BudgetSettings,
    /// File size, page count, timeout, and concurrency limits.
    pub ingest: IngestSettings,
    /// Defaults for similarity connections.
    pub graph: GraphSettings,
    /// Whether the active NVIDIA credential is configured.
    #[serde(default)]
    pub nvidia_key_configured: bool,
    /// Whether the OpenAI API key is configured.
    pub openai_key_configured: bool,
    /// Whether the OpenAlex API key is configured.
    pub openalex_key_configured: bool,
}

/// Token usage and estimated cost grouped by topic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TopicUsage {
    /// Topic charged for the usage, absent for unattributed or deleted topics.
    pub topic_id: Option<TopicId>,
    /// Display name of the topic, when available.
    pub topic_name: Option<TopicName>,
    /// Total input tokens.
    pub input_tokens: u64,
    /// Total output tokens.
    pub output_tokens: u64,
    /// Estimated cost in USD.
    pub total_usd: f64,
}

/// Token usage and estimated cost grouped by operation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationUsage {
    /// Model operation charged for the usage.
    pub operation: UsageOperation,
    /// Total input tokens.
    pub input_tokens: u64,
    /// Total output tokens.
    pub output_tokens: u64,
    /// Estimated cost in USD.
    pub total_usd: f64,
}

/// Model usage and spending for the requested month.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageSummary {
    /// Total estimated cost in USD.
    pub total_usd: f64,
    /// Usage grouped by topic, including unattributed usage.
    pub by_topic: Vec<TopicUsage>,
    /// Usage grouped by operation.
    pub by_operation: Vec<OperationUsage>,
    /// Configured monthly spending limit in USD, with zero meaning unlimited.
    pub limit_usd: f64,
    /// Remaining spending allowance in USD, absent when unlimited.
    pub remaining_usd: Option<f64>,
}

/// Availability of the configured models.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelCheck {
    /// Whether the configured answer model is available.
    pub answer_model_ok: bool,
    /// Whether the configured utility model is available.
    pub utility_model_ok: bool,
    /// Whether the configured embedding model is available.
    pub embedding_model_ok: bool,
    /// User-facing explanation, when available.
    pub message: Option<String>,
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;

    use serde::de::DeserializeOwned;
    use serde_json::{Value, from_value, json, to_value};
    use time::format_description::well_known::Rfc3339;

    use super::*;

    fn round_trip<T>(value: &T) -> serde_json::Result<Value>
    where
        T: Debug + PartialEq + Serialize + DeserializeOwned,
    {
        let json = to_value(value)?;
        assert_eq!(&from_value::<T>(json.clone())?, value);
        Ok(json)
    }

    #[test]
    fn topic_summary_round_trips_with_rfc3339_timestamp() -> Result<(), Box<dyn std::error::Error>>
    {
        let timestamp = "2026-12-12T01:02:03Z";
        let topic = TopicSummary {
            id: TopicId::new(1),
            name: TopicName::new("Attention")?,
            paper_count: 2,
            updated_at: OffsetDateTime::parse(timestamp, &Rfc3339)?,
            description: Some("Research on attention.".into()),
        };

        assert_eq!(
            round_trip(&topic)?,
            json!({
                "id": 1,
                "name": "Attention",
                "paper_count": 2,
                "updated_at": timestamp,
                "description": "Research on attention."
            })
        );
        Ok(())
    }

    #[test]
    fn topic_summary_accepts_older_payload_without_description() -> serde_json::Result<()> {
        let topic: TopicSummary = from_value(json!({
            "id": 1,
            "name": "Attention",
            "paper_count": 2,
            "updated_at": "2026-12-12T01:02:03Z"
        }))?;
        assert_eq!(topic.description, None);
        Ok(())
    }

    #[test]
    fn paper_views_round_trip_with_metadata_and_reference_links()
    -> Result<(), Box<dyn std::error::Error>> {
        let paper = PaperSummary {
            id: PaperId::new(2),
            title: "Attention models".into(),
            authors: vec!["A. Researcher".into()],
            year: Some(2024),
            abstract_text: Some("A study of attention.".into()),
            status: PaperStatus::Ready,
            stage: None,
            failure_reason: None,
        };
        let list_entry = round_trip(&paper)?;
        assert_eq!(list_entry.get("year"), Some(&json!(2024)));
        assert_eq!(
            list_entry.get("abstract"),
            Some(&json!("A study of attention."))
        );

        let membership = TopicRef {
            id: TopicId::new(1),
            name: TopicName::new("Attention")?,
        };
        let reference = ReferenceSummary {
            id: ReferenceId::new(3),
            raw_text: "A previous study.".into(),
            matched_paper_id: Some(PaperId::new(4)),
        };
        let detail = PaperDetail {
            summary: paper,
            doi: Some("10.1234/attention".into()),
            arxiv_id: Some("2401.01234".into()),
            openalex_id: None,
            has_pdf: true,
            page_count: Some(12),
            topics: vec![membership],
            references: vec![reference],
        };
        let detail = round_trip(&detail)?;
        assert_eq!(detail.get("id"), Some(&json!(2)));
        assert_eq!(
            detail.pointer("/references/0/matched_paper_id"),
            Some(&json!(4))
        );
        Ok(())
    }

    #[test]
    fn upload_results_round_trip_with_external_tags() -> serde_json::Result<()> {
        let paper_id = PaperId::new(2);
        for (result, wire) in [
            (
                UploadResult::Accepted { paper_id },
                json!({"Accepted": {"paper_id": 2}}),
            ),
            (
                UploadResult::Duplicate { existing: paper_id },
                json!({"Duplicate": {"existing": 2}}),
            ),
            (
                UploadResult::Rejected {
                    reason: "Choose a PDF file.".into(),
                },
                json!({"Rejected": {"reason": "Choose a PDF file."}}),
            ),
        ] {
            assert_eq!(round_trip(&result)?, wire);
        }
        Ok(())
    }

    #[test]
    fn import_results_round_trip_with_external_tags() -> serde_json::Result<()> {
        let paper_id = PaperId::new(2);
        for (result, wire) in [
            (
                ImportResult::Accepted {
                    paper_id,
                    status: PaperStatus::MetadataOnly,
                },
                json!({"Accepted": {"paper_id": 2, "status": "metadata_only"}}),
            ),
            (
                ImportResult::Duplicate { existing: paper_id },
                json!({"Duplicate": {"existing": 2}}),
            ),
        ] {
            assert_eq!(round_trip(&result)?, wire);
        }
        Ok(())
    }

    #[test]
    fn status_event_round_trips_with_failed_stage() -> serde_json::Result<()> {
        let event = PaperStatusEvent {
            paper_id: PaperId::new(2),
            status: PaperStatus::Failed,
            stage: JobStage::Extract,
            failure_reason: Some("The PDF has no text layer.".into()),
        };

        round_trip(&event)?;
        Ok(())
    }

    fn citation() -> CitationView {
        CitationView {
            marker: "S1".into(),
            paper_id: Some(PaperId::new(2)),
            passage_id: Some(PassageId::new(5)),
            paper_title: "Attention models".into(),
            page: "3–4".into(),
            quote: "The study used 100 samples.".into(),
        }
    }

    #[test]
    fn answer_events_round_trip_with_external_tags() -> serde_json::Result<()> {
        let source = SourceRef {
            marker: "S1".into(),
            paper_id: PaperId::new(2),
            paper_title: "Attention models".into(),
            page: "3–4".into(),
            quote: "The study used 100 samples.".into(),
        };
        for (event, wire) in [
            (
                AnswerEvent::Started {
                    conversation_id: ConversationId::new(6),
                    message_id: MessageId::new(7),
                },
                json!({"Started": {"conversation_id": 6, "message_id": 7}}),
            ),
            (
                AnswerEvent::Sources {
                    sources: vec![source],
                },
                json!({"Sources": {"sources": [{
                    "marker": "S1", "paper_id": 2, "paper_title": "Attention models",
                    "page": "3–4", "quote": "The study used 100 samples."
                }]}}),
            ),
            (
                AnswerEvent::Delta {
                    text: "100 samples [S1]".into(),
                },
                json!({"Delta": {"text": "100 samples [S1]"}}),
            ),
            (
                AnswerEvent::Completed {
                    outcome: Outcome::Answered,
                    citations: vec![citation()],
                    flags: vec![AnswerFlag::InvalidCitationsRemoved],
                },
                json!({"Completed": {
                    "outcome": "answered", "flags": ["invalid_citations_removed"],
                    "citations": [{"marker": "S1", "paper_id": 2, "passage_id": 5,
                        "paper_title": "Attention models", "page": "3–4",
                        "quote": "The study used 100 samples."}]
                }}),
            ),
            (
                AnswerEvent::Failed {
                    error: AppError::not_found("topic"),
                },
                json!({"Failed": {"error": {"NotFound": {"entity": "topic"}}}}),
            ),
        ] {
            assert_eq!(round_trip(&event)?, wire);
        }
        Ok(())
    }

    #[test]
    fn removed_source_round_trips_without_a_live_link() -> serde_json::Result<()> {
        let citation = CitationView {
            paper_id: None,
            passage_id: None,
            ..citation()
        };

        assert_eq!(
            round_trip(&citation)?,
            json!({
                "marker": "S1", "paper_id": null, "passage_id": null,
                "paper_title": "Attention models", "page": "3–4", "quote": "The study used 100 samples."
            })
        );
        Ok(())
    }

    #[test]
    fn search_hit_round_trips_with_passage_location() -> serde_json::Result<()> {
        let hit = SearchHit {
            passage_id: PassageId::new(5),
            paper_id: PaperId::new(2),
            paper_title: "Attention models".into(),
            page_start: 3,
            section: Some("Methods".into()),
            snippet: "The study used 100 samples.".into(),
            highlights: vec![CharRange { start: 15, end: 18 }],
            score: 0.5,
        };

        round_trip(&hit)?;
        Ok(())
    }

    #[test]
    fn graph_round_trips_with_pinned_node_and_directed_edge()
    -> Result<(), Box<dyn std::error::Error>> {
        let node = GraphNode {
            paper_id: PaperId::new(2),
            title: "Attention models".into(),
            year: Some(2024),
            degree: 1,
            x: -12.5,
            y: 32.0,
            pinned: true,
            status: PaperStatus::Ready,
        };
        let earlier = GraphNode {
            paper_id: PaperId::new(4),
            title: "A previous study".into(),
            year: None,
            x: 15.0,
            pinned: false,
            status: PaperStatus::MetadataOnly,
            ..node
        };
        let graph = GraphView {
            nodes: vec![node, earlier],
            edges: vec![
                GraphEdge {
                    id: ConnectionId::new(8),
                    kind: ConnectionKind::Cites,
                    from: PaperId::new(2),
                    to: PaperId::new(4),
                    directed: true,
                    label: ConnectionLabel::new("cites")?,
                    origin: ConnectionOrigin::Auto,
                    shared_work_count: None,
                },
                GraphEdge {
                    id: ConnectionId::new(9),
                    kind: ConnectionKind::SharedReferences,
                    from: PaperId::new(2),
                    to: PaperId::new(4),
                    directed: false,
                    label: ConnectionLabel::new("shared_references")?,
                    origin: ConnectionOrigin::Auto,
                    shared_work_count: Some(4),
                },
            ],
            similarity_threshold: 0.75,
        };

        let json = round_trip(&graph)?;
        assert!(json.pointer("/edges/0/shared_work_count").is_none());
        assert_eq!(json.pointer("/edges/1/shared_work_count"), Some(&json!(4)));
        assert_eq!(
            json.pointer("/edges/1/kind"),
            Some(&json!("shared_references"))
        );
        let identity = round_trip(&graph.edges[1].identity(TopicId::new(12)))?;
        assert_eq!(
            identity,
            json!({
                "topic_id": 12, "connection_id": 9, "kind": "shared_references", "from": 2, "to": 4
            })
        );
        Ok(())
    }

    fn endpoints() -> [PaperRef; 2] {
        [
            PaperRef {
                paper_id: PaperId::new(2),
                title: "Attention models".into(),
            },
            PaperRef {
                paper_id: PaperId::new(4),
                title: "A previous study".into(),
            },
        ]
    }

    #[test]
    fn connection_detail_round_trips_each_evidence_kind() -> serde_json::Result<()> {
        for evidence in [
            ConnectionEvidence::Cites {
                reference_id: ReferenceId::new(3),
                citing_sentence: None,
                citing_passage_id: None,
            },
            ConnectionEvidence::SharedReferences { work_count: 4 },
            ConnectionEvidence::Similar {
                score: 0.75,
                description: Some("Both describe attention.".into()),
                cited_passage_ids: vec![PassageId::new(5)],
            },
            ConnectionEvidence::Manual {
                note: Some("Discuss together.".into()),
            },
        ] {
            let reference = matches!(evidence, ConnectionEvidence::Cites { .. }).then(|| {
                SharedReferenceWitness {
                    reference_id: ReferenceId::new(3),
                    ordinal: 1,
                    raw_text: "[1] An earlier study".into(),
                    source: ReferenceSource::Parsed,
                }
            });
            round_trip(&ConnectionDetail {
                evidence,
                papers: endpoints(),
                reference,
            })?;
        }
        Ok(())
    }

    #[test]
    fn shared_reference_page_round_trips_order_and_source_origin() -> serde_json::Result<()> {
        let page = SharedReferencePage {
            work_count: 4,
            matches: vec![SharedReferenceMatch {
                work_key: "doi:10.1234/shared".into(),
                entries: [
                    SharedReferenceWitness {
                        reference_id: ReferenceId::new(5),
                        ordinal: 2,
                        raw_text: "[2] Shared work".into(),
                        source: ReferenceSource::Parsed,
                    },
                    SharedReferenceWitness {
                        reference_id: ReferenceId::new(21),
                        ordinal: 9,
                        raw_text: "Shared work".into(),
                        source: ReferenceSource::Openalex,
                    },
                ],
            }],
            next_offset: Some(3),
        };
        let json = round_trip(&page)?;
        assert_eq!(
            json.pointer("/matches/0/entries/0/ordinal"),
            Some(&json!(2))
        );
        assert_eq!(
            json.pointer("/matches/0/entries/1/raw_text"),
            Some(&json!("Shared work"))
        );
        assert_eq!(
            json.pointer("/matches/0/entries/1/source"),
            Some(&json!("openalex"))
        );
        assert_eq!(json.pointer("/next_offset"), Some(&json!(3)));
        Ok(())
    }

    #[test]
    fn comparison_round_trips_cited_and_not_reported_cells() -> serde_json::Result<()> {
        let table = ComparisonTable {
            rows: endpoints().into(),
            cols: vec!["Data".into()],
            cells: vec![
                vec![Cell::Cited {
                    text: "100 samples".into(),
                    citations: vec![citation()],
                }],
                vec![Cell::NotReported],
            ],
            dropped_uncited_cells: true,
        };

        let json = round_trip(&table)?;
        assert_eq!(json.pointer("/cells/1/0"), Some(&json!("NotReported")));
        Ok(())
    }

    #[test]
    fn settings_and_model_check_round_trip_with_key_presence_booleans() -> serde_json::Result<()> {
        let settings = SettingsView {
            chat_retrieval: None,
            cohere_key_configured: false,
            models: ModelSettings::default(),
            budget: BudgetSettings::default(),
            ingest: IngestSettings::default(),
            graph: GraphSettings::default(),
            nvidia_key_configured: false,
            openai_key_configured: true,
            openalex_key_configured: false,
        };
        let check = ModelCheck {
            answer_model_ok: true,
            utility_model_ok: true,
            embedding_model_ok: false,
            message: Some("The embedding model is unavailable.".into()),
        };

        let json = round_trip(&settings)?;
        assert_eq!(json.get("openai_key_configured"), Some(&json!(true)));
        assert_eq!(json.get("openalex_key_configured"), Some(&json!(false)));
        round_trip(&check)?;
        Ok(())
    }

    #[test]
    fn monthly_usage_round_trips_unattributed_cost_and_unlimited_budget() -> serde_json::Result<()>
    {
        let usage = UsageSummary {
            total_usd: 0.25,
            by_topic: vec![TopicUsage {
                topic_id: None,
                topic_name: None,
                input_tokens: 1_000,
                output_tokens: 0,
                total_usd: 0.25,
            }],
            by_operation: vec![OperationUsage {
                operation: UsageOperation::Embed,
                input_tokens: 1_000,
                output_tokens: 0,
                total_usd: 0.25,
            }],
            limit_usd: 0.0,
            remaining_usd: None,
        };

        round_trip(&usage)?;
        Ok(())
    }
}
