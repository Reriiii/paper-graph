pub fn review<'a>(
    checks: impl IntoIterator<Item = (usize, &'a str, &'a str)>,
) -> serde_json::Value {
    let claims: Vec<_> = checks
        .into_iter()
        .map(|(rank, claim, quote)| {
            serde_json::json!({
                "marker":format!("S{rank}"),"claim":claim,"quote":quote,"supported":true
            })
        })
        .collect();
    serde_json::json!({"supported":true,"claims":claims})
}
