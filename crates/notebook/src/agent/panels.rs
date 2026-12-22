//! Compare equal-weight means for an explicit set of panels on one native line chart.
use super::{
    Decision, ValidatedAnswer,
    evidence::{Excerpt, propose},
};
use domain::dto::VECTOR_SERIES_SECTION;

pub(super) enum Request<'a> {
    Mean {
        key: String,
        highest: bool,
        change: Option<(&'a str, &'a str)>,
    },
    Drop {
        names: Vec<String>,
        metric: &'a str,
        legend: &'a str,
        target: &'a str,
        baseline: &'a str,
    },
}

fn canonical(s: &str) -> String {
    s.to_ascii_lowercase().replace('-', "")
}

pub(super) fn request(lower: &str) -> Option<Request<'_>> {
    let (question, tail) = lower.split_once('?')?;
    if tail.contains('?')
        || (!tail.trim().is_empty() && !tail.trim().starts_with("your answer should be "))
    {
        return None;
    }
    if let Some(rest) = question.strip_prefix("looking at ") {
        let (reference, rest) = rest.split_once(", which model has the most negative ")?;
        let (metric, scope) = rest
            .strip_prefix("average percentage change in ")?
            .split_once(" across all ")?;
        let condition = scope.strip_suffix(" tasks and lengths")?;
        let (kind, number) = reference.split_once(' ')?;
        if metric.is_empty() || condition.is_empty() {
            return None;
        }
        return Some(Request::Mean {
            key: domain::dto::visual_caption_key(kind, number)?,
            highest: false,
            change: Some((metric, condition)),
        });
    }
    if let Some(rest) = question
        .strip_prefix("which panel in ")
        .or_else(|| question.strip_prefix("ô nào trong "))
    {
        let normalized = rest.split_once(" có giá trị trung bình ");
        let (reference, direction) = rest.split_once(" has the ").or(normalized)?;
        let (kind, number) = reference.split_once(' ')?;
        let kind = if kind == "hình" { "figure" } else { kind };
        let key = domain::dto::visual_caption_key(kind, number)?;
        let highest = match direction {
            "highest mean" | "highest average" | "cao nhất" => true,
            "lowest mean" | "lowest average" | "thấp nhất" => false,
            _ => return None,
        };
        return Some(Request::Mean {
            key,
            highest,
            change: None,
        });
    }
    let (models, rest) = question
        .strip_prefix("which model, among ")
        .and_then(|s| s.split_once(", experiences the largest drop in overall "))
        .or_else(|| {
            question
                .strip_prefix("among ")?
                .split_once(", which model has the largest drop in overall ")
        })?;
    let names = models
        .split(',')
        .map(|x| canonical(x.trim().trim_start_matches("and ")))
        .collect::<Vec<_>>();
    if !(2..=8).contains(&names.len())
        || names
            .iter()
            .enumerate()
            .any(|(i, n)| n.is_empty() || names.iter().take(i).any(|other| other == n))
    {
        return None;
    }
    let (metric, rest) = rest.split_once(" from ")?;
    let (legend, rest) = rest.split_once(" to ")?;
    let (target, baseline) = rest.split_once(", relative to ")?;
    Some(Request::Drop {
        names,
        metric,
        legend: legend.trim_start_matches("the "),
        target,
        baseline,
    })
}

fn target_matches(label: &str, asked: &str) -> bool {
    if asked == label {
        return true;
    }
    let Some((prefix, initials)) = asked.rsplit_once(' ') else {
        return false;
    };
    let Some(tail) = label.strip_prefix(prefix).and_then(|s| s.strip_prefix(' ')) else {
        return false;
    };
    initials.len() >= 2
        && tail
            .split_whitespace()
            .filter_map(|s| s.chars().next())
            .eq(initials.chars())
}

