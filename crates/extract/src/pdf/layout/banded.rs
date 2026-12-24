//! Multi-line column headings bounded by horizontal rules and a fully shaded row.
use super::{BlockKind, MAX_COLUMNS, MAX_ROW_CHARS, MAX_ROWS, TextBlock, TextSpan, caption_key};
use pdf_oxide::elements::PathContent;

pub(super) fn recover(
    spans: &[TextSpan],
    paths: &[PathContent],
    caption: &str,
) -> Option<Vec<TextBlock>> {
    let key = caption_key(caption)?;
    let mut starts = spans
        .iter()
        .filter(|s| caption_key(&format!("{} label", s.text.trim())).as_ref() == Some(&key));
    let anchor = starts.next()?.bbox;
    if starts.next().is_some() || caption.contains(['\n', '|']) || caption.len() > 260 {
        return None;
    }
    let mut rules = paths
        .iter()
        .map(|p| p.bbox)
        .filter(|b| {
            b.height < 0.2 && b.width > 90. && (anchor.x - b.x).abs() < 5. && b.y < anchor.y
        })
        .collect::<Vec<_>>();
    if rules.len() > 128 {
        return None;
    }
    rules.sort_by(|a, b| b.y.total_cmp(&a.y));
    let top = *rules.first()?;
    if anchor.y - top.y > 55. {
        return None;
    }
    let mut boundaries = rules
        .iter()
        .filter(|r| (r.width - top.width).abs() < 1.)
        .skip(1);
    let header = boundaries.next()?.y;
    if !(8.0..36.).contains(&(top.y - header)) {
        return None;
    }
    let mut bottom = header;
    for line in boundaries {
        if bottom - line.y > 90.
            || spans.iter().any(|s| {
                s.bbox.y > line.y
                    && s.bbox.y < bottom
                    && s.bbox.x >= top.x - 2.
                    && s.bbox.x < top.x + top.width
                    && (s.bbox.width > top.width * 0.48 || s.text.starts_with("Table "))
            })
        {
            break;
        }
        bottom = line.y;
    }
    // Stacked grids can put the previous table's caption above this grid.
    // Keep the page text but don't manufacture rows with ambiguous ownership.
    if spans.iter().any(|s| {
        (0.0..=24.0).contains(&(bottom - s.bbox.y))
            && (top.x - 5.0..top.x + top.width).contains(&s.bbox.x)
            && caption_key(&format!("{} label", s.text.trim()))
                .is_some_and(|other| other.starts_with("table ") && other != key)
    }) {
        return None;
    }
    let mut cells = paths
        .iter()
        .filter(|p| p.fill_color.is_some())
        .map(|p| p.bbox)
        .filter(|b| {
            b.y >= bottom
                && b.y < header
                && (4.0..20.).contains(&b.height)
                && b.x >= top.x - 0.4
                && b.x + b.width <= top.x + top.width + 0.4
        })
        .collect::<Vec<_>>();
    cells.sort_by(|a, b| b.y.total_cmp(&a.y).then(a.x.total_cmp(&b.x)));
    let first = cells.first()?.y;
    cells.retain(|c| (c.y - first).abs() < 0.3);
    if !(3..=MAX_COLUMNS).contains(&cells.len())
        || (cells.first()?.x - top.x).abs() > 0.5
        || (cells.last()?.x + cells.last()?.width - top.x - top.width).abs() > 0.5
        || cells
            .windows(2)
            .any(|w| (w[0].x + w[0].width - w[1].x).abs() > 0.4)
    {
        return None;
    }
    let mut text = spans
        .iter()
        .filter(|s| {
            s.bbox.y > bottom
                && s.bbox.y < top.y
                && s.bbox.x >= top.x - 0.4
                && s.bbox.x < top.x + top.width
                && !s.text.trim().is_empty()
        })
        .collect::<Vec<_>>();
    text.sort_by(|a, b| {
        b.bbox
            .y
            .total_cmp(&a.bbox.y)
            .then(a.bbox.x.total_cmp(&b.bbox.x))
    });
    let split = text.partition_point(|s| s.bbox.y > header);
    let (head, data) = text.split_at(split);
    let fields = |words: &[&TextSpan]| {
        let mut out = vec![String::new(); cells.len()];
        for s in words {
            let b = s.bbox;
            let col = cells
                .iter()
                .position(|c| b.x >= c.x - 0.5 && b.x + b.width <= c.x + c.width + 0.5)?;
            let field = out.get_mut(col)?;
            if !field.is_empty() {
                field.push(' ');
            }
            field.push_str(s.text.trim());
            if field.len() > 100 || field.contains(['|', ':', '\n']) {
                return None;
            }
        }
        out.iter().all(|f| !f.is_empty()).then_some(out)
    };
    let names = fields(head)?;
    if !matches!(
        names.first()?.to_ascii_lowercase().as_str(),
        "method" | "model" | "dataset" | "task"
    ) || names
        .iter()
        .enumerate()
        .any(|(i, n)| names.iter().take(i).any(|p| p == n))
    {
        return None;
    }
    let mut rows = Vec::new();
    for line in data.chunk_by(|a, b| (a.bbox.y - b.bbox.y).abs() < 0.4) {
        let values = fields(line)?;
        if rows.len() >= MAX_ROWS
            || !values.iter().skip(1).all(|s| {
                matches!(s.as_str(), "✓" | "✗" | "–" | "-")
                    || s.trim_end_matches('%')
                        .parse::<f64>()
                        .is_ok_and(f64::is_finite)
            })
        {
            return None;
        }
        let fields = names
            .iter()
            .zip(values)
            .map(|(k, v)| format!("{k}: {v}"))
            .collect::<Vec<_>>()
            .join(" | ");
        let text = format!("{caption}\n{fields}");
        if text.len() > MAX_ROW_CHARS {
            return None;
        }
        rows.push(TextBlock {
            kind: BlockKind::TableRow,
            text,
        });
    }
    (rows.len() >= 2).then_some(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_oxide::{
        elements::PathOperation::{LineTo, MoveTo},
        geometry::Rect,
    };
    #[test]
    fn joins_two_header_levels_and_rejects_cross_column_values() {
        let s = |t: &str, x, y| TextSpan {
            text: t.into(),
            bbox: Rect::new(x, y, 20., 5.),
            ..Default::default()
        };
        let mut spans = vec![
            s("Table 7:", 0., 100.),
            s("Model", 2., 80.),
            s("Test", 42., 84.),
            s("F1", 42., 78.),
            s("Train", 82., 84.),
            s("F1", 82., 78.),
        ];
        let mut paths = vec![];
        for y in [90., 75., 50.] {
            paths.push(PathContent::from_operations(vec![
                MoveTo(0., y),
                LineTo(120., y),
            ]));
        }
        for x in [0., 40., 80.] {
            let mut p = PathContent::from_operations(vec![MoveTo(x, 60.), LineTo(x + 40., 70.)]);
            p.fill_color = p.stroke_color;
            paths.push(p);
        }
        for (y, name) in [(70., "Ash"), (60., "Oak")] {
            spans.extend([s(name, 2., y), s("7", 42., y), s("9", 82., y)]);
        }
        let cap = "Table 7: Scores";
        let rows = recover(&spans, &paths, cap).unwrap();
        assert!(
            rows[0]
                .text
                .ends_with("Model: Ash | Test F1: 7 | Train F1: 9")
        );
        // Two stacked tables with captions below them. The upper caption
        // belongs to the preceding grid, not the one we recovered.
        spans.push(s("Table 8:", 140., 38.));
        assert_eq!(recover(&spans, &paths, cap).unwrap().len(), 2);
        spans.last_mut().unwrap().bbox.x = 0.;
        assert!(recover(&spans, &paths, cap).is_none());
        spans.pop();
        spans.last_mut().unwrap().bbox.x = 70.;
        assert!(recover(&spans, &paths, cap).is_none());
    }
}
