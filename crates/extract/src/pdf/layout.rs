//! Page-local captions and table rows for grounded retrieval.

use pdf_oxide::{
    PdfDocument,
    geometry::Rect,
    layout::TextSpan,
    structure::table_extractor::{Table, TableRow},
};

use super::{BlockKind, TextBlock};
mod banded;
mod numeric;
mod paired;

const MAX_ROWS: usize = 48;
const MAX_COLUMNS: usize = 16;
const MAX_ROW_CHARS: usize = 1200;

pub(super) fn caption_kind(line: &str) -> Option<BlockKind> {
    let (kind, _) = caption_parts(line)?;
    Some(BlockKind::Caption {
        table: kind.eq_ignore_ascii_case("table"),
    })
}

pub(super) fn caption_key(line: &str) -> Option<String> {
    let (kind, label) = caption_parts(line)?;
    domain::dto::visual_caption_key(kind, label)
}

fn caption_parts(line: &str) -> Option<(&str, &str)> {
    let (keyword, rest) = line.split_once(' ')?;
    let rest = rest.trim_start();
    let label = rest
        .split(|ch: char| ch.is_whitespace() || matches!(ch, ':' | '–' | '—'))
        .next()?;
    domain::dto::visual_caption_key(keyword, label)?;
    let tail = rest.get(label.len()..)?.trim_start();
    if !(label.ends_with('.') || tail.starts_with([':', '–', '—'])) {
        return None;
    }
    let description = tail.trim_start_matches([':', '–', '—']).trim();
    (!description.is_empty()).then_some((keyword, label))
}

pub(crate) fn page_table_rows(
    pdf: &PdfDocument,
    page: usize,
    blocks: &[TextBlock],
) -> Vec<TextBlock> {
    let captions: Vec<_> = blocks
        .iter()
        .filter(|block| {
            matches!(block.kind, BlockKind::Caption { table: true })
                || (block.kind == BlockKind::Body
                    && block.text.len() <= 260
                    && caption_key(&block.text).is_some_and(|key| key.starts_with("table ")))
        })
        .collect();
    let tables = if captions.is_empty() {
        Vec::new()
    } else {
        pdf.extract_tables(page).unwrap_or_default()
    };
    let grids: Vec<_> = tables.iter().filter(|table| table.is_real_grid()).collect();
    let mut rows = Vec::new();
    if let ([caption], [grid]) = (captions.as_slice(), grids.as_slice()) {
        rows = labelled_rows(&caption.text, grid);
    }
    let regular = rows.len();
    if regular == 0
        && !captions.is_empty()
        && let Ok(spans) = pdf.extract_spans(page)
        && spans.len() <= 8_000
    {
        rows.extend(
            grids
                .iter()
                .filter_map(|grid| grid.bbox)
                .flat_map(|bounds| positioned_count_rows(&spans, bounds))
                .take(MAX_ROWS),
        );
        let mut paths = None;
        for caption in captions.iter().take(16) {
            let Some(key) = caption_key(&caption.text) else {
                continue;
            };
            if rows
                .iter()
                .any(|r| caption_key(&r.text).as_ref() == Some(&key))
            {
                continue;
            }
            let mut found = numeric::rows(&spans, &caption.text);
            if found.is_empty() {
                let paths =
                    paths.get_or_insert_with(|| pdf.extract_paths(page).unwrap_or_default());
                if paths.len() <= 8000 {
                    found = paired::recover(&spans, paths, &caption.text)
                        .or_else(|| banded::recover(&spans, paths, &caption.text))
                        .unwrap_or_default();
                }
            }
            if rows.len() + found.len() <= MAX_ROWS {
                rows.extend(found);
            }
        }
    }
    if std::env::var_os("PG_LAYOUT_COUNTS").is_some() {
        use std::io::Write;
        let series = blocks
            .iter()
            .filter(|b| b.kind == BlockKind::ChartSeries)
            .count();
        let _ = writeln!(
            std::io::stderr().lock(),
            "pg-layout {} {} {} {} {} {}",
            page + 1,
            captions.len(),
            grids.len(),
            regular,
            rows.len() - regular,
            series
        );
    }
    rows
}

