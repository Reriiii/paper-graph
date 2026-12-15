//! Page-local captions and table rows for grounded retrieval.

use pdf_oxide::{
    PdfDocument,
    structure::table_extractor::{Table, TableRow},
};

use super::{BlockKind, TextBlock};

const MAX_ROWS: usize = 48;
const MAX_COLUMNS: usize = 16;
const MAX_ROW_CHARS: usize = 1200;

pub(super) fn caption_kind(line: &str) -> Option<BlockKind> {
    let (keyword, rest) = line.split_once(' ')?;
    let table = keyword.eq_ignore_ascii_case("table");
    if !table && !keyword.eq_ignore_ascii_case("figure") && !keyword.eq_ignore_ascii_case("fig.") {
        return None;
    }
    let rest = rest.trim_start();
    let label = rest
        .split(|ch: char| ch.is_whitespace() || matches!(ch, ':' | '–' | '—'))
        .next()?;
    let label_text = label.trim_end_matches('.');
    if label_text.len() > 12
        || !label_text.chars().any(|ch| ch.is_ascii_digit())
        || !label_text
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-'))
    {
        return None;
    }
    let tail = rest.get(label.len()..)?.trim_start();
    if !(label.ends_with('.') || tail.starts_with([':', '–', '—'])) {
        return None;
    }
    let description = tail.trim_start_matches([':', '–', '—']).trim();
    (!description.is_empty()).then_some(BlockKind::Caption { table })
}

pub(crate) fn page_table_rows(
    pdf: &PdfDocument,
    page: usize,
    blocks: &[TextBlock],
) -> Vec<TextBlock> {
    let mut captions = blocks
        .iter()
        .filter(|block| matches!(block.kind, BlockKind::Caption { table: true }));
    let Some(caption) = captions.next() else {
        return Vec::new();
    };
    if captions.next().is_some() {
        return Vec::new();
    }
    let Ok(tables) = pdf.extract_tables(page) else {
        return Vec::new();
    };
    let mut grids = tables.iter().filter(|table| table.is_real_grid());
    let Some(table) = grids.next() else {
        return Vec::new();
    };
    if grids.next().is_some() {
        return Vec::new();
    }
    labelled_rows(&caption.text, table)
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
