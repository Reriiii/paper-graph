//! Recover regular numeric rows when the PDF detector returned only part of a grid.
use super::{BlockKind, MAX_COLUMNS, MAX_ROW_CHARS, MAX_ROWS, TextBlock, TextSpan, caption_key};

pub(super) fn rows(spans: &[TextSpan], caption: &str) -> Vec<TextBlock> {
    let Some(key) = caption_key(caption) else {
        return Vec::new();
    };
    let mut anchors = spans
        .iter()
        .filter(|s| caption_key(s.text.trim()).as_ref() == Some(&key));
    let Some(anchor) = anchors.next() else {
        return Vec::new();
    };
    if anchors.next().is_some() || caption.contains(['|', '\n']) || caption.chars().count() > 180 {
        return Vec::new();
    }
    let mut spans: Vec<_> = spans
        .iter()
        .filter(|s| {
            let b = s.bbox;
            b.y < anchor.bbox.y - 2.0
                && b.x.is_finite()
                && b.y.is_finite()
                && b.width.is_finite()
                && b.width > 0.
                && !s.text.trim().is_empty()
        })
        .collect();
    spans.sort_by(|a, b| b.bbox.y.total_cmp(&a.bbox.y));
    if spans
        .first()
        .is_some_and(|s| anchor.bbox.y - s.bbox.y <= 38.)
        && spans
            .iter()
            .take(8)
            .any(|s| s.text.trim().starts_with("(a) "))
    {
        return panels(&mut spans, caption).unwrap_or_default();
    }
    let mut remaining = spans.as_mut_slice();
    let mut header: Vec<(f32, f32, String)> = Vec::new();
    let mut result = Vec::new();
    let mut last = anchor.bbox.y;
    while let Some(top) = remaining.first() {
        let y = top.bbox.y;
        if last - y > if header.is_empty() { 38. } else { 24. } || result.len() >= MAX_ROWS {
            break;
        }
        last = y;
        let len = remaining.partition_point(|s| y - s.bbox.y <= 1.6);
        let (line, rest) = remaining.split_at_mut(len);
        remaining = rest;
        line.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
        if line.iter().any(|s| s.text.contains(['|', '\n', ':'])) {
            break;
        }
        if header.is_empty() {
            let Some(first) = line.first() else { break };
            if ![
                "method",
                "model",
                "dataset",
                "task",
                "system",
                "benchmark",
                "metric",
            ]
            .iter()
            .any(|name| first.text.trim().eq_ignore_ascii_case(name))
            {
                break;
            }
            for span in line.iter() {
                let b = span.bbox;
                if let Some((_, right, name)) = header.last_mut()
                    && (b.x - *right).abs() <= 1.8
                {
                    name.push_str(span.text.trim());
                    *right = b.x + b.width;
                } else {
                    header.push((b.x, b.x + b.width, span.text.trim().to_owned()));
                }
            }
            if !(3..=MAX_COLUMNS).contains(&header.len())
                || header.iter().enumerate().any(|(i, (_, _, name))| {
                    header
                        .iter()
                        .take(i)
                        .any(|h| h.2.eq_ignore_ascii_case(name))
                })
            {
                return Vec::new();
            }
            continue;
        }
        let Some(((left, _, axis), columns)) = header.split_first() else {
            break;
        };
        let Some((label, cells)) = line.split_at_checked(line.len().saturating_sub(columns.len()))
        else {
            break;
        };
        if label.is_empty()
            || label.len() > 8
            || label.first().is_none_or(|s| (s.bbox.x - left).abs() > 3.0)
            || label
                .last()
                .zip(columns.first())
                .is_none_or(|(s, col)| s.bbox.x + s.bbox.width > col.0 + 1.0)
        {
            break;
        }
        let name = label
            .iter()
            .map(|s| s.text.trim())
            .collect::<Vec<_>>()
            .join(" ");
        let mut text = format!("{caption}\n{axis}: {name}");
        for (cell, (x, right, column)) in cells.iter().zip(columns) {
            let value = cell.text.trim();
            let center = cell.bbox.x + cell.bbox.width / 2.;
            if (center - (x + right) / 2.).abs() > ((right - x) * 0.25).clamp(3., 8.)
                || !value.parse::<f64>().is_ok_and(f64::is_finite)
            {
                return Vec::new();
            }
            text.push_str(&format!(" | {column}: {value}"));
        }
        if text.chars().count() > MAX_ROW_CHARS {
            return Vec::new();
        }
        result.push(TextBlock {
            kind: BlockKind::TableRow,
            text,
        });
    }
    if result.len() < 2 {
        result.clear();
    }
    result
}

