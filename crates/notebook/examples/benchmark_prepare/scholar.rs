use super::{EvalResult, Value, align_citations, identifier, json, rewrite_markers};
use std::collections::{BTreeMap, BTreeSet};

// Conservative boundaries for the diagnostic. A sentence can have no evidence,
// even when the preceding sentence had explicit links.
fn sentence_links(output: &str, links: &[(usize, usize)]) -> Vec<Value> {
    let mut sentences = Vec::new();
    let mut remaining = links;
    let mut start = 0;
    let boundaries = output.char_indices().filter_map(|(pos, ch)| {
        let end = pos + ch.len_utf8();
        (ch == '\n'
            || (matches!(ch, '.' | '!' | '?')
                && output
                    .get(end..)
                    .is_some_and(|tail| tail.starts_with(char::is_whitespace))))
        .then_some(end)
    });
    for end in boundaries.chain(std::iter::once(output.len())) {
        let text = output.get(start..end).unwrap_or_default().trim();
        let n = remaining.partition_point(|(offset, _)| *offset < end);
        let (local, rest) = remaining.split_at(n);
        if !text.is_empty() {
            let ids = local.iter().map(|(_, id)| *id).collect::<BTreeSet<_>>();
            sentences.push(json!({"text":text,"document_indices":ids}));
        }
        remaining = rest;
        start = end;
    }
    sentences
}

fn from_app(row: &mut Value) -> EvalResult<()> {
    let mut sources = Vec::new();
    let mut markers = BTreeMap::new();
    for citation in row["citations"].as_array().ok_or("missing citations")? {
        let key = identifier(citation, "marker")?;
        let doc =
            json!({"title":identifier(citation,"title")?, "text":identifier(citation,"text")?});
        if let Some(&idx) = markers.get(key) {
            if sources.get(idx) != Some(&doc) {
                return Err(format!("conflicting sources for marker {key}").into());
            }
        } else {
            markers.insert(key, sources.len());
            sources.push(doc);
        }
    }
    let output = match identifier(row, "outcome")? {
        "not_found" => "NOT_FOUND".to_owned(),
        "answered" => rewrite_markers(identifier(row, "raw_answer")?, |key| {
            let idx = markers
                .get(key)
                .ok_or_else(|| format!("unknown citation {key}"))?;
            Ok(format!("[{idx}]"))
        })?,
        _ => return Err("failed generation cannot be graded as a Scholar-CS answer".into()),
    };
    row["input"] = json!({"question":identifier(row,"question")?, "output":output,
        "ctxs":sources, "docs":sources});
    row["system"] = json!("paper-graph");
    Ok(())
}

pub(super) fn prepare(row: &mut Value) -> EvalResult<(String, String)> {
    if row.get("input").is_none() {
        from_app(row)?;
    }
    let system = identifier(row, "system")?.to_owned();
    let id = identifier(row, "case_id")?.to_owned();
    let input = &mut row["input"];
    let docs = input["docs"]
        .as_array()
        .ok_or("missing Scholar-CS documents")?;
    if input["ctxs"] != input["docs"] {
        return Err(format!("context and document lists disagree for {id}").into());
    }
    let raw = identifier(input, "output")?;
    let output = align_citations(raw);
    let mut links = Vec::new();
    let mut resolved_links = Vec::new();
    let mut unresolved = BTreeSet::new();
    for (offset, _) in output.match_indices('[') {
        let Some((group, _)) = output.get(offset..).and_then(super::numeric_group) else {
            continue;
        };
        for token in group.split(',') {
            let index = token.trim().parse::<usize>()?;
            let resolved = docs
                .get(index)
                .and_then(|d| d["text"].as_str())
                .is_some_and(|s| !s.trim().is_empty());
            if resolved {
                resolved_links.push((offset, index));
            } else {
                unresolved.insert(index);
            }
            links.push(json!({"byte_offset":offset,"document_index":index,"resolved":resolved}));
        }
    }
    let sentences = sentence_links(&output, &resolved_links);
    input["output"] = Value::String(output);
    let object = row.as_object_mut().ok_or("invalid Scholar-CS record")?;
    object.remove("metrics");
    object.remove("decisions");
    row["citation_audit"] = json!({"links":links,"sentences":sentences,"unresolved":unresolved,
        "references_valid":unresolved.is_empty()});
    Ok((system, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grounding_uncited_sentence_has_no_implicit_support() -> EvalResult<()> {
        let sources = json!([{"text":"First"},{"text":"Second"}]);
        let mut row = json!({"system":"test","case_id":"c","input":{
            "docs":sources,"ctxs":sources,
            "output":"Value 3.5 rose. [0]\n- No evidence here. Costs fell. [1]"}});
        prepare(&mut row)?;
        let claims = &row["citation_audit"]["sentences"];
        assert_eq!(claims[0]["text"], "Value 3.5 rose [0].");
        assert_eq!(claims[1]["document_indices"], json!([]));
        assert_eq!(claims[2]["document_indices"], json!([1]));
        Ok(())
    }

    #[test]
    fn grounding_links_use_source_markers_and_drop_stale_grades() -> EvalResult<()> {
        let a = json!({"marker":"S8","title":"A","text":"Speed"});
        let b = json!({"marker":"S2","title":"B","text":"Cost"});
        let mut row = json!({"case_id":"a","question":"Compare","outcome":"answered",
            "raw_answer":"Fast. [S8] Cheap!【S2】 Both [S8, S2].",
            "citations":[a,b,a],"metrics":{"score":1},"decisions":[1]});
        prepare(&mut row)?;
        assert_eq!(row["input"]["output"], "Fast [0]. Cheap [1]! Both [0][1].");
        assert_eq!(row["input"]["docs"][1]["text"], "Cost");
        assert!(row.get("metrics").is_none() && row.get("decisions").is_none());
        assert_eq!(row["citation_audit"]["references_valid"], true);
        row["input"]["output"] = json!("Missing. [9]");
        prepare(&mut row)?;
        assert_eq!(row["citation_audit"]["unresolved"], json!([9]));
        assert_eq!(row["citation_audit"]["references_valid"], false);
        Ok(())
    }

    #[test]
    fn grounding_refusal_does_not_inherit_a_citation() -> EvalResult<()> {
        let mut row = json!({"case_id":"b","question":"Who?","outcome":"not_found",
            "raw_answer":"No answer","citations":[]});
        prepare(&mut row)?;
        assert_eq!(row["input"]["output"], "NOT_FOUND");
        assert_eq!(row["citation_audit"]["links"], json!([]));
        Ok(())
    }
}
