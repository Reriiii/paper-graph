//! Settings for the local configuration file, with defaults and startup validation.

use std::{collections::BTreeMap, num::NonZeroU16};

use serde::{Deserialize, Serialize};
use thiserror::Error;

const DEFAULT_CHAT_MODEL: &str = "gpt-6-luna";
const DEFAULT_EMBEDDING_MODEL: &str = "text-embedding-3-small";
const DEFAULT_LOCAL_MODEL: &str = "qwen2.5-7b-instruct-q4-k-m";
const DEFAULT_CHAT_PRICE: Price = Price {
    input: 0.10,
    output: 0.50,
};

/// A model offered in Ask with its standard OpenAI token rates.
pub struct AskModel {
    /// ID sent to the Responses API.
    pub id: &'static str,
    /// Display name in the model picker.
    pub label: &'static str,
    /// Standard token rates, overridden by an explicit local price entry.
    pub price: Price,
}

/// Current OpenAI models for Ask, from the model catalog's standard tier.
/// <https://developers.openai.com/api/docs/models>
pub const ASK_MODELS: [AskModel; 4] = [
    AskModel {
        id: DEFAULT_CHAT_MODEL,
        label: "GPT-6 Luna",
        price: DEFAULT_CHAT_PRICE,
    },
    AskModel {
        id: "gpt-6.1-terra",
        label: "GPT-6.1 Terra",
        price: Price {
            input: 1.0,
            output: 5.0,
        },
    },
    AskModel {
        id: "gpt-6.2-sol",
        label: "GPT-6.2 Sol",
        price: Price {
            input: 2.0,
            output: 10.0,
        },
    },
    AskModel {
        id: "gpt-6.3-astra",
        label: "GPT-6.3 Astra",
        price: Price {
            input: 8.0,
            output: 40.0,
        },
    },
];

/// Application settings read from `paper-graph.toml`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    /// Local HTTP server settings.
    pub server: ServerSettings,
    /// Models used for language and embedding operations.
    pub models: ModelSettings,
    /// Rates in USD per million tokens, keyed by model name.
    ///
    /// The default rates apply when this table is omitted. A supplied table specifies all rates.
    pub prices: BTreeMap<String, Price>,
    /// Spending limit for paid operations.
    pub budget: BudgetSettings,
    /// Scholarly metadata settings.
    pub scholarly: ScholarlySettings,
    /// Source ingestion limits.
    pub ingest: IngestSettings,
    /// Passage retrieval settings.
    pub retrieval: RetrievalSettings,
    /// Defaults for building topic graphs.
    pub graph: GraphSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            server: ServerSettings::default(),
            models: ModelSettings::default(),
            prices: BTreeMap::from([
                (DEFAULT_CHAT_MODEL.to_owned(), DEFAULT_CHAT_PRICE),
                (
                    DEFAULT_EMBEDDING_MODEL.to_owned(),
                    Price {
                        input: 0.02,
                        output: 0.0,
                    },
                ),
            ]),
            budget: BudgetSettings::default(),
            scholarly: ScholarlySettings::default(),
            ingest: IngestSettings::default(),
            retrieval: RetrievalSettings::default(),
            graph: GraphSettings::default(),
        }
    }
}

impl Settings {
    pub fn reader(&self) -> &str {
        match self.retrieval.reader {
            Some(reader) => reader.id(),
            None => self.models.answer(),
        }
    }

    /// Effective retrieval for this NVIDIA turn, including workspace defaults.
    pub fn chat_retrieval(&self) -> Option<ChatRetrieval> {
        if !self.models.is_nvidia() {
            return None;
        }
        let bge = self.models.uses_bge();
        Some(self.retrieval.chat.unwrap_or(ChatRetrieval {
            embedding: if bge {
                ChatEmbedding::Bge
            } else {
                ChatEmbedding::Nvidia
            },
            reranker: if bge {
                ChatReranker::Cohere
            } else {
                ChatReranker::Nvidia
            },
            passages: self.retrieval.passages_per_answer,
            reviewer: None,
            synthesis: None,
        }))
    }