// Two panels with the same row keys and two independently centred scores each.
fn panels(mut spans: &mut [&TextSpan], caption: &str) -> Option<Vec<TextBlock>> {
    let (title, description) = caption.split_once(':')?;
    let mut lines = Vec::new();
    let mut previous = spans.first()?.bbox.y;
    while let Some(top) = spans.first() {
        let y = top.bbox.y;
        if previous - y > 27. {
            break;
        }
        if lines.len() >= MAX_ROWS / 2 + 5 {
            return None;
        }
        let n = spans.partition_point(|s| y - s.bbox.y <= 1.6);
        let (line, rest) = spans.split_at_mut(n);
        line.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
        if line
            .windows(2)
            .any(|pair| pair[0].bbox.x + pair[0].bbox.width > pair[1].bbox.x + 1.)
        {
            return None;
        }
        lines.push(&*line);
        spans = rest;
        previous = y;
    }
    let markers = lines.first()?;
    let left = markers.first()?.bbox.x;
    if !markers.first()?.text.trim().starts_with("(a) ") {
        return None;
    }
    let mut right = markers.iter().filter(|s| s.text.trim().starts_with("(b) "));
    let split = right.next()?.bbox.x;
    if right.next().is_some() {
        return None;
    }
    let start = lines.iter().position(|line| {
        matches!(line, [a,b,c,d] if
        a.bbox.x>left && b.bbox.x+b.bbox.width < split && c.bbox.x>split && d.bbox.x>split)
    })?;
    let [h1, h2, h3, h4] = *lines.get(start)? else {
        return None;
    };
    let header = [h1, h2, h3, h4];
    if start > 4
        || header
            .iter()
            .any(|s| s.text.contains(['|', '\n', ':']) || !s.text.contains(char::is_alphabetic))
    {
        return None;
    }
    let body = lines.get(start + 1..)?;
    if !(2..=MAX_ROWS / 2).contains(&body.len()) {
        return None;
    }
    let mut result = Vec::new();
    let mut names = std::collections::HashSet::new();
    for &line in body {
        let [name, a, b, repeat, c, d] = line else {
            return None;
        };
        let label = name.text.trim();
        if label != repeat.text.trim()
            || !label.contains(char::is_alphabetic)
            || label.contains(['|', ':', '\n'])
            || !names.insert(label.to_lowercase())
            || (name.bbox.x - left).abs() > 18.
            || (repeat.bbox.x - split).abs() > 18.
        {
            return None;
        }
        for (cell, h) in [a, b, c, d].into_iter().zip(header) {
            let center = |s: &TextSpan| s.bbox.x + s.bbox.width / 2.;
            if (center(cell) - center(h)).abs() > 4.
                || !cell.text.trim().parse::<f64>().is_ok_and(f64::is_finite)
            {
                return None;
            }
        }
        for (panel, x, y, v, w) in [('a', h1, h2, a, b), ('b', h3, h4, c, d)] {
            let text = format!(
                "{title}{panel}:{description} ({} rows)\nRow: {label} | {}: {} | {}: {}",
                body.len(),
                x.text.trim(),
                v.text.trim(),
                y.text.trim(),
                w.text.trim()
            );
            if text.len() > MAX_ROW_CHARS {
                return None;
            }
            result.push(TextBlock {
                kind: BlockKind::PairedRow,
                text,
            });
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_oxide::geometry::Rect;
    #[test]
    fn parallel_panels_keep_their_own_columns_or_reject_the_entire_grid() {
        let span = |text: &str, x, y| TextSpan {
            text: text.into(),
            bbox: Rect::new(x, y, 20., 7.),
            ..Default::default()
        };
        let title = "Table 2: Score";
        let mut data = vec![
            span(title, 80., 120.),
            span("(a) Runs", 5., 104.),
            span("(b) Sizes", 125., 104.),
            span("2 runs", 40., 80.),
            span("4 runs", 80., 80.),
            span("Small", 160., 80.),
            span("Large", 200., 80.),
        ];
        for (y, name) in [(63., "North"), (49., "South")] {
            for (x, text) in [
                (5., name),
                (40., "0.75"),
                (80., "0.82"),
                (125., name),
                (160., "0.69"),
                (200., "0.98"),
            ] {
                data.push(span(text, x, y));
            }
        }
        let panels = rows(&data, title);
        assert_eq!(panels.len(), 4);
        assert!(panels.iter().any(|b| b.text.starts_with("Table 2a:")
            && b.text.contains("North | 2 runs: 0.75 | 4 runs: 0.82")));
        assert!(panels.iter().any(|b| b.text.starts_with("Table 2b:")
            && b.text.contains("South | Small: 0.69 | Large: 0.98")));
        let Some(cell) = data.last_mut() else { return };
        cell.bbox.x -= 19.;
        assert!(rows(&data, title).is_empty());
        data.pop();
        assert!(rows(&data, title).is_empty());
    }
    #[test]
    fn positions_preserve_suffixes_and_refuse_displaced_cells() {
        let span = |text: &str, x, y, width| TextSpan {
            text: text.into(),
            bbox: Rect::new(x, y, width, 7.),
            ..Default::default()
        };
        let mut data = vec![
            span("Table 3: Error", 50., 100., 80.),
            span("Method", 5., 85., 28.),
            span("Oak", 60., 85., 16.),
            span("Oak", 100., 85., 16.),
            span("XL", 116., 84., 8.),
        ];
        for (y, name) in [(73., "East"), (62., "West")] {
            data.extend([
                span(name, 5., y, 20.),
                span("2.2", 63., y, 10.),
                span("1.1", 107., y, 10.),
            ]);
        }
        data.reverse();
        let recovered = rows(&data, "Table 3: Error");
        assert_eq!(recovered.len(), 2);
        assert_eq!(
            recovered[0].text,
            "Table 3: Error\nMethod: East | Oak: 2.2 | OakXL: 1.1"
        );
        data[0].bbox.x = 60.;
        assert!(rows(&data, "Table 3: Error").is_empty());
    }
}