pub(super) fn compare(query: Request<'_>, all: &[Excerpt<'_>]) -> Option<ValidatedAnswer> {
    let mut candidates = Vec::new();
    let mut chart = None;
    for item in all
        .iter()
        .filter(|e| e.row.section.as_deref() == Some(VECTOR_SERIES_SECTION))
    {
        let Some((caption, body)) = item.text.split_once("\nPanel: ") else {
            continue;
        };
        let Some((title, summary)) = body.lines().next()?.split_once(" | Estimated mean (") else {
            continue;
        };
        let (points, rest) = summary.split_once(" points): ")?;
        let (mean, legend) = rest.split_once(" | Legend: ")?;
        let (legend, total) = legend.rsplit_once(" | Panels: ")?;
        let total = total.parse::<usize>().ok()?;
        let lower = caption.to_ascii_lowercase();
        match &query {
            Request::Mean { key, change, .. } => {
                if super::evidence::caption(caption).as_ref() != Some(key) {
                    continue;
                }
                if let Some((metric, condition)) = change
                    && (!lower.contains(&format!("% change in {metric} relative to "))
                        || !format!(" {}", legend.to_ascii_lowercase().trim_end_matches(" task"))
                            .ends_with(&format!(" {condition}")))
                {
                    return Some(ValidatedAnswer::not_found());
                }
            }
            Request::Drop {
                target,
                legend: condition,
                metric: measure,
                baseline,
                ..
            } => {
                let Some((_, desc)) = lower.split_once(": target task: ") else {
                    continue;
                };
                let Some((task, metric)) = desc.split_once(". % change in ") else {
                    continue;
                };
                if !target_matches(task, target)
                    || !legend.eq_ignore_ascii_case(condition)
                    || metric.trim_end_matches('.') != format!("{measure} relative to {baseline}")
                {
                    continue;
                }
            }
        }
        let group = (item.row.page_start, caption, points, total);
        if chart.replace(group).is_some_and(|other| other != group) {
            return Some(ValidatedAnswer::not_found());
        }
        let value = mean.parse::<f32>().ok()?;
        if !value.is_finite()
            || !title
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Some(ValidatedAnswer::not_found());
        }
        candidates.push((value, title, item));
    }
    let (_, _, _, total) = chart?;
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    if matches!(query, Request::Mean { highest: true, .. }) {
        candidates.reverse();
    }
    let verified = || {
        if candidates.len() != total {
            return None;
        }
        if let Request::Drop { names, .. } = &query
            && (candidates.len() != names.len()
                || names
                    .iter()
                    .any(|n| !candidates.iter().any(|(_, name, _)| canonical(name) == *n)))
        {
            return None;
        }
        let [(lowest, winner, _), (next, _, _), ..] = candidates.as_slice() else {
            return None;
        };
        // The extracted means are estimates. Do not rank near ties.
        if (matches!(
            query,
            Request::Drop { .. }
                | Request::Mean {
                    change: Some(_),
                    ..
                }
        ) && *lowest >= 0.)
            || (next - lowest).abs() < 0.1
        {
            return None;
        }
        let visible = candidates
            .iter()
            .map(|(_, _, item)| *item)
            .collect::<Vec<_>>();
        let step = Decision {
            action: "answer".into(),
            value: (*winner).to_owned(),
            ids: visible.iter().map(|item| item.id).collect(),
        };
        Some(propose(&step, &visible).ok()?.answer)
    };
    Some(verified().unwrap_or_else(ValidatedAnswer::not_found))
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{
        enums::Outcome,
        ids::{PaperId, PassageId},
    };
    use search::hybrid::RetrievedPassage;

    #[test]
    fn scoped_means_require_all_panels_and_an_unambiguous_drop() {
        let ask = "which model, among elm, ash, and fir, experiences the largest drop in overall recall from the previous domain to cs lp, relative to baseline?";
        let panel = |id, model: &str, value: f32| RetrievedPassage {
            paper_id: PaperId::new(1),
            passage_id: PassageId::new(id),
            paper_title: "Scores".into(),
            year: None,
            page_start: 3,
            page_end: 3,
            section: Some(VECTOR_SERIES_SECTION.into()),
            char_start: 0,
            char_end: 200,
            score: 1.,
            fts_rank: None,
            vector_rank: None,
            cosine: None,
            text: format!(
                "Figure 7: Target Task: CS Logic Problems. % change in recall relative to baseline.\nPanel: {model} | Estimated mean (12 points): {value} | Legend: Previous Domain | Panels: 3\nA: 1, 2"
            ),
        };
        let mut rows = [
            panel(1, "Elm", -3.),
            panel(2, "Ash", -5.),
            panel(3, "Fir", 3.),
        ];
        let run = |rows: &[RetrievedPassage]| {
            compare(
                request(ask).unwrap(),
                &super::super::evidence::excerpts(rows),
            )
        };
        let answer = run(&rows).unwrap();
        let highest = compare(
            request("which panel in figure 7 has the highest average?").unwrap(),
            &super::super::evidence::excerpts(&rows),
        )
        .unwrap();
        assert!(highest.text.starts_with("Fir "));
        let low = compare(
            request("ô nào trong hình 7 có giá trị trung bình thấp nhất?").unwrap(),
            &super::super::evidence::excerpts(&rows),
        )
        .unwrap();
        assert!(low.text.starts_with("Ash "));
        let mean = "looking at figure 7, which model has the most negative average percentage change in recall across all domain tasks and lengths?";
        let compare_mean = |q: &str| {
            compare(
                request(q).unwrap(),
                &super::super::evidence::excerpts(&rows),
            )
            .unwrap()
        };
        assert!(compare_mean(mean).text.starts_with("Ash "));
        assert_eq!(
            compare_mean(&mean.replace("recall", "precision")).outcome,
            Outcome::NotFound
        );
        assert!(answer.text.starts_with("Ash "));
        assert_eq!(answer.citations.len(), 3);
        assert_eq!(run(&rows[..2]).unwrap().outcome, Outcome::NotFound);
        rows[2] = panel(3, "Fir", -4.99);
        assert_eq!(run(&rows).unwrap().outcome, Outcome::NotFound);
        rows.iter_mut().for_each(|s| s.section = None);
        assert!(run(&rows).is_none());
    }
}
