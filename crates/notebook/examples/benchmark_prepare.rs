//! Prepare immutable scoring copies from saved application or provider responses.

#[path = "benchmark_prepare/mmlong.rs"]
mod mmlong;
#[path = "benchmark_prepare/qasper.rs"]
mod qasper;
#[path = "benchmark_prepare/scholar.rs"]
mod scholar;

use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
};

type EvalResult<T> = Result<T, Box<dyn Error>>;
const PROTOCOL: &str = "paper-graph-eval-v1";

fn main() -> EvalResult<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [mode, input, output, rest @ ..] = args.as_slice() else {
        return Err(
            "usage: benchmark_prepare <qasper|scholar|scholar-audit|mmlong> INPUT OUTPUT [MANIFEST]".into(),
        );
    };
    let manifest = match rest {
        [] => None,
        [path] => Some(serde_json::from_str::<Value>(
            read(Path::new(path))?.trim_start_matches('\u{feff}'),
        )?),
        _ => return Err("expected one reference manifest".into()),
    };
    let input = read(Path::new(input))?;
    let rows = input
        .trim_start_matches('\u{feff}')
        .lines()
        .enumerate()
        .map(|(i, line)| serde_json::from_str(line).map_err(|e| format!("line {}: {e}", i + 1)))
        .collect::<Result<Vec<Value>, _>>()?;
    let mode = mode.to_str().ok_or("expected ASCII mode")?;
    let rows = if mode == "mmlong" {
        mmlong::prepare(rows, manifest.as_ref().ok_or("expected samples.json")?)?
    } else {
        prepare(mode, rows, manifest.as_ref())?
    };
    // Validate the entire batch before creating a file. A failed write must not
    // leave a truncated batch looking like a completed export.
    let path = Path::new(output);
    let file = File::create_new(path)?;
    let count = rows.len();
    if let Err(error) = write_rows(file, rows, manifest.is_some()) {
        fs::remove_file(path)?;
        return Err(error);
    }
    println!("Prepared {count} rows using {PROTOCOL}.");
    Ok(())
}

fn read(path: &Path) -> EvalResult<String> {
    Ok(fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?)
}

fn write_rows(file: File, rows: Vec<Value>, checked: bool) -> EvalResult<()> {
    let mut writer = BufWriter::new(file);
    for mut row in rows {
        row["evaluation_protocol"] = json!(PROTOCOL);
        row["cohort_checked"] = json!(checked);
        serde_json::to_writer(&mut writer, &row)?;
        writer.write_all(b"\n")?;
    }
    writer.flush()?;
    Ok(())
}

fn identifier<'a>(row: &'a Value, key: &str) -> EvalResult<&'a str> {
    row.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("missing or empty {key}").into())
}

fn expected_ids<'a>(mode: &str, manifest: &'a Value) -> EvalResult<BTreeSet<&'a str>> {
    let mut ids = BTreeSet::new();
    let (key, groups) = match mode {
        "qasper" => (
            "question_id",
            manifest
                .as_object()
                .ok_or("invalid QASPER gold")?
                .values()
                .map(|paper| &paper["qas"])
                .collect::<Vec<_>>(),
        ),
        "scholar" | "scholar-audit" => ("case_id", vec![manifest]),
        _ => return Err("unknown benchmark".into()),
    };
    for group in groups {
        for question in group.as_array().ok_or("expected an array of questions")? {
            let id = identifier(question, key)?;
            if !ids.insert(id) {
                return Err(format!("duplicate manifest ID {id}").into());
            }
        }
    }
    if ids.is_empty() {
        return Err("empty manifest".into());
    }
    Ok(ids)
}

fn prepare(mode: &str, mut rows: Vec<Value>, manifest: Option<&Value>) -> EvalResult<Vec<Value>> {
    if rows.is_empty() {
        return Err("no predictions".into());
    }
    let mut systems = BTreeMap::<String, BTreeSet<String>>::new();
    for row in &mut rows {
        if !row.is_object() {
            return Err("expected a prediction object".into());
        }
        let (system, id) = match mode {
            "qasper" => ("qasper".into(), qasper::prepare(row)?),
            "scholar" | "scholar-audit" => scholar::prepare(row)?,
            _ => return Err("unknown benchmark".into()),
        };
        if !systems
            .entry(system.clone())
            .or_default()
            .insert(id.clone())
        {
            return Err(format!("duplicate {system} prediction for {id}").into());
        }
    }
    if let Some(manifest) = manifest {
        let expected = expected_ids(mode, manifest)?;
        for (system, seen) in systems {
            let ids = seen.iter().map(String::as_str).collect::<BTreeSet<_>>();
            if expected != ids {
                return Err(format!(
                    "{system} cohort mismatch, first missing {:?}, first unexpected {:?}",
                    expected.difference(&ids).next(),
                    ids.difference(&expected).next()
                )
                .into());
            }
        }
    } else {
        eprintln!("No manifest. Cohort coverage unchecked.");
    }
    if matches!(mode, "scholar" | "scholar-audit") {
        let invalid = rows
            .iter()
            .filter(|row| row["citation_audit"]["references_valid"] == false)
            .count();
        if invalid > 0 {
            if mode == "scholar" {
                return Err(format!(
                    "{invalid} rows have unresolved references. Use scholar-audit to inspect them."
                )
                .into());
            }
            eprintln!(
                "WARNING: {invalid} rows have unresolved references. Do not grade this comparison."
            );
        }
    }
    Ok(rows)
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

// Only named source markers may be removed. Numeric brackets may be an answer.
fn rewrite_markers(
    mut input: &str,
    mut render: impl FnMut(&str) -> EvalResult<String>,
) -> EvalResult<String> {
    let mut output = String::with_capacity(input.len());
    while let Some(start) = input.find(['[', '【']) {
        let (before, rest) = input.split_at(start);
        output.push_str(before);
        let (open, close) = if rest.starts_with('[') {
            ('[', ']')
        } else {
            ('【', '】')
        };
        let after = rest.strip_prefix(open).unwrap_or_default();
        if let Some((group, tail)) = after.split_once(close)
            && !tail.starts_with('(')
            && group
                .split(',')
                .all(|id| id.trim().strip_prefix('S').is_some_and(digits))
        {
            for marker in group.split(',') {
                output.push_str(&render(marker.trim())?);
            }
            input = tail;
        } else {
            output.push(open);
            input = after;
        }
    }
    output.push_str(input);
    Ok(output)
}

fn direct_boolean(text: &str) -> Option<&'static str> {
    let text = qasper::unprefix(text);
    let lead = text.strip_prefix("**").unwrap_or(text);
    for (word, output) in [("yes", "Yes"), ("no", "No")] {
        let Some(prefix) = lead.get(..word.len()) else {
            continue;
        };
        let rest = lead.get(word.len()..)?;
        if prefix.eq_ignore_ascii_case(word)
            && (rest.is_empty()
                || rest.starts_with(['.', ',', '!', ';', ':', '–', '—'])
                || (lead != text
                    && rest.strip_prefix("**").is_some_and(|tail| {
                        tail.is_empty()
                            || tail.starts_with(char::is_whitespace)
                            || tail.starts_with(['.', ',', '!', ';', ':'])
                    })))
        {
            return Some(output);
        }
    }
    None
}

