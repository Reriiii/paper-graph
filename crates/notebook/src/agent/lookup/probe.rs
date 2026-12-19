//! Optional live comparison on public, recorded gaps. Never execute the suggestions.
use super::*;
use crate::agent::AdaptiveMode;
use llm::nvidia::{Nvidia, SuperMode};

/// Rebuild only the first unfilled lookup after a failed quick audit.
/// Include the exact visible quotes, excluding rankings, answers and references.
fn gap(row: &Value) -> Option<Value> {
    let trace = &row["trace"];
    if trace["arm"] != "route-control" {
        return None;
    }
    let mut events = trace["decisions"].as_array()?.iter();
    let feedback = events.find(|e| e["stage"] == "quick_audit")?["feedback"].as_str()?;
    let mut evidence = events.find(|e| e["stage"] == "window")?["rows"]
        .as_array()?
        .clone();
    for item in &mut evidence {
        let fields = item.as_object_mut()?;
        for key in ["passage", "start", "end"] {
            fields.remove(key);
        }
    }
    Some(
        json!({"question":trace["question"].as_str()?, "evidence":evidence,
        "feedback":feedback,"recent_searches":[]}),
    )
}

#[test]
fn replay_separates_the_next_window_from_previous_answers() {
    let mut row = json!({"trace":{"arm":"route-control","question":"Q","decisions":[
        {"stage":"window","rows":[{"quote":"old"}]},
        {"candidate":"secret"},{"stage":"quick_audit","feedback":"gap"},
        {"stage":"window","rows":[{"id":3,"quote":"next","start":10,"end":14,"passage":2}]}
    ]},"predicted_answer":"secret"});
    assert_eq!(
        gap(&row),
        Some(json!({"question":"Q","evidence":[{"id":3,"quote":"next"}],
        "feedback":"gap","recent_searches":[]}))
    );
    row["trace"]["arm"] = json!("route-directed");
    assert!(gap(&row).is_none());
}

#[tokio::test]
#[ignore = "explicitly sends two public QASPER lookup states to NVIDIA"]
async fn public_lookup_probe() -> Result<(), Box<dyn std::error::Error>> {
    let client = Arc::new(
        Nvidia::new(Some(&std::env::var("NVIDIA_API_KEY")?))?.with_super_mode(SuperMode::Audited),
    );
    let source =
        std::fs::read_to_string("../../data/benchmarks/028-eval/route-control-43-6.jsonl")?;
    let mut tested = 0;
    for line in source.lines() {
        let row: Value = serde_json::from_str(line)?;
        let id = row["question_id"].as_str().ok_or("missing id")?;
        if !matches!(
            id,
            "4d824b49728649432371ecb08f66ba44e50569e0" | "3614c1f1435b7c1fd1f7f0041219eebf5bcff473"
        ) {
            continue;
        }
        let mut state = gap(&row).ok_or("missing gap")?;
        diagnostics::with_replay(async {
            diagnostics::annotate_gaps(&mut state, AdaptiveMode::Witness)
        })
        .await;
        for (label, policy) in [
            ("worker", LookupPolicy::Lightning),
            ("shadow", LookupPolicy::Shadow(client.clone())),
            ("directed", LookupPolicy::Directed(client.clone())),
        ] {
            let options = AgentOptions {
                deadline: Instant::now() + Duration::from_secs(120),
                progress: |_| {},
                reviewer: None,
                decision_reviewer: None,
                lookup: None,
                adaptive: AdaptiveMode::Witness,
            };
            let call = policy.propose(TopicId::new(1), client.as_ref(), &state, &options);
            let ((step, timing), events) =
                diagnostics::with_replay(diagnostics::capture(llm::timing::capture(call))).await;
            let proposal = step.map(|s| (s.action, s.value));
            println!(
                "{}",
                json!({"id":id,"arm":label,"proposal":proposal,"events":events,"timing":timing})
            );
        }
        tested += 1;
    }
    assert_eq!(tested, 2);
    Ok(())
}