// A partial grid can omit the first column and header even when their text is present.
// Use the grid only to bound the search. Trust the original span coordinates for cells.
fn positioned_count_rows(spans: &[TextSpan], grid: Rect) -> Vec<TextBlock> {
    if ![grid.x, grid.y, grid.width, grid.height]
        .into_iter()
        .all(f32::is_finite)
        || grid.width <= 0.0
        || grid.height <= 0.0
    {
        return Vec::new();
    }
    let spans: Vec<_> = spans
        .iter()
        .filter(|span| {
            let r = span.bbox;
            [r.x, r.y, r.width].into_iter().all(f32::is_finite)
                && r.width > 0.0
                && (grid.x - 2.0..=grid.x + grid.width + 2.0).contains(&r.x)
        })
        .collect();
    let mut headers = spans.iter().copied().filter(|span| {
        span.text.trim().eq_ignore_ascii_case("dataset")
            && (0.0..=22.0).contains(&(span.bbox.y - grid.y - grid.height))
            && (span.bbox.x - grid.x).abs() < 16.0
    });
    let Some(header) = headers.next() else {
        return Vec::new();
    };
    if headers.next().is_some() {
        return Vec::new();
    }
    let mut captions = spans.iter().copied().filter(|span| {
        (0.0..=48.0).contains(&(span.bbox.y - header.bbox.y))
            && (span.bbox.x - grid.x).abs() < 16.0
            && caption_kind(span.text.trim()) == Some(BlockKind::Caption { table: true })
            && span.text.chars().take(181).count() <= 180
    });
    let Some(caption) = captions.next() else {
        return Vec::new();
    };
    if captions.next().is_some() {
        return Vec::new();
    }
    let mut columns: Vec<_> = spans
        .iter()
        .copied()
        .filter(|span| {
            (span.bbox.y - header.bbox.y).abs() <= 1.0
                && span.bbox.x > header.bbox.x + header.bbox.width
        })
        .collect();
    columns.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
    if columns.len() > MAX_COLUMNS
        || columns
            .windows(2)
            .any(|pair| pair[0].bbox.x + pair[0].bbox.width > pair[1].bbox.x)
    {
        return Vec::new();
    }
    let Some(first_column) = columns.first() else {
        return Vec::new();
    };
    let counts: Vec<_> = columns
        .iter()
        .copied()
        .filter(|column| {
            matches!(
                column.text.trim().to_ascii_lowercase().as_str(),
                "unique entity"
                    | "unique entities"
                    | "qa pairs"
                    | "images"
                    | "questions"
                    | "answers"
            )
        })
        .collect();
    if counts.is_empty() {
        return Vec::new();
    }
    spans
        .iter()
        .copied()
        .filter(|span| {
            (span.bbox.x - header.bbox.x).abs() <= 2.0
                && span.bbox.x + span.bbox.width < first_column.bbox.x
                && (grid.y - 1.0..=grid.y + grid.height + 1.0).contains(&span.bbox.y)
        })
        .filter_map(|span| {
            let label = span.text.trim();
            let label = label.strip_suffix(" (Ours)").unwrap_or(label);
            if label.len() > 100
                || !label.chars().any(char::is_alphabetic)
                || !label
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '.'))
            {
                return None;
            }
            let mut fields = Vec::new();
            for column in &counts {
                let left = column.bbox.x - 2.0;
                let right = column.bbox.x + column.bbox.width + 2.0;
                let mut values = spans.iter().copied().filter(|candidate| {
                    let center = candidate.bbox.x + candidate.bbox.width / 2.0;
                    (left..=right).contains(&center)
                        && (candidate.bbox.y - span.bbox.y).abs() <= 1.0
                });
                let Some(value) = values.next() else {
                    continue;
                };
                if values.next().is_some() {
                    return None;
                }
                let value = value.text.trim();
                if value.as_bytes().first().is_some_and(u8::is_ascii_digit)
                    && value.bytes().all(|b| b.is_ascii_digit() || b == b',')
                {
                    let key = match column.text.trim() {
                        "Unique Entity" => "Unique Entities",
                        key => key,
                    };
                    fields.push(format!("{key}: {value}"));
                }
            }
            (!fields.is_empty()).then(|| TextBlock {
                text: format!(
                    "{}\nDataset: {label} | {}",
                    caption.text.trim(),
                    fields.join(" | ")
                ),
                kind: BlockKind::TableRow,
            })
        })
        .take(MAX_ROWS)
        .collect()
}

fn regular_cells(row: &TableRow, columns: usize) -> bool {
    row.cells.len() == columns
        && row
            .cells
            .iter()
            .all(|cell| cell.colspan == 1 && cell.rowspan == 1)
}

