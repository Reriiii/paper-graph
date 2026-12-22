//! Linear plots with a shared horizontal domain, labelled ticks and colour legend.
use super::{BlockKind, TextBlock};
use pdf_oxide::{
    PdfDocument,
    elements::{PathContent, PathOperation},
    layout::TextSpan,
};

pub(super) fn recover(pdf: &PdfDocument, page: usize, blocks: &[TextBlock]) -> Vec<TextBlock> {
    let mut captions = blocks
        .iter()
        .filter(|b| matches!(b.kind, BlockKind::Caption { table: false }));
    let Some(caption) = captions.next() else {
        return Vec::new();
    };
    // shortcut: one figure with side-by-side panels, until separate regions can be verified.
    if captions.next().is_some() || caption.text.chars().count() > 150 {
        return Vec::new();
    }
    let Ok(paths) = pdf.extract_paths(page) else {
        return Vec::new();
    };
    if paths.len() > 8000 || !paths.iter().any(|p| points(p).is_some()) {
        return Vec::new();
    }
    let Ok(spans) = pdf.extract_spans(page) else {
        return Vec::new();
    };
    if spans.len() > 4000 {
        return Vec::new();
    }
    read(&caption.text, &paths, &spans).unwrap_or_default()
}

fn points(path: &PathContent) -> Option<Vec<(f32, f32)>> {
    if path.stroke_color.is_none()
        || path.fill_color.is_some()
        || path.bbox.width < 40.
        || !(3..=32).contains(&path.operations.len())
    {
        return None;
    }
    let [PathOperation::MoveTo(x, y), rest @ ..] = path.operations.as_slice() else {
        return None;
    };
    let mut out = vec![(*x, *y)];
    for op in rest {
        let PathOperation::LineTo(x, y) = op else {
            return None;
        };
        if !x.is_finite() || !y.is_finite() || *x <= out.last()?.0 {
            return None;
        }
        out.push((*x, *y));
    }
    (x.is_finite() && y.is_finite()).then_some(out)
}

// Fit a linear axis only if at least three printed tick values agree.
fn scale(ticks: &[(f32, f32)]) -> Option<(f32, f32)> {
    let (first, last) = (ticks.first()?, ticks.last()?);
    let slope = (last.1 - first.1) / (last.0 - first.0);
    let offset = first.1 - first.0 * slope;
    (ticks.len() >= 3
        && slope.is_finite()
        && slope > 0.
        && offset.is_finite()
        && ticks
            .iter()
            .all(|(y, v)| (y * slope + offset - v).abs() < slope * 0.1))
    .then_some((slope, offset))
}

