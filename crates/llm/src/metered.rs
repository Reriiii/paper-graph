//! Cost estimation and monthly budget checks for paid model calls.

use std::sync::atomic::{AtomicU64, Ordering};
use std::{collections::BTreeMap, sync::Arc};

use domain::{
    enums::UsageOperation,
    ids::TopicId,
    settings::{ASK_MODELS, Price, Settings},
};
use futures::{
    StreamExt, TryFutureExt,
    future::BoxFuture,
    stream::{self, BoxStream},
};

use crate::traits::{
    CallContext, Embedder, EmbeddingRequest, EmbeddingResponse, GenerationRequest, JsonResponse,
    JsonSchema, LanguageModel, ModelError, ModelInfo, TextEvent, Usage,
};

const TOKENS_PER_MILLION: f64 = 1_000_000.0;

/// Accounting data for one completed call.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageEntry {
    /// Operation charged for the call.
    pub operation: UsageOperation,
    /// Topic charged for the call, when applicable.
    pub topic_id: Option<TopicId>,
    /// Model selected in the request, used to price and group recorded usage.
    pub model: String,
    /// Number of input tokens reported by the provider.
    pub input_tokens: u32,
    /// Number of output tokens reported by the provider.
    pub output_tokens: u32,
    /// Estimated cost at the configured rates, in USD.
    pub estimated_cost_usd: f64,
}

/// Persists usage and determines which records count toward the current month.
pub trait UsageSink: Send + Sync {
    /// Write one completed call's usage.
    ///
    /// # Errors
    /// Returns a [`ModelError`] if the entry cannot be persisted.
    fn record(&self, entry: UsageEntry) -> BoxFuture<'_, Result<(), ModelError>>;

    /// Return the total recorded cost for the current month, in USD.
    ///
    /// # Errors
    /// Returns a [`ModelError`] if the total cannot be determined.
    fn month_spend_usd(&self) -> BoxFuture<'_, Result<f64, ModelError>>;
}

/// Token prices and the shared spending limit for all paid operations.
#[derive(Debug, Clone)]
pub struct Pricing {
    prices: BTreeMap<String, Price>,
    monthly_limit_usd: Arc<AtomicU64>,
}

impl From<&Settings> for Pricing {
    fn from(settings: &Settings) -> Self {
        let mut prices = settings.prices.clone();
        // Catalog trials have no invoice data. Explicit per-model prices take precedence.
        if settings.models.is_nvidia() {
            use domain::settings::{ChatEmbedding, ChatModel, ChatReranker};
            for id in ChatModel::CHOICES
                .into_iter()
                .map(ChatModel::id)
                .chain(ChatEmbedding::CHOICES.map(ChatEmbedding::id))
                .chain(
                    ChatReranker::CHOICES
                        .into_iter()
                        .filter_map(ChatReranker::id),
                )
            {
                if id == ChatModel::Gemini.id() {
                    prices.entry(id.into()).or_insert(Price {
                        input: 0.30,
                        output: 2.50,
                    });
                    continue;
                }
                if id == ChatModel::Groq.id() || id == ChatModel::OpenRouter.id() {
                    prices.entry(id.into()).or_insert(Price {
                        input: 0.15,
                        output: 0.60,
                    });
                    continue;
                }
                prices.entry(id.into()).or_insert(Price {
                    input: 0.0,
                    output: 0.0,
                });
            }
        }
        for model in ASK_MODELS {
            prices.entry(model.id.to_owned()).or_insert(model.price);
        }
        // All inference operations require a price entry before invoking the transport.
        if settings.models.free_only {
            prices.retain(|id, _| settings.models.is_nvidia() && domain::settings::free_route(id));
            for price in prices.values_mut() {
                *price = Price {
                    input: 0.0,
                    output: 0.0,
                };
            }
        }
        Self {
            prices,
            monthly_limit_usd: Arc::new(AtomicU64::new(
                settings.budget.monthly_limit_usd.to_bits(),
            )),
        }
    }
}