fn labelled_rows(caption: &str, table: &Table) -> Vec<TextBlock> {
    if !(2..=MAX_COLUMNS).contains(&table.col_count) || table.rows.len() > MAX_ROWS + 1 {
        return Vec::new();
    }
    let Some((header, rows)) = table.rows.split_first() else {
        return Vec::new();
    };
    if !header.is_header
        || !regular_cells(header, table.col_count)
        || header
            .cells
            .iter()
            .skip(1)
            .any(|cell| cell.text.trim().is_empty())
        || rows
            .iter()
            .any(|row| row.is_header || !regular_cells(row, table.col_count))
    {
        return Vec::new();
    }
    let normal = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let caption = caption.chars().take(180).collect::<String>();
    let headers: Vec<_> = header.cells.iter().map(|cell| normal(&cell.text)).collect();
    rows.iter()
        .filter_map(|row| {
            let terms: Vec<_> = headers
                .iter()
                .zip(&row.cells)
                .filter_map(|(label, cell)| {
                    let value = normal(&cell.text);
                    if value.is_empty() {
                        None
                    } else if label.is_empty() {
                        Some(value)
                    } else {
                        Some(format!("{label}: {value}"))
                    }
                })
                .collect();
            if terms.len() < 2 {
                return None;
            }
            let text = format!("{caption}\n{}", terms.join(" | "));
            (text.chars().take(MAX_ROW_CHARS + 1).count() <= MAX_ROW_CHARS).then_some(TextBlock {
                text,
                kind: BlockKind::TableRow,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_oxide::structure::table_extractor::TableCell;

    #[test]
    fn recovers_count_headers_from_positioned_spans_and_rejects_colliding_cells() {
        let span = |text: &str, x, y, width| TextSpan {
            text: text.into(),
            bbox: Rect::new(x, y, width, 7.0),
            ..Default::default()
        };
        let grid = Rect::new(70.0, 100.0, 280.0, 28.0);
        let mut spans = vec![
            span("Table 1: Comparison", 70.0, 155.0, 100.0),
            span("Dataset", 76.0, 133.0, 24.0),
            span("Unique Entity", 200.0, 133.0, 44.0),
            span("QA Pairs", 252.0, 133.0, 29.0),
            span("Example (Ours)", 76.0, 119.0, 57.0),
            span("7,568", 211.0, 119.0, 18.0),
            span("75,680", 255.0, 119.0, 20.0),
        ];
        let rows = positioned_count_rows(&spans, grid);
        assert_eq!(rows.len(), 1);
        assert!(rows.iter().any(|row| row.text == "Table 1: Comparison\nDataset: Example | Unique Entities: 7,568 | QA Pairs: 75,680"));
        spans.push(span("3700", 256.0, 119.0, 19.0));
        assert!(positioned_count_rows(&spans, grid).is_empty());
        spans.pop();
        spans.push(span("Table 2: Other comparison", 70.0, 163.0, 110.0));
        assert!(positioned_count_rows(&spans, grid).is_empty());
    }

    fn row(header: bool, values: &[&str]) -> TableRow {
        TableRow {
            is_header: header,
            cells: values
                .iter()
                .map(|text| TableCell {
                    text: (*text).into(),
                    spans: vec![],
                    colspan: 1,
                    rowspan: 1,
                    mcids: vec![],
                    bbox: None,
                    is_header: header,
                })
                .collect(),
        }
    }

    #[test]
    fn detects_caption_but_keeps_body_mentions_as_prose() {
        assert_eq!(
            caption_kind("Table 3: Difficulty by dataset"),
            Some(BlockKind::Caption { table: true })
        );
        assert_eq!(
            caption_kind("Fig. S2. Failure examples"),
            Some(BlockKind::Caption { table: false })
        );
        assert_eq!(caption_kind("Table 3 reports the results."), None);
    }

    #[test]
    fn associates_every_value_with_its_own_column_and_rejects_ambiguous_rows() {
        let mut table = Table {
            rows: vec![
                row(true, &["Model", "N1", "N3"]),
                row(false, &["Cedar", "83.00", "34.08"]),
                row(false, &["Juniper", "", "24.04"]),
            ],
            col_count: 3,
            has_header: true,
            bbox: None,
        };
        let rows = labelled_rows("Table 3: Nesting depth", &table);
        assert_eq!(
            rows.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(),
            [
                "Table 3: Nesting depth\nModel: Cedar | N1: 83.00 | N3: 34.08",
                "Table 3: Nesting depth\nModel: Juniper | N3: 24.04",
            ]
        );
        if let Some(cell) = table.rows.last_mut().and_then(|row| row.cells.last_mut()) {
            cell.colspan = 2;
        }
        assert!(labelled_rows("Table 3: Nesting depth", &table).is_empty());
    }
}