fn read(caption: &str, paths: &[PathContent], spans: &[TextSpan]) -> Option<Vec<TextBlock>> {
    let mut curves = paths
        .iter()
        .filter_map(|p| Some((p, points(p)?)))
        .take(65)
        .collect::<Vec<_>>();
    if !(2..=64).contains(&curves.len()) {
        return None;
    }
    curves.sort_by(|a, b| a.0.bbox.x.total_cmp(&b.0.bbox.x));
    let mut panels = Vec::new();
    let mut signature = None;
    let mut titles = Vec::new();
    let mut legend_y = None;
    for panel in curves.chunk_by(|a, b| (a.0.bbox.x - b.0.bbox.x).abs() < 0.5) {
        let (first, reference) = panel.first()?;
        let rect = first.bbox;
        let left = rect.x;
        let right = left + rect.width;
        if !(2..=8).contains(&panel.len()) {
            return None;
        }
        let mut ticks = Vec::new();
        for (index, grid) in paths
            .iter()
            .filter(|p| {
                p.operations.len() == 2
                    && p.bbox.height < 0.1
                    && (p.bbox.width - rect.width).abs() < 0.5
                    && (p.bbox.x - left).abs() < 0.5
            })
            .enumerate()
        {
            if index >= 32 {
                return None;
            }
            let y = grid.bbox.y;
            let mut labels = spans.iter().filter(|s| {
                let b = s.bbox;
                (0.0..=10.).contains(&(left - b.x - b.width))
                    && (b.y + b.height * 0.35 - y).abs() < 1.5
            });
            if let Some(s) = labels.next()
                && let Ok(mut value) = s.text.trim().replace('−', "-").parse::<f32>()
            {
                if labels.next().is_some() {
                    return None;
                }
                if spans.iter().any(|a| {
                    matches!(a.text.trim(), "−" | "-")
                        && (a.bbox.y - s.bbox.y).abs() < 1.
                        && (a.bbox.x + a.bbox.width - s.bbox.x).abs() < 1.
                }) {
                    value = -value;
                }
                ticks.push((y, value));
            }
        }
        ticks.sort_by(|a, b| a.0.total_cmp(&b.0));
        ticks.dedup_by(|a, b| (a.0 - b.0).abs() < 0.1 && a.1 == b.1);
        let (slope, offset) = scale(&ticks)?;
        let top = ticks.last()?.0;
        let bottom = ticks.first()?.0;
        let mut labels = spans.iter().filter(|s| {
            let b = s.bbox;
            (0.0..14.).contains(&(b.y - top))
                && (b.x + b.width / 2. - left - rect.width / 2.).abs() < 4.
        });
        let title = labels.next()?.text.trim();
        if labels.next().is_some()
            || title.is_empty()
            || title.len() > 48
            || title.contains(['|', ':', '\n'])
            || titles.contains(&title)
        {
            return None;
        }
        titles.push(title);
        let mut series = Vec::new();
        for (path, line) in panel {
            if line.len() != reference.len()
                || line
                    .iter()
                    .zip(reference)
                    .any(|(a, b)| (a.0 - b.0).abs() > 0.5)
            {
                return None;
            }
            let mut keys = paths.iter().filter(|p| {
                p.stroke_color == path.stroke_color
                    && p.bbox.width > 5.
                    && p.bbox.width < 35.
                    && p.bbox.height < 0.1
                    && (10.0..60.).contains(&(p.bbox.y - top))
            });
            let key = keys.next()?.bbox;
            if legend_y
                .replace(key.y)
                .is_some_and(|prev| (key.y - prev).abs() > 1.)
            {
                return None;
            }
            if keys.next().is_some() {
                return None;
            }
            let start = key.x + key.width;
            let label = spans.iter().find(|s| {
                (0.0..10.).contains(&(s.bbox.x - start))
                    && (s.bbox.y + s.bbox.height * 0.35 - key.y).abs() < 1.5
            })?;
            let mut name = label.text.trim().to_owned();
            let mut end = label.bbox.x + label.bbox.width;
            for _ in 0..4 {
                let Some(next) = spans.iter().find(|s| {
                    (s.bbox.y - label.bbox.y).abs() < 0.5
                        && s.bbox.width > 2.
                        && (s.bbox.x - end).abs() < 1.5
                }) else {
                    break;
                };
                name.push(' ');
                name.push_str(next.text.trim());
                end = next.bbox.x + next.bbox.width;
            }
            if name.is_empty() || name.len() > 60 || name.contains(['|', ':', '\n']) {
                return None;
            }
            let values = line
                .iter()
                .map(|(_, y)| y * slope + offset)
                .collect::<Vec<_>>();
            if values.iter().any(|v| !v.is_finite())
                || (path.bbox.x + path.bbox.width - right).abs() > 0.5
            {
                return None;
            }
            series.push((name, values));
        }
        series.sort_by(|a, b| a.0.cmp(&b.0));
        let names = series.iter().map(|p| p.0.clone()).collect::<Vec<_>>();
        if names.windows(2).any(|w| w.first() == w.last()) {
            return None;
        }
        let sig = (
            names,
            reference.len(),
            top.round() as i32,
            bottom.round() as i32,
        );
        if signature
            .replace(sig.clone())
            .is_some_and(|prev| prev != sig)
        {
            return None;
        }
        let count = reference.len() * series.len();
        let mean = series.iter().flat_map(|s| s.1.iter()).sum::<f32>() / count as f32;
        if !mean.is_finite() {
            return None;
        }
        let y = legend_y?;
        let mut heading = spans
            .iter()
            .filter(|s| (4.0..11.0).contains(&(s.bbox.y - y)))
            .collect::<Vec<_>>();
        heading.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
        let legend = heading
            .iter()
            .map(|s| s.text.trim())
            .collect::<Vec<_>>()
            .join(" ");
        if legend.len() > 72 || legend.contains(['|', '\n']) {
            return None;
        }
        let mut text = format!(
            "{caption}\nPanel: {title} | Estimated mean ({count} points): {mean:.2} | Legend: {legend}"
        );
        if text.chars().count() > 260 {
            return None;
        }
        for (name, values) in series {
            let data = values
                .iter()
                .map(|x| format!("{x:.2}"))
                .collect::<Vec<_>>()
                .join(", ");
            text.push_str(&format!("\n{name}: {data}"));
        }
        if text.len() > 1800 {
            return None;
        }
        panels.push(TextBlock {
            kind: BlockKind::ChartSeries,
            text,
        });
    }
    Some(panels)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn linear_scale_rejects_logarithmic_reversed_and_missing_ticks() {
        assert_eq!(
            scale(&[(10., -5.), (20., 0.), (30., 5.)]),
            Some((0.5, -10.))
        );
        for ticks in [
            &[(0., 1.), (10., 10.), (20., 100.)][..],
            &[(0., 10.), (1., 0.)],
            &[(0., 2.), (1., 1.), (2., 0.)],
        ] {
            assert!(scale(ticks).is_none());
        }
    }
}
