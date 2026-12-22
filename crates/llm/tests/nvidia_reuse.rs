//! Explicit, billable smoke test with synthetic inputs only.
use domain::{
    enums::UsageOperation,
    ids::TopicId,
    settings::{NVIDIA_EMBED, NVIDIA_RERANK},
};
use llm::{
    nvidia::Nvidia,
    timing::capture,
    traits::{CallContext, Embedder, EmbeddingRequest},
};
use std::time::Instant;

#[tokio::test]
#[ignore = "sends synthetic retrieval inputs to NVIDIA using NVIDIA_API_KEY"]
async fn repeated_retrieval_avoids_both_provider_calls() -> Result<(), Box<dyn std::error::Error>> {
    let client = Nvidia::new(Some(&std::env::var("NVIDIA_API_KEY")?))?;
    let ctx = |model: &str| CallContext {
        topic_id: Some(TopicId::new(1)),
        model: model.into(),
        operation: UsageOperation::Embed,
    };
    let data: Vec<_> = (0..24)
        .map(|n| {
            format!(
                "In trial {n} Cedar had {n} templates. Maple had {}.",
                24 - n
            )
        })
        .collect();
    let passages: Vec<_> = data.iter().map(String::as_str).collect();
    for n in [1, 2, 3] {
        let query = format!("How many templates did Maple have in trial {n}?");
        let request = EmbeddingRequest {
            context: ctx(NVIDIA_EMBED),
            dimensions: 512,
            inputs: vec![query.clone()],
        };
        let mut first = None;
        for warm in [false, true] {
            let start = Instant::now();
            let (result, trace) = capture(async {
                let vectors = client.embed_query(&request).await?;
                let ranked = client
                    .rerank(&ctx(NVIDIA_RERANK), &query, &passages)
                    .await?;
                Ok::<_, llm::traits::ModelError>((vectors.embeddings, ranked.scores))
            })
            .await;
            let micros = start.elapsed().as_micros();
            let result = result?;
            let trace = serde_json::to_value(trace)?;
            let samples = trace["samples"].as_array().ok_or("missing calls")?;
            assert_eq!(samples.len(), 2);
            for sample in samples {
                assert_eq!(sample["status"], if warm { "cache_hit" } else { "ok" });
            }
            println!("case={n} warm={warm} elapsed_us={micros}");
            if let Some(expected) = first.as_ref() {
                assert_eq!(expected, &result);
            } else {
                first = Some(result);
            }
        }
    }
    Ok(())
}