impl Pricing {
    /// Apply the validated limit to subsequent calls through all clones.
    pub fn set_budget(&self, settings: &Settings) {
        self.monthly_limit_usd.store(
            settings.budget.monthly_limit_usd.to_bits(),
            Ordering::Relaxed,
        );
    }
    /// Estimate a completed call's cost in USD using the reported model's rates.
    ///
    /// # Errors
    /// Returns [`ModelError::UnknownModel`] if the model has no configured price.
    pub fn cost(&self, usage: &Usage) -> Result<f64, ModelError> {
        self.cost_for_model(&usage.model, usage)
    }

    fn cost_for_model(&self, model: &str, usage: &Usage) -> Result<f64, ModelError> {
        let price = self.price(model)?;
        let input_cost = f64::from(usage.input_tokens) / TOKENS_PER_MILLION * price.input;
        let output_cost = f64::from(usage.output_tokens) / TOKENS_PER_MILLION * price.output;
        Ok(input_cost + output_cost)
    }

    fn price(&self, model: &str) -> Result<&Price, ModelError> {
        self.prices
            .get(model)
            .ok_or_else(|| ModelError::UnknownModel {
                model: model.to_owned(),
            })
    }
}

/// Wraps a language model or embedder with usage tracking and a budget check.
///
/// Paid calls check recorded spend before starting. Calls already in flight can
/// finish and add to that total. Streaming usage is available only on completion,
/// so a stream that fails or is dropped before then has no usage entry.
/// Usage is priced and grouped by the configured model. If pricing or a usage
/// write fails after the provider succeeds, the failure is logged and the
/// successful provider result is delivered.
pub struct Metered<M> {
    inner: M,
    sink: Arc<dyn UsageSink>,
    pricing: Pricing,
}

impl<M> Metered<M> {
    /// Wrap a provider with a usage sink and the active pricing snapshot.
    #[must_use]
    pub fn new(inner: M, sink: Arc<dyn UsageSink>, pricing: Pricing) -> Self {
        Self {
            inner,
            sink,
            pricing,
        }
    }

    async fn check_paid_call(&self, context: &CallContext) -> Result<(), ModelError> {
        let limit_usd = f64::from_bits(self.pricing.monthly_limit_usd.load(Ordering::Relaxed));
        if limit_usd > 0.0 && self.sink.month_spend_usd().await? >= limit_usd {
            return Err(ModelError::BudgetExceeded { limit_usd });
        }
        self.pricing.price(&context.model)?;
        Ok(())
    }

    async fn record_usage(&self, context: &CallContext, usage: &Usage) {
        let operation = context.operation;
        let estimated_cost_usd = match self.pricing.cost_for_model(&context.model, usage) {
            Ok(cost) => cost,
            Err(error) => {
                tracing::warn!(operation = operation.as_str(), %error, "Could not estimate model usage cost");
                return;
            }
        };
        let entry = UsageEntry {
            operation,
            topic_id: context.topic_id,
            model: context.model.clone(),
            input_tokens: usage.input_tokens,
            output_tokens: usage.output_tokens,
            estimated_cost_usd,
        };
        if let Err(error) = self.sink.record(entry).await {
            tracing::warn!(operation = operation.as_str(), %error, "Could not record model usage");
        }
    }
}

impl<M: LanguageModel> LanguageModel for Metered<M> {
    fn inspect_image<'a>(
        &'a self,
        context: CallContext,
        image: &'a str,
        question: &'a str,
        verify: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(String, Usage), ModelError>> {
        Box::pin(async move {
            self.check_paid_call(&context).await?;
            let result = self
                .inner
                .inspect_image(context.clone(), image, question, verify)
                .await?;
            self.record_usage(&context, &result.1).await;
            Ok(result)
        })
    }

    fn fits_prompt<'a>(&'a self, request: &'a GenerationRequest) -> BoxFuture<'a, bool> {
        self.inner.fits_prompt(request)
    }

