//! Recover short URL labels and their enclosing colored rectangles.

use domain::dto::pdf_url_label;
use pdf_oxide::{PdfDocument, geometry::Rect, layout::Color};

use super::{BlockKind, TextBlock};

pub(super) fn extract(pdf: &PdfDocument, page: usize) -> Vec<TextBlock> {
    let (Ok(rectangles), Ok(spans)) = (pdf.extract_rects(page), pdf.extract_spans(page)) else {
        return Vec::new();
    };
    if rectangles.len() > 128 || spans.len() > 2_000 {
        return Vec::new();
    }
    let matches: Vec<_> = spans
        .iter()
        .filter_map(|span| {
            let url = pdf_url_label(span.text.trim())?;
            let mut boxes = rectangles.iter().filter_map(|path| {
                let color = box_color(path.fill_color?)?;
                contains(path.bbox, span.bbox).then_some(color)
            });
            let color = boxes.next()?;
            if boxes.next().is_some() {
                return None;
            }
            Some(TextBlock {
                kind: BlockKind::BoxedUrl,
                text: format!("URL in {color} box:\n{url}"),
            })
        })
        .take(33)
        .collect();
    if matches.len() <= 32 {
        matches
    } else {
        Vec::new()
    }
}

fn contains(outer: Rect, inner: Rect) -> bool {
    (16.0..=2_000.0).contains(&outer.width)
        && (8.0..=500.0).contains(&outer.height)
        && inner.width > 0.0
        && inner.height > 0.0
        && inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width
        && inner.y + inner.height <= outer.y + outer.height
}

fn box_color(Color { r, g, b }: Color) -> Option<&'static str> {
    if ![r, g, b].iter().all(|value| (0.0..=1.0).contains(value)) {
        return None;
    }
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    if max < 0.30 || delta < 0.25 {
        return None;
    }
    let hue = if max == r {
        ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    } * 60.0;
    let color = match hue {
        h if (14.0..51.0).contains(&h) => "orange",
        h if (51.0..76.0).contains(&h) => "yellow",
        h if (76.0..165.0).contains(&h) => "green",
        h if (165.0..195.0).contains(&h) => "cyan",
        h if (195.0..260.0).contains(&h) => "blue",
        h if (260.0..315.0).contains(&h) => "purple",
        h if !(14.0..344.0).contains(&h) => "red",
        _ => return None,
    };
    Some(color)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn only_indexes_urls_inside_unique_colored_rectangles() -> Result<(), Box<dyn std::error::Error>>
    {
        let content = concat!(
            "1 .8 0 rg 10 20 240 45 re f\n",
            "0 1 0 rg 10 100 240 40 re f\n",
            "1 0 0 rg 10 180 240 40 re f\n",
            "0 0 1 rg 10 180 240 40 re f\n",
            "0 g BT /F1 12 Tf 1 0 0 1 20 34 Tm (https://example.org/orange) Tj\n",
            "1 0 0 1 20 114 Tm (https://example.org/green) Tj\n",
            "1 0 0 1 20 194 Tm (https://example.org/overlap) Tj\n",
            "1 0 0 1 20 264 Tm (https://example.org/outside) Tj ET\n"
        );
        let stream = format!(
            "<< /Length {} >>\nstream\n{content}endstream",
            content.len()
        );
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>",
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            &stream,
        ];
        let mut bytes = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            offsets.push(bytes.len());
            writeln!(bytes, "{} 0 obj\n{object}\nendobj", index + 1)?;
        }
        let xref = bytes.len();
        writeln!(bytes, "xref\n0 6\n0000000000 65535 f ")?;
        for offset in offsets {
            writeln!(bytes, "{offset:010} 00000 n ")?;
        }
        writeln!(
            bytes,
            "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
        )?;
        let pdf = PdfDocument::from_bytes(bytes)?;
        let mut results: Vec<_> = extract(&pdf, 0)
            .into_iter()
            .map(|block| block.text)
            .collect();
        results.sort();
        assert_eq!(
            results,
            [
                "URL in green box:\nhttps://example.org/green",
                "URL in orange box:\nhttps://example.org/orange",
            ]
        );
        Ok(())
    }
}
