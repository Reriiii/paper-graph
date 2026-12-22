//! Tables with one merged row label per pair of plain and filled numeric rows.
use super::{
    BlockKind, MAX_COLUMNS, MAX_ROW_CHARS, MAX_ROWS, Rect, TextBlock, TextSpan, caption_key,
};
use pdf_oxide::elements::PathContent;

pub(super) fn recover(
    spans: &[TextSpan],
    paths: &[PathContent],
    caption: &str,
) -> Option<Vec<TextBlock>> {
    let key = caption_key(caption)?;
    let mut anchors = spans
        .iter()
        .filter(|s| caption_key(s.text.trim()).as_ref() == Some(&key));
    let area = anchors.next()?.bbox;
    if anchors.next().is_some() || area.width < 80. {
        return None;
    }
    let mut rules = paths
        .iter()
        .map(|p| p.bbox)
        .filter(|b| {
            b.height < 0.2
                && (b.x - area.x).abs() < 6.
                && (b.width - area.width).abs() < 10.
                && b.y > area.y
        })
        .collect::<Vec<_>>();
    rules.sort_by(|a, b| a.y.total_cmp(&b.y));
    let [base, top, head, ..] = rules.as_slice() else {
        return None;
    };
    if base.y - area.y > 28. || head.y - top.y > 48. {
        return None;
    }
    let inside = |b: Rect| b.x >= base.x - 0.5 && b.x + b.width <= base.x + base.width + 0.5;
    let mut fills = paths
        .iter()
        .filter(|p| p.fill_color.is_some())
        .map(|p| p.bbox)
        .filter(|b| {
            inside(*b)
                && b.y > base.y
                && b.y + b.height < top.y
                && (4.0..20.).contains(&b.height)
                && b.width > 6.
        })
        .collect::<Vec<_>>();
    fills.sort_by(|a, b| b.y.total_cmp(&a.y).then(a.x.total_cmp(&b.x)));
    let first = *fills.first()?;
    let h = first.height;
    let cols = fills
        .iter()
        .take_while(|r| (r.y - first.y).abs() < 0.3)
        .count();
    if !(2..=MAX_COLUMNS).contains(&cols) || !fills.len().is_multiple_of(cols) {
        return None;
    }
    let count = fills.len() / cols;
    if !(2..=MAX_ROWS).contains(&count)
        || (top.y - first.y - 2. * h).abs() > h * 0.55
        || fills.last()?.y - base.y > h * 0.55
    {
        return None;
    }
    let cells = fills.get(..cols)?;
    if cells
        .windows(2)
        .any(|pair| (pair[0].x + pair[0].width - pair[1].x).abs() > 0.4)
    {
        return None;
    }
    let mut headers = Vec::new();
    let unique = |left: f32, right: f32, low: f32, high: f32| {
        let mut found = spans.iter().filter(|s| {
            let b = s.bbox;
            b.y >= low
                && b.y < high
                && b.x >= left - 0.5
                && b.x + b.width <= right + 0.5
                && !s.text.trim().is_empty()
        });
        let name = found.next()?.text.trim();
        (found.next().is_none() && name.len() <= 48 && !name.contains(['|', ':', '\n']))
            .then_some(name)
    };
    let axis = unique(base.x, first.x, top.y, head.y)?;
    for cell in cells {
        let name = unique(cell.x, cell.x + cell.width, top.y, top.y + h * 1.25)?;
        if headers.contains(&name) {
            return None;
        }
        headers.push(name);
    }
    let mut labels = Vec::new();
    let mut entries = vec![String::new(); cols * 2];
    for (row, pair) in fills.chunks_exact(cols).enumerate() {
        let y = first.y - 2. * h * row as f32;
        let label = unique(base.x, first.x, y, y + 2. * h)?;
        if labels.contains(&label) {
            return None;
        }
        labels.push(label);
        for (i, (rect, reference)) in pair.iter().zip(cells).enumerate() {
            if (rect.y - y).abs() > 0.5
                || (rect.x - reference.x).abs() > 0.5
                || (rect.width - reference.width).abs() > 0.5
                || (rect.height - h).abs() > 0.3
            {
                return None;
            }
            for (offset, lo) in [y, y + h].into_iter().enumerate() {
                let value = unique(rect.x, rect.x + rect.width, lo, lo + h)?;
                if !value.parse::<f64>().ok()?.is_finite() {
                    return None;
                }
                entries
                    .get_mut(i * 2 + offset)?
                    .push_str(&format!(" | {label}: {value}"));
            }
        }
    }
    // Keep the printed caption lines that explain the fill and the column aliases.
    let mut lines = spans
        .iter()
        .filter(|s| {
            let b = s.bbox;
            b.x >= area.x - 1.
                && b.x + b.width <= area.x + area.width + 3.
                && (0.0..=area.height * 8.5).contains(&(area.y - b.y))
        })
        .collect::<Vec<_>>();
    lines.sort_by(|a, b| {
        b.bbox
            .y
            .total_cmp(&a.bbox.y)
            .then(a.bbox.x.total_cmp(&b.bbox.x))
    });
    let mut title = String::new();
    let mut last = area.y;
    for span in lines {
        if last - span.bbox.y > area.height * 1.45 {
            break;
        }
        last = span.bbox.y;
        if !title.is_empty() {
            title.push(' ');
        }
        title.push_str(span.text.trim());
        if title.len() > 550 || title.contains(['|', '\n']) {
            return None;
        }
    }
    if !title.to_ascii_lowercase().contains("unfilled") || caption_key(&title) != Some(key) {
        return None;
    }
    entries
        .into_iter()
        .enumerate()
        .map(|(i, fields)| {
            let style = if i % 2 == 0 { "Filled" } else { "Unfilled" };
            let name = headers.get(i / 2)?;
            let text = format!("{title}\n{axis}: {style} {name}{fields}");
            (text.len() <= MAX_ROW_CHARS).then_some(TextBlock {
                kind: BlockKind::PairedRow,
                text,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_oxide::elements::PathOperation::{LineTo, MoveTo};
    #[test]
    fn paired_rows_require_all_cells_and_uniform_bands() {
        let span = |t: &str, x, y, w| TextSpan {
            text: t.into(),
            bbox: Rect::new(x, y, w, 8.),
            ..Default::default()
        };
        let caption = "Table 2: Shaded and unfilled groups.";
        let mut spans = vec![
            span(caption, 0., 10., 120.),
            span("Cities", 3., 78., 32.),
            span("Max", 50., 75., 14.),
            span("Min", 90., 75., 14.),
        ];
        let mut paths = vec![];
        for y in [29., 72., 95.] {
            paths.push(PathContent::from_operations(vec![
                MoveTo(0., y),
                LineTo(120., y),
            ]));
        }
        for (y, label) in [(50., "East"), (30., "West")] {
            spans.push(span(label, 3., y + 8., 15.));
            for x in [40., 80.] {
                let mut p =
                    PathContent::from_operations(vec![MoveTo(x, y), LineTo(x + 40., y + 10.)]);
                p.fill_color = p.stroke_color;
                paths.push(p);
                spans.push(span("1.5", x + 5., y + 3., 10.));
                spans.push(span("2.1", x + 5., y + 13., 10.));
            }
        }
        let rows = recover(&spans, &paths, caption).unwrap();
        assert_eq!(rows.len(), 4);
        assert!(
            rows[0]
                .text
                .ends_with("Cities: Filled Max | East: 1.5 | West: 1.5")
        );
        spans.pop();
        assert!(recover(&spans, &paths, caption).is_none());
    }
}