    /// Checks all configured ranges, model names, and prices.
    ///
    /// # Errors
    ///
    /// Returns one [`SettingsError`] per invalid port, limit, threshold, model name, or rate,
    /// and one per configured model whose price is missing.
    pub fn validate(&self) -> Result<(), Vec<SettingsError>> {
        let mut errors = Vec::new();

        if self.models.free_only
            && (self.models.provider == ModelProvider::OpenAi || self.models.uses_bge())
        {
            errors.push(SettingsError::new(
                "models.free_only",
                "requires local or NVIDIA with bge_cohere disabled",
            ));
        }

        if !(1..=i64::from(u16::MAX)).contains(&self.server.port) {
            errors.push(SettingsError::new(
                "server.port",
                "must be between 1 and 65535",
            ));
        }
        if self.models.is_local() && i64::from(self.models.local_port.get()) == self.server.port {
            errors.push(SettingsError::new(
                "models.local_port",
                "must differ from the app port",
            ));
        }

        for (key, limit) in [
            (
                "models.embedding_dimensions",
                self.models.embedding_dimensions,
            ),
            ("ingest.max_file_mb", self.ingest.max_file_mb),
            ("ingest.max_pages", self.ingest.max_pages),
            (
                "ingest.extract_timeout_secs",
                self.ingest.extract_timeout_secs,
            ),
            ("ingest.concurrent_jobs", self.ingest.concurrent_jobs),
            (
                "retrieval.passages_per_answer",
                self.retrieval.passages_per_answer,
            ),
            ("graph.similar_top_k", self.graph.similar_top_k),
        ] {
            if limit <= 0 {
                errors.push(SettingsError::new(key, "must be greater than zero"));
            }
        }

        if self.retrieval.max_recovery_rounds > 2 {
            errors.push(SettingsError::new(
                "retrieval.max_recovery_rounds",
                "must be at most two",
            ));
        }

        for (key, name) in [
            ("models.answer_model", &self.models.answer_model),
            ("models.utility_model", &self.models.utility_model),
            ("models.embedding_model", &self.models.embedding_model),
        ] {
            if name.trim().is_empty() {
                errors.push(SettingsError::new(
                    key,
                    "model name must contain non-whitespace text",
                ));
            } else if self.models.provider == ModelProvider::OpenAi
                && !self.prices.contains_key(name)
            {
                errors.push(SettingsError::new(
                    key,
                    format!("missing price at prices.{name:?}"),
                ));
            }
        }
        if self.models.local_model.trim().is_empty() {
            errors.push(SettingsError::new(
                "models.local_model",
                "model alias must contain non-whitespace text",
            ));
        }
        if self.models.local_embedding_model.trim().is_empty() {
            errors.push(SettingsError::new(
                "models.local_embedding_model",
                "model alias must contain non-whitespace text",
            ));
        }
        if self.models.is_local()
            && self.models.local_embedding_port.is_some_and(|port| {
                port == self.models.local_port || i64::from(port.get()) == self.server.port
            })
        {
            errors.push(SettingsError::new(
                "models.local_embedding_port",
                "must differ from the generation and app ports",
            ));
        }
        if self.models.local_vision_model.trim().is_empty() {
            errors.push(SettingsError::new(
                "models.local_vision_model",
                "model alias must contain non-whitespace text",
            ));
        }
        if self.models.vision_port().is_some_and(|port| {
            port == self.models.local_port
                || Some(port) == self.models.local_embedding_port
                || i64::from(port.get()) == self.server.port
        }) {
            errors.push(SettingsError::new(
                "models.local_vision_port",
                "must differ from the generation, embedding, and app ports",
            ));
        }

        for (model, price) in &self.prices {
            if model.trim().is_empty() {
                errors.push(SettingsError::new(
                    format!("prices.{model:?}"),
                    "model name must contain non-whitespace text",
                ));
            }
            for (field, rate) in [("input", price.input), ("output", price.output)] {
                if !(0.0..=f64::MAX).contains(&rate) {
                    errors.push(SettingsError::new(
                        format!("prices.{model:?}.{field}"),
                        "must be finite and non-negative",
                    ));
                }
            }
        }

        if !(0.0..=f64::MAX).contains(&self.budget.monthly_limit_usd) {
            errors.push(SettingsError::new(
                "budget.monthly_limit_usd",
                "must be finite and non-negative",
            ));
        }

        for (key, threshold) in [
            (
                "retrieval.refusal_threshold",
                self.retrieval.refusal_threshold,
            ),
            (
                "graph.default_similarity_threshold",
                self.graph.default_similarity_threshold,
            ),
        ] {
            if !(0.0..=1.0).contains(&threshold) {
                errors.push(SettingsError::new(key, "must be between 0.0 and 1.0"));
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// Returns the configured token rates for the exact model name, if present.
    pub fn price_for(&self, model: &str) -> Option<Price> {
        self.prices.get(model).copied()
    }
}

/// Settings for the loopback HTTP server.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct ServerSettings {
    /// Local port in the range 1 through 65535.
    pub port: i64,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self { port: 7878 }
    }
}

/// Hosted models used together by the NVIDIA provider.
pub const NVIDIA_CHAT: &str = "nvidia/nemotron-3-ultra-550b-a55b";
pub const NVIDIA_SUPER: &str = "nvidia/nemotron-3.5-super-vl-120b-a12b";
pub const NVIDIA_EMBED: &str = "nvidia/nemotron-3.5-embed-8b";
pub const NVIDIA_RERANK: &str = "nvidia/nemotron-3.5-rerank-8b";

pub const BGE_M3: &str = "@cf/baai/bge-m3";
pub const BGE_LARGE: &str = "@cf/baai/bge-large-en-v1.5";
pub const BGE_RERANK: &str = "@cf/baai/bge-reranker-base";
pub const KAGGLE_EMBED: &str = "kaggle/Qwen/Qwen3-Embedding-0.6B";
pub const KAGGLE_RERANK: &str = "kaggle/BAAI/bge-reranker-base";
pub const COHERE_RERANK: &str = "rerank-v5.0-pro";

/// Backend used for generation and retrieval.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelProvider {
    /// OpenAI generation and embeddings.
    #[default]
    #[serde(rename = "openai")]
    OpenAi,
    /// NVIDIA API Catalog generation, embeddings and passage reranking.
    Nvidia,
    /// Local llama.cpp generation and keyword retrieval.
    LlamaCpp,
}