    fn stream_text(
        &self,
        request: GenerationRequest,
    ) -> BoxStream<'_, Result<TextEvent, ModelError>> {
        async move {
            self.check_paid_call(&request.context).await?;
            let context = request.context.clone();
            let stream = self.inner.stream_text(request);
            Ok(stream::unfold(
                (stream, context),
                move |(mut stream, context)| async move {
                    let event = stream.next().await?;
                    let usage = match &event {
                        Ok(TextEvent::Completed(usage)) => Some(usage),
                        Err(e) => e.usage(),
                        _ => None,
                    };
                    if let Some(usage) = usage {
                        self.record_usage(&context, usage).await;
                    }
                    Some((event, (stream, context)))
                },
            ))
        }
        .try_flatten_stream()
        .boxed()
    }

    fn generate_json(
        &self,
        request: GenerationRequest,
        schema: JsonSchema,
    ) -> BoxFuture<'_, Result<JsonResponse, ModelError>> {
        Box::pin(async move {
            self.check_paid_call(&request.context).await?;
            let context = request.context.clone();
            let role = match schema.name.as_str() {
                "decision" => "reader",
                "review" => "reviewer",
                "synthesis" => "synthesis",
                "support" => "final_review",
                _ => "other",
            };
            tracing::debug!(
                role,
                messages = request.input.len(),
                text_bytes = request
                    .input
                    .iter()
                    .map(|m| match m {
                        crate::traits::InputMessage::User(t)
                        | crate::traits::InputMessage::Assistant(t) => t.len(),
                    })
                    .sum::<usize>(),
                "structured text request"
            );
            let started = std::time::Instant::now();
            let result = self.inner.generate_json(request, schema).await;
            let usage = match &result {
                Ok(response) => Some(&response.usage),
                Err(e) => e.usage(),
            };
            tracing::debug!(
                role,
                elapsed_ms = started.elapsed().as_millis() as u64,
                input_tokens = usage.map(|u| u.input_tokens),
                output_tokens = usage.map(|u| u.output_tokens),
                outcome = match &result {
                    Ok(_) => "completed",
                    Err(ModelError::OutputLimit { .. }) => "output_limit",
                    Err(ModelError::InvalidOutput { .. }) => "invalid_output",
                    Err(_) => "error",
                },
                "structured generation"
            );
            if let Some(usage) = usage {
                self.record_usage(&context, usage).await;
            }
            result
        })
    }

    fn list_models(&self) -> BoxFuture<'_, Result<Vec<ModelInfo>, ModelError>> {
        self.inner.list_models()
    }
}

