//! Connect explicit paper results to their datasets and metrics.

use std::collections::BTreeMap;

use domain::evidence_graph::{
    EvidenceGraph, EvidenceSource, ReportedResult, ResultComparison, ResultRelation,
};

const MAX_RESULTS: usize = 128;
const MAX_COMPARISONS: usize = 72;

fn label(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Normalize a printed number without rounding, preserving its measurement unit.
fn number(text: &str) -> Option<(String, &'static str)> {
    let text = text.trim();
    let (value, unit) = ["%", " pp"]
        .into_iter()
        .find_map(|unit| {
            text.strip_suffix(unit)
                .map(|value| (value.trim_end(), unit))
        })
        .unwrap_or((text, ""));
    let negative = value.starts_with('-');
    let value = value.strip_prefix(['-', '+']).unwrap_or(value);
    let (integer, fraction) = value.split_once('.').unwrap_or((value, ""));
    let mut groups = integer.split(',');
    let head = groups.next()?;
    if head.is_empty()
        || !head.bytes().all(|b| b.is_ascii_digit())
        || integer.len() > 30
        || fraction.len() > 20
        || !fraction.bytes().all(|b| b.is_ascii_digit())
        || (integer.contains(',') && head.len() > 3)
        || groups.any(|group| group.len() != 3 || !group.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let integer = integer.replace(',', "");
    let integer = integer.trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');
    let sign = if negative && (!integer.is_empty() || !fraction.is_empty()) {
        "-"
    } else {
        ""
    };
    let integer = if integer.is_empty() { "0" } else { integer };
    let value = if fraction.is_empty() {
        format!("{sign}{integer}")
    } else {
        format!("{sign}{integer}.{fraction}")
    };
    Some((value, unit))
}

fn condition(key: &str) -> bool {
    matches!(
        key,
        "split"
            | "subset"
            | "setting"
            | "protocol"
            | "condition"
            | "version"
            | "task"
            | "language"
            | "depth"
            | "complexity"
            | "variant"
            | "configuration"
            | "evaluation"
    )
}

fn results(source: &EvidenceSource) -> Vec<ReportedResult> {
    let Some((caption, row)) = source.excerpt.split_once('\n') else {
        return Vec::new();
    };
    if source.first_page != source.last_page
        || !caption.to_ascii_lowercase().starts_with("table ")
        || source.excerpt.chars().count() > 1381
        || row.contains('\n')
    {
        return Vec::new();
    }
    let mut fields = BTreeMap::new();
    for cell in row.split(" | ") {
        let Some((key, value)) = cell.split_once(": ") else {
            return Vec::new();
        };
        let value = value.trim();
        if key.is_empty()
            || value.is_empty()
            || value.chars().count() > 120
            || fields.insert(label(key), (key.trim(), value)).is_some()
        {
            return Vec::new();
        }
    }
    let Some(&(_, dataset)) = ["dataset", "benchmark"]
        .into_iter()
        .find_map(|key| fields.get(key))
    else {
        return Vec::new();
    };
    let method = ["method", "model", "system", "approach"]
        .into_iter()
        .find_map(|key| fields.get(key))
        .map(|(_, value)| (*value).to_owned());
    let conditions: Vec<_> = fields
        .iter()
        .filter(|(key, _)| condition(key))
        .map(|(_, (key, value))| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    let make = |metric: &str, value: &str| {
        number(value).map(|_| ReportedResult {
            source: source.passage,
            dataset: dataset.to_owned(),
            metric: metric.to_owned(),
            method: method.clone(),
            value: value.to_owned(),
            conditions: conditions.clone(),
        })
    };
    if let Some(&(_, metric)) = fields.get("metric") {
        return fields
            .get("value")
            .or_else(|| fields.get("score"))
            .and_then(|(_, value)| make(metric, value))
            .into_iter()
            .collect();
    }
    fields
        .into_iter()
        .filter(|(key, _)| {
            !condition(key)
                && !matches!(
                    key.as_str(),
                    "dataset"
                        | "benchmark"
                        | "method"
                        | "model"
                        | "system"
                        | "approach"
                        | "year"
                        | "reference"
                        | "id"
                )
        })
        .filter_map(|(_, (key, value))| make(key, value))
        .collect()
}

fn relation(left: &ReportedResult, right: &ReportedResult, same_value: bool) -> ResultRelation {
    let normalize_conditions = |row: &ReportedResult| {
        row.conditions
            .iter()
            .map(|(key, val)| (label(key), label(val)))
            .collect::<BTreeMap<_, _>>()
    };
    let first = normalize_conditions(left);
    let second = normalize_conditions(right);
    if first
        .iter()
        .any(|(key, value)| second.get(key).is_some_and(|other| other != value))
    {
        return ResultRelation::DifferentConditions;
    }
    let (Some(left_method), Some(right_method)) = (&left.method, &right.method) else {
        return ResultRelation::IncompleteContext;
    };
    if first.is_empty() || first != second {
        return ResultRelation::IncompleteContext;
    }
    if label(left_method) != label(right_method) {
        return ResultRelation::DifferentMethods;
    }
    if same_value {
        ResultRelation::SameValue
    } else {
        ResultRelation::DifferentValues
    }
}

/// Build a bounded evidence graph, grouping results by explicit dataset, metric and unit.
pub fn assemble(sources: Vec<EvidenceSource>, mut limited: bool) -> EvidenceGraph {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    let mut records = Vec::new();
    for source in &sources {
        for result in results(source) {
            if records.len() == MAX_RESULTS {
                limited = true;
                break;
            }
            if let Some((number, unit)) = number(&result.value) {
                groups
                    .entry((label(&result.dataset), label(&result.metric), unit))
                    .or_default()
                    .push((source.paper, records.len(), number));
                records.push(result);
            }
        }
    }
    let mut comparisons = Vec::new();
    'groups: for group in groups.values() {
        for (index, (paper, left, value)) in group.iter().enumerate() {
            for (other, right, other_value) in group.iter().skip(index + 1) {
                if paper == other {
                    continue;
                }
                if comparisons.len() >= MAX_COMPARISONS {
                    limited = true;
                    break 'groups;
                }
                if let (Some(left), Some(right)) = (records.get(*left), records.get(*right)) {
                    comparisons.push(ResultComparison {
                        left: left.clone(),
                        right: right.clone(),
                        relation: relation(left, right, value == other_value),
                    });
                }
            }
        }
    }
    EvidenceGraph {
        sources,
        results: records,
        comparisons,
        limited,
    }
}