/// NVIDIA model choice for generation, review or synthesis.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NvidiaModel {
    #[default]
    Ultra,
    Super,
}
impl NvidiaModel {
    pub const CHOICES: [Self; 2] = [Self::Super, Self::Ultra];

    pub fn from_id(id: &str) -> Option<Self> {
        Self::CHOICES.into_iter().find(|m| m.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Super => "Nemotron 3.5 Super",
            Self::Ultra => "Nemotron 3 Ultra",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Ultra => NVIDIA_CHAT,
            Self::Super => NVIDIA_SUPER,
        }
    }
}

/// Separate from the workspace provider so only interactive turns opt in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatModel {
    Super,
    Ultra,
    Groq,
    OpenRouter,
    Kaggle,
    Gemini,
    GlmFree,
}

impl ChatModel {
    pub const CHOICES: [Self; 7] = [
        Self::Super,
        Self::Ultra,
        Self::Groq,
        Self::Gemini,
        Self::GlmFree,
        Self::OpenRouter,
        Self::Kaggle,
    ];

    pub fn from_id(id: &str) -> Option<Self> {
        Self::CHOICES.into_iter().find(|choice| choice.id() == id)
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Super => NVIDIA_SUPER,
            Self::Ultra => NVIDIA_CHAT,
            Self::Groq => "groq/openai/gpt-oss-120b",
            Self::Gemini => "google/gemini-3.5-flash-lite",
            Self::GlmFree => "openrouter/z-ai/glm-5.3:free",
            Self::OpenRouter => "openrouter/openai/gpt-oss-120b",
            Self::Kaggle => "kaggle/Qwen/Qwen3-8B",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Super => NvidiaModel::Super.label(),
            Self::Ultra => NvidiaModel::Ultra.label(),
            Self::Groq => "Groq · GPT-OSS 120B",
            Self::Gemini => "Google · Gemini 3.5 Flash-Lite",
            Self::GlmFree => "OpenRouter · GLM 5.3 Free",
            Self::OpenRouter => "OpenRouter · GPT-OSS 120B",
            Self::Kaggle => "Kaggle · Qwen3 8B",
        }
    }
}

/// Account-dependent routes require the operator to keep those accounts on free plans.
pub fn free_route(id: &str) -> bool {
    matches!(
        id,
        NVIDIA_SUPER | NVIDIA_CHAT | NVIDIA_EMBED | NVIDIA_RERANK
    ) || [ChatModel::Groq, ChatModel::Gemini, ChatModel::GlmFree]
        .iter()
        .any(|m| m.id() == id)
}