impl<M: Embedder> Embedder for Metered<M> {
    fn embed_query<'a>(
        &'a self,
        request: &'a EmbeddingRequest,
    ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
        Box::pin(async move {
            self.check_paid_call(&request.context).await?;
            let response = self.inner.embed_query(request).await?;
            self.record_usage(&request.context, &response.usage).await;
            Ok(response)
        })
    }

    fn rerank<'a>(
        &'a self,
        ctx: &'a CallContext,
        query: &'a str,
        passages: &'a [&'a str],
    ) -> BoxFuture<'a, Result<crate::traits::Rankings, ModelError>> {
        Box::pin(async move {
            self.check_paid_call(ctx).await?;
            let result = self.inner.rerank(ctx, query, passages).await?;
            self.record_usage(ctx, &result.usage).await;
            Ok(result)
        })
    }
    fn embed<'a>(
        &'a self,
        request: &'a EmbeddingRequest,
    ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
        Box::pin(async move {
            self.check_paid_call(&request.context).await?;
            let response = self.inner.embed(request).await?;
            self.record_usage(&request.context, &response.usage).await;
            Ok(response)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    };

    use domain::settings::BudgetSettings;
    use futures::{FutureExt, TryStreamExt, future::ready};
    use serde_json::json;

    use super::*;
    use crate::{
        stub::{HashEmbedder, StubLanguageModel},
        traits::InputMessage,
    };

    const CHAT: &str = "test-chat";
    const EMBEDDING: &str = "test-embed";
    const SNAPSHOT_SUFFIX: &str = "-2026-08-01";
    const TOPIC: TopicId = TopicId::new(7);
    const LIMIT: f64 = 10.0;

    struct WithSnapshotId<M>(M);

    impl<M: LanguageModel> LanguageModel for WithSnapshotId<M> {
        fn stream_text(
            &self,
            request: GenerationRequest,
        ) -> BoxStream<'_, Result<TextEvent, ModelError>> {
            self.0
                .stream_text(request)
                .map_ok(|mut event| {
                    if let TextEvent::Completed(usage) = &mut event {
                        usage.model.push_str(SNAPSHOT_SUFFIX);
                    }
                    event
                })
                .boxed()
        }

        fn generate_json(
            &self,
            request: GenerationRequest,
            schema: JsonSchema,
        ) -> BoxFuture<'_, Result<JsonResponse, ModelError>> {
            self.0
                .generate_json(request, schema)
                .map_ok(|mut response| {
                    response.usage.model.push_str(SNAPSHOT_SUFFIX);
                    response
                })
                .boxed()
        }

        fn list_models(&self) -> BoxFuture<'_, Result<Vec<ModelInfo>, ModelError>> {
            self.0.list_models()
        }
    }

    impl<M: Embedder> Embedder for WithSnapshotId<M> {
        fn embed<'a>(
            &'a self,
            request: &'a EmbeddingRequest,
        ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
            self.0
                .embed(request)
                .map_ok(|mut response| {
                    response.usage.model.push_str(SNAPSHOT_SUFFIX);
                    response
                })
                .boxed()
        }
    }

    struct MemorySink {
        starting_spend: Result<f64, ModelError>,
        reads: AtomicUsize,
        writes: AtomicUsize,
        entries: Mutex<Vec<UsageEntry>>,
        fail_writes: bool,
    }

    impl MemorySink {
        fn new(starting_spend: f64) -> Self {
            Self {
                starting_spend: Ok(starting_spend),
                reads: AtomicUsize::default(),
                writes: AtomicUsize::default(),
                entries: Mutex::default(),
                fail_writes: false,
            }
        }
    }

    impl UsageSink for MemorySink {
        fn record(&self, entry: UsageEntry) -> BoxFuture<'_, Result<(), ModelError>> {
            Box::pin(async move {
                self.writes.fetch_add(1, Ordering::Relaxed);
                tokio::task::yield_now().await;
                if self.fail_writes {
                    return Err(ModelError::Timeout);
                }
                self.entries.lock().unwrap().push(entry);
                Ok(())
            })
        }

        fn month_spend_usd(&self) -> BoxFuture<'_, Result<f64, ModelError>> {
            self.reads.fetch_add(1, Ordering::Relaxed);
            Box::pin(ready(self.starting_spend.clone().map(|starting_spend| {
                starting_spend
                    + self
                        .entries
                        .lock()
                        .unwrap()
                        .iter()
                        .map(|entry| entry.estimated_cost_usd)
                        .sum::<f64>()
            })))
        }
    }

    fn pricing(monthly_limit_usd: f64) -> Pricing {
        Pricing::from(&Settings {
            prices: BTreeMap::from([
                (
                    CHAT.into(),
                    Price {
                        input: 2.0,
                        output: 8.0,
                    },
                ),
                (
                    EMBEDDING.into(),
                    Price {
                        input: 0.5,
                        output: 0.0,
                    },
                ),
            ]),
            budget: BudgetSettings { monthly_limit_usd },
            ..Settings::default()
        })
    }

    fn generation_request(operation: UsageOperation) -> GenerationRequest {
        GenerationRequest {
            context: CallContext {
                model: CHAT.into(),
                operation,
                topic_id: Some(TOPIC),
            },
            instructions: "Return JSON".into(),
            input: vec![InputMessage::User("a b c".into())],
        }
    }

    fn schema() -> JsonSchema {
        JsonSchema {
            name: "test".into(),
            schema: json!({"type": "object"}),
            strict: true,
        }
    }

    fn embedding_request() -> EmbeddingRequest {
        EmbeddingRequest {
            context: CallContext {
                model: EMBEDDING.into(),
                operation: UsageOperation::Embed,
                topic_id: None,
            },
            inputs: vec!["one two".into(), "three".into()],
            dimensions: 512,
        }
    }

    #[tokio::test]
    async fn rejected_generation_counts_once_without_publishing_content() {
        let limit = ModelError::OutputLimit {
            usage: Some(usage(CHAT, 80, 512)),
        };
        let invalid = ModelError::InvalidOutput {
            usage: usage(CHAT, 60, 20),
        };
        let sink = Arc::new(MemorySink::new(0.0));
        let model = Metered::new(
            StubLanguageModel::new()
                .with_error(limit.clone())
                .with_error(invalid.clone()),
            sink.clone(),
            pricing(LIMIT),
        );
        let request = generation_request(UsageOperation::Answer);
        assert_eq!(
            model.generate_json(request.clone(), schema()).await,
            Err(limit)
        );
        assert_eq!(
            model.stream_text(request).try_collect::<Vec<_>>().await,
            Err(invalid)
        );
        let entries = sink.entries.lock().unwrap();
        assert_eq!(
            entries
                .iter()
                .map(|e| (e.input_tokens, e.output_tokens))
                .collect::<Vec<_>>(),
            [(80, 512), (60, 20)]
        );
    }

    fn usage(model: &str, input_tokens: u32, output_tokens: u32) -> Usage {
        Usage {
            model: model.into(),
            input_tokens,
            output_tokens,
        }
    }

    fn assert_cost(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-12, "{actual} != {expected}");
    }

    fn assert_entry(sink: &MemorySink, context: &CallContext, usage: &Usage, expected_cost: f64) {
        let entries = sink.entries.lock().unwrap();
        let [entry] = entries.as_slice() else {
            panic!("expected one usage entry, got {entries:?}");
        };
        assert_eq!(entry.operation, context.operation);
        assert_eq!(entry.topic_id, context.topic_id);
        assert_eq!(entry.model, context.model);
        assert_eq!(entry.input_tokens, usage.input_tokens);
        assert_eq!(entry.output_tokens, usage.output_tokens);
        assert_cost(entry.estimated_cost_usd, expected_cost);
    }

    #[test]
    fn nvidia_picker_prices_both_models_and_preserves_overrides() -> Result<(), ModelError> {
        use domain::settings::{ModelProvider, NVIDIA_CHAT, NVIDIA_SUPER, NvidiaModel};
        let mut settings = Settings::default();
        settings.models.provider = ModelProvider::Nvidia;
        settings.models.nvidia_model = NvidiaModel::Super;
        let trial = Pricing::from(&settings);
        assert_cost(trial.cost(&usage(NVIDIA_CHAT, 1, 1))?, 0.);
        settings.prices.insert(
            NVIDIA_CHAT.into(),
            Price {
                input: 2.,
                output: 6.,
            },
        );
        let priced = Pricing::from(&settings);
        assert_cost(priced.cost(&usage(NVIDIA_CHAT, 500_000, 500_000))?, 4.);
        assert_cost(priced.cost(&usage(NVIDIA_SUPER, 1, 1))?, 0.);
        assert_cost(priced.cost(&usage(domain::settings::BGE_M3, 1, 0))?, 0.);
        assert_cost(
            priced.cost(&usage(domain::settings::COHERE_RERANK, 1, 0))?,
            0.,
        );
        Ok(())
    }

    #[test]
    fn estimates_cost_at_per_million_rates() -> Result<(), ModelError> {
        let pricing = pricing(LIMIT);
        assert_cost(pricing.cost(&usage(CHAT, 750_000, 250_000))?, 3.5);
        assert_cost(pricing.cost(&usage(EMBEDDING, 500_000, 10_000))?, 0.25);
        Ok(())
    }

    #[tokio::test]
    async fn free_only_rejects_paid_routes_before_transport()
    -> Result<(), Box<dyn std::error::Error>> {
        use domain::settings::{BGE_M3, COHERE_RERANK, ChatModel, KAGGLE_EMBED, NVIDIA_SUPER};
        let settings: Settings = serde_json::from_value(json!({
            "models":{"provider":"nvidia","free_only":true},
            "budget":{"monthly_limit_usd":0.0}
        }))?;
        let pricing = Pricing::from(&settings);
        let model = Metered::new(
            StubLanguageModel::new().with_json(json!({"ok":true})),
            Arc::new(MemorySink::new(0.0)),
            pricing,
        );
        let mut req = generation_request(UsageOperation::Answer);
        for id in [
            ChatModel::OpenRouter.id(),
            ChatModel::Kaggle.id(),
            BGE_M3,
            COHERE_RERANK,
            KAGGLE_EMBED,
            "gpt-6-luna",
        ] {
            req.context.model = id.into();
            assert!(
                model.generate_json(req.clone(), schema()).await.is_err(),
                "{id}"
            );
        }
        assert!(model.inner.requests().is_empty());
        req.context.model = NVIDIA_SUPER.into();
        model.generate_json(req, schema()).await?;
        Ok(())
    }

    #[tokio::test]
    async fn unknown_price_refuses_call_without_contacting_provider() {
        let pricing = pricing(0.0);
        let error = ModelError::UnknownModel {
            model: "unpriced".into(),
        };
        assert_eq!(pricing.cost(&usage("unpriced", 1, 1)), Err(error.clone()));

        let sink = Arc::new(MemorySink::new(0.0));
        let model = Metered::new(StubLanguageModel::new(), sink.clone(), pricing);
        let mut request = generation_request(UsageOperation::Analysis);
        request.context.model = "unpriced".into();
        assert_eq!(model.generate_json(request, schema()).await, Err(error));
        assert!(model.inner.requests().is_empty());
        assert_eq!(sink.writes.load(Ordering::Relaxed), 0);
    }

    #[tokio::test]
    async fn json_records_usage_and_new_spend_blocks_next_call() -> Result<(), ModelError> {
        let value = json!({"ok": true});
        let stub = StubLanguageModel::new().with_json(value.clone());
        let sink = Arc::new(MemorySink::new(LIMIT - 0.000_001));
        let model = Metered::new(WithSnapshotId(stub), sink.clone(), pricing(LIMIT));
        let request = generation_request(UsageOperation::Analysis);
        let result = model.generate_json(request.clone(), schema()).await?;
        assert_eq!(result.value, value);
        assert_eq!(result.usage, usage("test-chat-2026-08-01", 5, 1));
        assert_entry(&sink, &request.context, &result.usage, 0.000_018);

        assert_eq!(
            model.generate_json(request, schema()).await,
            Err(ModelError::BudgetExceeded { limit_usd: LIMIT })
        );
        assert_eq!(model.inner.0.requests().len(), 1);
        assert_eq!(sink.writes.load(Ordering::Relaxed), 1);
        Ok(())
    }

    #[tokio::test]
    async fn at_or_over_budget_refuses_all_paid_calls() {
        for spend in [LIMIT, LIMIT + 1.0] {
            let sink = Arc::new(MemorySink::new(spend));
            let pricing = pricing(LIMIT);
            let model = Metered::new(StubLanguageModel::new(), sink.clone(), pricing.clone());
            let embedder = Metered::new(HashEmbedder, sink.clone(), pricing);
            let error = ModelError::BudgetExceeded { limit_usd: LIMIT };
            let request = generation_request(UsageOperation::Answer);
            assert_eq!(
                model.generate_json(request.clone(), schema()).await,
                Err(error.clone())
            );
            assert_eq!(
                model.stream_text(request).collect::<Vec<_>>().await,
                [Err(error.clone())]
            );

            let mut request = embedding_request();
            request.dimensions = 0; // The inner embedder would return InvalidResponse.
            assert_eq!(embedder.embed(&request).await, Err(error));
            assert!(model.inner.requests().is_empty());
            assert_eq!(sink.reads.load(Ordering::Relaxed), 3);
            assert_eq!(sink.writes.load(Ordering::Relaxed), 0);
        }
    }

    #[tokio::test]
    async fn unlimited_budget_skips_spend_lookup_and_records_embeddings() -> Result<(), ModelError>
    {
        let sink = Arc::new(MemorySink::new(LIMIT + 1.0));
        let embedder = Metered::new(WithSnapshotId(HashEmbedder), sink.clone(), pricing(0.0));
        let request = embedding_request();
        let response = embedder.embed(&request).await?;
        crate::traits::check_embeddings(&request, &response)?;
        assert_eq!(response.usage, usage("test-embed-2026-08-01", 3, 0));
        assert_entry(&sink, &request.context, &response.usage, 0.000_001_5);
        assert_eq!(sink.reads.load(Ordering::Relaxed), 0);
        Ok(())
    }

    #[tokio::test]
    async fn spend_lookup_failure_prevents_paid_calls() {
        let sink = Arc::new(MemorySink {
            starting_spend: Err(ModelError::Timeout),
            ..MemorySink::new(0.0)
        });
        let model = Metered::new(StubLanguageModel::new(), sink.clone(), pricing(LIMIT));
        let request = generation_request(UsageOperation::Analysis);
        assert_eq!(
            model.generate_json(request, schema()).await,
            Err(ModelError::Timeout)
        );
        assert!(model.inner.requests().is_empty());
        assert_eq!(sink.writes.load(Ordering::Relaxed), 0);
    }

    #[tokio::test]
    async fn stream_preserves_deltas_and_awaits_one_write_before_completion() {
        let stub = StubLanguageModel::new().with_stream(["first ", "second"]);
        let sink = Arc::new(MemorySink::new(0.0));
        let model = Metered::new(WithSnapshotId(stub), sink.clone(), pricing(LIMIT));
        let request = generation_request(UsageOperation::Answer);
        let mut stream = model.stream_text(request.clone());
        for delta in ["first ", "second"] {
            assert_eq!(
                stream.next().await,
                Some(Ok(TextEvent::Delta(delta.into())))
            );
            assert_eq!(sink.writes.load(Ordering::Relaxed), 0);
        }

        assert!(stream.next().now_or_never().is_none());
        assert_eq!(sink.writes.load(Ordering::Relaxed), 1);
        assert!(sink.entries.lock().unwrap().is_empty());
        let usage = usage("test-chat-2026-08-01", 5, 2);
        assert_eq!(
            stream.next().await,
            Some(Ok(TextEvent::Completed(usage.clone())))
        );
        assert_entry(&sink, &request.context, &usage, 0.000_026);
        assert!(stream.next().await.is_none());
        assert_eq!(sink.writes.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn failed_or_dropped_streams_do_not_write_usage() {
        let stub = StubLanguageModel::new()
            .with_error(ModelError::Timeout)
            .with_stream(["partial"]);
        let sink = Arc::new(MemorySink::new(0.0));
        let model = Metered::new(stub, sink.clone(), pricing(LIMIT));
        let request = generation_request(UsageOperation::Answer);
        let errors = model.stream_text(request.clone()).collect::<Vec<_>>().await;
        assert_eq!(errors, [Err(ModelError::Timeout)]);

        let mut stream = model.stream_text(request);
        assert_eq!(
            stream.next().await,
            Some(Ok(TextEvent::Delta("partial".into())))
        );
        drop(stream);
        assert_eq!(sink.writes.load(Ordering::Relaxed), 0);
    }

    #[tokio::test]
    async fn write_failures_preserve_successful_results() -> Result<(), ModelError> {
        let value = json!({"ok": true});
        let stub = StubLanguageModel::new()
            .with_json(value.clone())
            .with_stream(["answer"]);
        let sink = Arc::new(MemorySink {
            fail_writes: true,
            ..MemorySink::new(0.0)
        });
        let pricing = pricing(LIMIT);
        let model = Metered::new(stub, sink.clone(), pricing.clone());
        let embedder = Metered::new(HashEmbedder, sink.clone(), pricing);
        let request = generation_request(UsageOperation::Answer);

        assert_eq!(
            model.generate_json(request.clone(), schema()).await?.value,
            value
        );
        assert_eq!(
            model.stream_text(request).try_collect::<Vec<_>>().await?,
            [
                TextEvent::Delta("answer".into()),
                TextEvent::Completed(usage(CHAT, 5, 1))
            ]
        );
        assert_eq!(
            embedder.embed(&embedding_request()).await?.usage,
            usage(EMBEDDING, 3, 0)
        );
        assert_eq!(sink.writes.load(Ordering::Relaxed), 3);
        assert!(sink.entries.lock().unwrap().is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn listing_models_through_trait_object_is_free() -> Result<(), ModelError> {
        let stub = StubLanguageModel::new().with_models([CHAT]);
        let sink = Arc::new(MemorySink::new(LIMIT));
        let model: Arc<dyn LanguageModel> =
            Arc::new(Metered::new(stub, sink.clone(), pricing(LIMIT)));

        assert_eq!(model.list_models().await?, [ModelInfo { id: CHAT.into() }]);
        assert_eq!(sink.reads.load(Ordering::Relaxed), 0);
        assert_eq!(sink.writes.load(Ordering::Relaxed), 0);
        Ok(())
    }
}
