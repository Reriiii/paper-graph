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

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_oxide::geometry::Rect;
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