/// Model names and embedding dimensions.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct ModelSettings {
    /// Active backend. All providers retain their own configuration.
    pub provider: ModelProvider,
    /// The operator confirms that the allowed hosted accounts have no paid billing.
    pub free_only: bool,
    pub nvidia_model: NvidiaModel,
    /// Explicitly enable Cloudflare and Cohere for NVIDIA workspaces.
    pub bge_cohere: bool,
    /// Loopback port for llama.cpp.
    pub local_port: NonZeroU16,
    /// llama.cpp alias used for both answer and utility generation.
    pub local_model: String,
    /// Optional llama.cpp embedding server port, enabled in local mode only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_embedding_port: Option<NonZeroU16>,
    /// Alias of the local Qwen3-Embedding checkpoint.
    pub local_embedding_model: String,
    /// Optional loopback image reader for local and NVIDIA chat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_vision_port: Option<NonZeroU16>,
    /// Alias of the configured local vision model.
    pub local_vision_model: String,
    /// OpenAI model used for answers.
    pub answer_model: String,
    /// OpenAI model used for other language tasks.
    pub utility_model: String,
    /// Model used to produce embeddings.
    pub embedding_model: String,
    /// Number of dimensions requested per embedding.
    pub embedding_dimensions: i64,
}

impl Default for ModelSettings {
    fn default() -> Self {
        Self {
            provider: ModelProvider::default(),
            free_only: false,
            nvidia_model: NvidiaModel::default(),
            bge_cohere: false,
            local_port: NonZeroU16::MIN.saturating_add(8079),
            local_model: DEFAULT_LOCAL_MODEL.to_owned(),
            local_embedding_port: None,
            local_embedding_model: "qwen3-embedding-0.6b-q8".to_owned(),
            local_vision_port: None,
            local_vision_model: "qwen3-vl-2b-instruct-q4-k-m".to_owned(),
            answer_model: DEFAULT_CHAT_MODEL.to_owned(),
            utility_model: DEFAULT_CHAT_MODEL.to_owned(),
            embedding_model: DEFAULT_EMBEDDING_MODEL.to_owned(),
            embedding_dimensions: 512,
        }
    }
}

impl ModelSettings {
    /// Whether the local provider is active.
    pub fn is_local(&self) -> bool {
        self.provider == ModelProvider::LlamaCpp
    }

    pub fn is_nvidia(&self) -> bool {
        self.provider == ModelProvider::Nvidia
    }

    /// Only use a separately configured loopback reader for PDF images.
    pub fn vision_port(&self) -> Option<NonZeroU16> {
        if self.is_local() || self.is_nvidia() {
            self.local_vision_port
        } else {
            None
        }
    }

    pub fn uses_bge(&self) -> bool {
        self.is_nvidia() && self.bge_cohere
    }

    /// Model-specific index, separate from the legacy OpenAI column.
    pub fn local_vector_model(&self) -> Option<&str> {
        if self.is_nvidia() {
            return Some(if self.bge_cohere {
                BGE_M3
            } else {
                NVIDIA_EMBED
            });
        }
        (self.is_local() && self.local_embedding_port.is_some())
            .then_some(self.local_embedding_model.as_str())
    }

    /// Model sent for the next answer.
    pub fn answer(&self) -> &str {
        if self.is_nvidia() {
            self.nvidia_model.id()
        } else if self.is_local() {
            &self.local_model
        } else {
            &self.answer_model
        }
    }

    /// Model sent for the next utility request.
    pub fn utility(&self) -> &str {
        if self.is_nvidia() {
            self.nvidia_model.id()
        } else if self.is_local() {
            &self.local_model
        } else {
            &self.utility_model
        }
    }
}

/// A model's input and output prices in USD per million tokens.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct Price {
    /// Price per million input tokens.
    pub input: f64,
    /// Price per million output tokens.
    pub output: f64,
}

/// Monthly spending limit for paid operations.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct BudgetSettings {
    /// Monthly limit in USD. Zero disables the limit.
    pub monthly_limit_usd: f64,
}

impl Default for BudgetSettings {
    fn default() -> Self {
        Self {
            monthly_limit_usd: 10.0,
        }
    }
}

/// Settings for scholarly metadata services.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ScholarlySettings {
    /// Optional contact email for Crossref's polite pool. An empty string omits it.
    pub crossref_mailto: String,
}