fn numeric_group(input: &str) -> Option<(&str, &str)> {
    let (group, rest) = input.strip_prefix('[')?.split_once(']')?;
    (!rest.starts_with('(') && group.split(',').all(|s| digits(s.trim()))).then_some((group, rest))
}

fn align_citations(mut input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    while let Some(index) = input.find(['.', '!', '?', '[']) {
        let Some((before, after)) = input.split_at_checked(index) else {
            break;
        };
        let Some((punctuation, remainder)) = after.split_at_checked(1) else {
            break;
        };
        output.push_str(before);
        if punctuation == "[" {
            if let Some((group, rest)) = numeric_group(after) {
                output.push('[');
                output.push_str(
                    &group
                        .split(',')
                        .map(str::trim)
                        .collect::<Vec<_>>()
                        .join("] ["),
                );
                output.push(']');
                input = rest;
            } else {
                output.push('[');
                input = remainder;
            }
            continue;
        }
        let mut tail = remainder.trim_start_matches([' ', '\t']);
        let mut markers = Vec::new();
        while let Some((group, rest)) = numeric_group(tail) {
            markers.extend(group.split(',').map(str::trim));
            tail = rest.trim_start_matches([' ', '\t']);
            input = rest;
        }
        if markers.is_empty() {
            output.push_str(punctuation);
            input = remainder;
        } else {
            for marker in markers {
                output.push_str(" [");
                output.push_str(marker);
                output.push(']');
            }
            output.push_str(punctuation);
        }
    }
    output.push_str(input);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_references_cannot_enter_a_scoring_export() {
        let row = json!({"system":"baseline","case_id":"b","input":{
            "docs":[], "ctxs":[], "output":"Claim [5]."}});
        assert!(prepare("scholar", vec![row.clone()], None).is_err());
        assert!(prepare("scholar-audit", vec![row], None).is_ok());
    }

    #[test]
    fn qasper_rejects_duplicate_missing_or_foreign_ids() {
        let gold = json!({"doc":{"qas":[{"question_id":"x"},{"question_id":"y"}]}});
        let x = json!({"id":"x","answer":"Yes"});
        let y = json!({"id":"y","answer":"No"});
        let z = json!({"id":"z","answer":"Hi"});
        assert!(prepare("qasper", vec![x.clone(), x.clone()], Some(&gold)).is_err());
        assert!(prepare("qasper", vec![x.clone()], Some(&gold)).is_err());
        assert!(prepare("qasper", vec![x.clone(), z], Some(&gold)).is_err());
        assert!(prepare("qasper", vec![y, x], Some(&gold)).is_ok());
    }

    #[test]
    fn grounding_adjacent_marker_belongs_to_previous_sentence() {
        let text = include_str!("../../../fixtures/grounding/evaluation/sources/claims.md");
        let normalized = align_citations(text);
        assert!(normalized.contains("speed [0] [1]. The second"));
        assert!(normalized.contains("errors [2]."));
    }

    #[test]
    fn prefixed_boolean_has_the_same_scoring_text() {
        assert_eq!(direct_boolean("Answer: No, because..."), Some("No"));
    }

    #[test]
    fn direct_answer_keeps_explanations_out_of_qasper_export() {
        assert_eq!(direct_boolean("Yes. Explanation."), Some("Yes"));
        assert_eq!(direct_boolean(" **No** [S1]."), Some("No"));
        assert_eq!(direct_boolean("No studies used the dataset."), None);
        assert_eq!(direct_boolean("Nobody did."), None);
    }

    #[test]
    fn citation_stays_with_the_preceding_claim() {
        let raw = "α improved. [0, 1] β fell! [2] [3]\n\nThird [4].";
        let normalized = "α improved [0] [1]. β fell [2] [3]!\n\nThird [4].";
        assert_eq!(align_citations(raw), normalized);
        assert_eq!(align_citations(normalized), normalized);
        assert_eq!(
            align_citations("See Figure 2. [3](link)"),
            "See Figure 2. [3](link)"
        );
        assert_eq!(align_citations("A line.\n[2] Next"), "A line.\n[2] Next");
        assert_eq!(align_citations("Claim [0, 2]."), "Claim [0] [2].");
    }
}