/// File and job limits for source ingestion.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct IngestSettings {
    /// Optional directory with trusted local OCR checkpoints.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ocr_model_dir: Option<String>,
    /// Skip local OCR for new extractions.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ocr_disabled: bool,
    /// Maximum file size in megabytes.
    pub max_file_mb: i64,
    /// Maximum number of pages per file.
    pub max_pages: i64,
    /// Maximum time in seconds for text extraction.
    pub extract_timeout_secs: i64,
    /// Maximum number of ingestion jobs running at once.
    pub concurrent_jobs: i64,
}

impl Default for IngestSettings {
    fn default() -> Self {
        Self {
            ocr_model_dir: None,
            ocr_disabled: false,
            max_file_mb: 50,
            max_pages: 500,
            extract_timeout_secs: 120,
            concurrent_jobs: 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatEmbedding {
    Auto,
    /// On-demand lexical vectors, with no remote calls or persisted index.
    Sparse,
    Nvidia,
    Bge,
    Large,
    Kaggle,
    Keyword,
}

impl ChatEmbedding {
    pub const CHOICES: [Self; 4] = [Self::Nvidia, Self::Bge, Self::Large, Self::Kaggle];
    pub fn priority(bge_cohere: bool) -> [Self; 4] {
        let mut models = Self::CHOICES;
        if bge_cohere {
            models.swap(0, 1);
        }
        models
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Nvidia => NVIDIA_EMBED,
            Self::Sparse => "local-sparse",
            Self::Bge => BGE_M3,
            Self::Large => BGE_LARGE,
            Self::Kaggle => KAGGLE_EMBED,
            Self::Keyword => "keyword",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatReranker {
    Auto,
    Local,
    Nvidia,
    Cohere,
    Bge,
    Kaggle,
    Off,
}

impl ChatReranker {
    pub const CHOICES: [Self; 4] = [Self::Nvidia, Self::Bge, Self::Cohere, Self::Kaggle];
    /// Keyword fallback may share candidates only with the opted-in workspace ranker.
    pub fn priority(bge_cohere: bool, embedding: ChatEmbedding) -> &'static [Self] {
        match (bge_cohere, embedding) {
            (_, ChatEmbedding::Sparse) => &[Self::Local],
            (true, ChatEmbedding::Keyword) => &[Self::Cohere],
            (false, ChatEmbedding::Keyword) => &[],
            (true, _) => &[Self::Cohere, Self::Nvidia, Self::Bge, Self::Kaggle],
            (false, _) => &Self::CHOICES,
        }
    }
    pub fn id(self) -> Option<&'static str> {
        match self {
            Self::Auto => Some("auto"),
            Self::Local => Some("local-terms"),
            Self::Bge => Some(BGE_RERANK),
            Self::Kaggle => Some(KAGGLE_RERANK),
            Self::Nvidia => Some(NVIDIA_RERANK),
            Self::Cohere => Some(COHERE_RERANK),
            Self::Off => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct ChatRetrieval {
    /// Unset roles follow the selected reader, including on older turns.
    #[serde(default)]
    pub reviewer: Option<ChatModel>,
    #[serde(default)]
    pub synthesis: Option<ChatModel>,
    pub embedding: ChatEmbedding,
    pub reranker: ChatReranker,
    pub passages: i64,
}

impl ChatRetrieval {
    pub const DEPTHS: [i64; 3] = [5, 10, 20];

    pub fn automatic(passages: i64) -> Self {
        Self {
            embedding: ChatEmbedding::Auto,
            reranker: ChatReranker::Auto,
            passages,
            reviewer: None,
            synthesis: None,
        }
    }
}

/// Passage retrieval settings for answering questions.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct RetrievalSettings {
    /// Request-local override, never saved to the workspace configuration.
    #[serde(skip)]
    pub chat: Option<ChatRetrieval>,
    #[serde(skip)]
    pub reader: Option<ChatModel>,
    /// Number of passages to retrieve per answer.
    pub passages_per_answer: i64,
    /// Minimum relevance for answering, on a scale from 0 to 1.
    pub refusal_threshold: f64,
    /// Maximum distinct evidence recovery rounds shared by one answer (0–2).
    pub max_recovery_rounds: u8,
}

impl Default for RetrievalSettings {
    fn default() -> Self {
        Self {
            chat: None,
            reader: None,
            passages_per_answer: 10,
            refusal_threshold: 0.30,
            max_recovery_rounds: 1,
        }
    }
}

/// Defaults for similarity edges in topic graphs.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct GraphSettings {
    /// Maximum number of similar neighbors per paper.
    pub similar_top_k: i64,
    /// Initial topic similarity threshold, on a scale from 0 to 1.
    pub default_similarity_threshold: f64,
    /// Opt in to graph-assisted Chat retrieval for supported questions.
    pub assisted_chat: bool,
}

impl Default for GraphSettings {
    fn default() -> Self {
        Self {
            similar_top_k: 5,
            default_similarity_threshold: 0.55,
            assisted_chat: false,
        }
    }
}

/// A setting that failed startup validation.
#[derive(Debug, Error, PartialEq, Eq)]
#[error("{key}: {message}")]
pub struct SettingsError {
    /// Dotted path of the invalid setting.
    pub key: String,
    message: String,
}

impl SettingsError {
    fn new(key: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            message: message.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::{from_value, json, to_value};

    #[test]
    fn defaults_match_the_config_contract() -> Result<(), serde_json::Error> {
        let contract = json!({
            "server": {"port": 7878},
            "models": {
                "provider": "openai",
                "free_only": false,
                "nvidia_model": "ultra",
                "bge_cohere": false,
                "local_port": 8080,
                "local_model": "qwen2.5-7b-instruct-q4-k-m",
                "local_embedding_model": "qwen3-embedding-0.6b-q8",
                "local_vision_model": "qwen3-vl-2b-instruct-q4-k-m",
                "answer_model": "gpt-6-luna",
                "utility_model": "gpt-6-luna",
                "embedding_model": "text-embedding-3-small",
                "embedding_dimensions": 512,
            },
            "prices": {
                "gpt-6-luna": {"input": 0.10, "output": 0.50},
                "text-embedding-3-small": {"input": 0.02, "output": 0.0},
            },
            "budget": {"monthly_limit_usd": 10.0},
            "scholarly": {"crossref_mailto": ""},
            "ingest": {
                "max_file_mb": 50,
                "max_pages": 500,
                "extract_timeout_secs": 120,
                "concurrent_jobs": 2,
            },
            "retrieval": {"passages_per_answer": 10, "refusal_threshold": 0.30, "max_recovery_rounds": 1},
            "graph": {"similar_top_k": 5, "default_similarity_threshold": 0.55, "assisted_chat": false},
        });
        let defaults = Settings::default();

        assert_eq!(to_value(&defaults)?, contract);
        assert_eq!(from_value::<Settings>(contract)?, defaults);
        assert_eq!(defaults.validate(), Ok(()));
        Ok(())
    }

    #[test]
    fn auto_ranking_limits_keyword_fallback_to_the_opted_in_workspace() {
        use ChatEmbedding::{Bge, Keyword};
        use ChatReranker::{Cohere, Nvidia};
        assert_eq!(ChatReranker::priority(false, Keyword), &[]);
        assert_eq!(ChatReranker::priority(true, Keyword), &[Cohere]);
        assert_eq!(ChatReranker::priority(false, Bge).first(), Some(&Nvidia));
        assert_eq!(ChatReranker::priority(true, Bge).first(), Some(&Cohere));
    }

    #[test]
    fn recovery_budget_is_bounded_and_can_be_disabled() {
        let mut settings = Settings::default();
        settings.retrieval.max_recovery_rounds = 0;
        assert!(settings.validate().is_ok());
        settings.retrieval.max_recovery_rounds = 3;
        assert!(settings.validate().is_err());
    }

    #[test]
    fn partial_settings_fill_defaults_and_allow_unknown_keys() -> Result<(), serde_json::Error> {
        let settings: Settings = from_value(json!({
            "models": {"embedding_dimensions": 1024},
            "ingest": {"max_pages": 120, "unknown_field": true},
            "unknown_section": {},
        }))?;
        let mut expected = Settings::default();
        expected.models.embedding_dimensions = 1024;
        expected.ingest.max_pages = 120;

        assert_eq!(settings, expected);
        Ok(())
    }

    #[test]
    fn looks_up_custom_prices_by_exact_model_name() -> Result<(), serde_json::Error> {
        let settings: Settings = from_value(json!({
            "models": {
                "answer_model": "gpt-x",
                "utility_model": "gpt-x",
                "embedding_model": "gpt-x",
            },
            "prices": {"gpt-x": {"input": 0.25, "output": 0.75}},
        }))?;

        assert_eq!(settings.validate(), Ok(()));
        assert_eq!(
            settings.price_for("gpt-x"),
            Some(Price {
                input: 0.25,
                output: 0.75
            })
        );
        assert_eq!(settings.price_for("GPT-X"), None);
        assert_eq!(settings.price_for("gpt-6-luna"), None);
        Ok(())
    }

    #[test]
    fn a_price_entry_requires_both_rates() {
        let result = from_value::<Settings>(json!({
            "prices": {"gpt-x": {"input": 0.25}},
        }));

        assert!(result.is_err());
    }

    #[test]
    fn validates_port_range_and_accepts_threshold_boundaries() {
        let mut settings = Settings::default();
        for port in [-1, 0, 65536] {
            settings.server.port = port;
            assert_validation_keys(&settings, &["server.port"]);
        }

        settings.budget.monthly_limit_usd = 0.0;
        for port in [1, 65535] {
            settings.server.port = port;
            for threshold in [0.0, 1.0] {
                settings.retrieval.refusal_threshold = threshold;
                settings.graph.default_similarity_threshold = threshold;
                assert_eq!(settings.validate(), Ok(()));
            }
        }
    }

    #[test]
    fn each_integer_limit_must_be_positive() -> Result<(), serde_json::Error> {
        for (section, field) in [
            ("models", "embedding_dimensions"),
            ("ingest", "max_file_mb"),
            ("ingest", "max_pages"),
            ("ingest", "extract_timeout_secs"),
            ("ingest", "concurrent_jobs"),
            ("retrieval", "passages_per_answer"),
            ("graph", "similar_top_k"),
        ] {
            for limit in [-1, 0] {
                let settings = from_value(json!({(section): {(field): limit}}))?;
                assert_validation_keys(&settings, &[&format!("{section}.{field}")]);
            }
        }
        Ok(())
    }

    #[test]
    fn thresholds_must_be_in_the_unit_interval() {
        let mut settings = Settings::default();
        for invalid in [-0.01, 1.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            settings.retrieval.refusal_threshold = invalid;
            settings.graph.default_similarity_threshold = invalid;
            assert_validation_keys(
                &settings,
                &[
                    "retrieval.refusal_threshold",
                    "graph.default_similarity_threshold",
                ],
            );
        }
    }

    #[test]
    fn prices_and_budget_must_be_finite_and_non_negative() {
        let mut settings = Settings::default();
        for invalid in [-0.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            settings.prices.insert(
                "gpt-x".to_owned(),
                Price {
                    input: invalid,
                    output: invalid,
                },
            );
            settings.budget.monthly_limit_usd = invalid;
            assert_validation_keys(
                &settings,
                &[
                    r#"prices."gpt-x".input"#,
                    r#"prices."gpt-x".output"#,
                    "budget.monthly_limit_usd",
                ],
            );
        }
    }

    #[test]
    fn each_configured_model_requires_a_nonblank_name_and_price() -> Result<(), serde_json::Error> {
        for field in ["answer_model", "utility_model", "embedding_model"] {
            let key = format!("models.{field}");
            for name in ["", "  ", "gpt-x"] {
                let settings = from_value(json!({"models": {(field): name}}))?;
                assert_validation_keys(&settings, &[&key]);
            }
        }
        Ok(())
    }

    #[test]
    fn reports_independent_errors_in_one_pass() -> Result<(), serde_json::Error> {
        let settings = from_value(json!({
            "server": {"port": 0},
            "ingest": {"max_pages": -1},
            "models": {"answer_model": "gpt-x"},
            "prices": {
                "gpt-6-luna": {"input": -0.10, "output": 0.50},
                "text-embedding-3-small": {"input": 0.02, "output": 0.0},
                "": {"input": 0.0, "output": 0.0},
            },
            "graph": {"default_similarity_threshold": 2.0},
        }))?;

        assert_validation_keys(
            &settings,
            &[
                "server.port",
                "ingest.max_pages",
                "models.answer_model",
                r#"prices."""#,
                r#"prices."gpt-6-luna".input"#,
                "graph.default_similarity_threshold",
            ],
        );
        Ok(())
    }

    fn assert_validation_keys(settings: &Settings, expected: &[&str]) {
        let errors = settings
            .validate()
            .expect_err("invalid settings should fail validation");
        let keys: Vec<_> = errors.iter().map(|error| error.key.as_str()).collect();
        assert_eq!(keys, expected, "{errors:?}");
        for error in errors {
            assert!(error.to_string().starts_with(&error.key));
        }
    }
}
