//! Deterministic synthetic PDFs for ingestion tests.

use std::fs::{self, File};
use std::io::{self, BufWriter, Cursor, Read, Seek, Write};
use std::path::Path;

const PAGE_LIMIT: usize = 500;
const FILE_LIMIT_BYTES: u64 = 50 * 1024 * 1024;

const OVERSIZED_PAGE: PageContent<'static> = PageContent {
    bytes: b"BT /F1 12 Tf 72 720 Td (OVERSIZED PDF) Tj ET\n",
    padding: FILE_LIMIT_BYTES,
};

// Precomputed Standard Security revision 2 values for the synthetic user
// password "paper-graph-fixture" and owner password "paper-graph-fixture-owner".
const ENCRYPTED_FILE_ID: &str = "70617065722d67726170682d70646621";
const ENCRYPTION_DICTIONARY: &[u8] = b"<< /Filter /Standard /V 1 /R 2 /Length 40 /P -4
   /O <86afd21ea279070eaa01ea2394080eb3f6805e893b47aca7b0f32186473dcb9e>
   /U <434ac5be2558432c52b84e483b4dcf6a6fbbcba51f8a96703d9278449fe98d39> >>";
// RC4 ciphertext for the content stream at object 5, generation 0.
const ENCRYPTED_STREAM: &[u8] = b"\x7a\xbf\x0e\x58\x30\x1d\xf1\xda\x0a\x47\x16\xd7\x22\x4f\xc6\x1f\
    \xbe\xcd\x9c\x59\xff\x50\x47\xb5\x07\x8e\x1c\x3b\x41\x4a\xf8\xf6\
    \x4e\xbf\x1b\xe7\x27\xdf\xbb\xa5\x54\x6e\x32\xf4\xf1\x76\x63\xf9\
    \x6b\x2c\x29\xa3\xe9\x8c\x4b\x4f\x57";

/// Generates the ignored PDFs, or regenerates the encrypted sample on request.
///
/// # Errors
///
/// Returns an I/O error if a fixture directory or file cannot be created or written.
pub(super) fn generate(workspace_root: &Path, encrypted_sample: bool) -> io::Result<()> {
    let fixture_root = workspace_root.join("fixtures/pdf");
    if encrypted_sample {
        fs::create_dir_all(&fixture_root)?;
        return write_file(
            &fixture_root.join("encrypted.pdf"),
            &[PageContent::new(ENCRYPTED_STREAM)],
            true,
        );
    }

    let generated = fixture_root.join("generated");
    fs::create_dir_all(&generated)?;

    let first_page = text_column(
        72,
        720,
        &[
            "Introduction",
            "PAGE ONE ALPHA introduces the synthetic study.",
            "The fixture includes literal (parentheses) and a backslash \\.",
        ],
    )?;
    let second_page = text_column(72, 720, &["PAGE TWO BETA describes the synthetic method."])?;
    let third_page = text_column(
        72,
        720,
        &[
            "PAGE THREE GAMMA concludes the synthetic study.",
            "References",
            "[1] Synthetic Alpha. doi:10.99999/synthetic-alpha",
            "[2] Synthetic Beta. arXiv:9912.99999",
        ],
    )?;
    let mut valid = Cursor::new(Vec::new());
    write_pdf(
        &mut valid,
        &[
            PageContent::new(&first_page),
            PageContent::new(&second_page),
            PageContent::new(&third_page),
        ],
        false,
    )?;
    let valid = valid.into_inner();
    fs::write(generated.join("valid-3pages.pdf"), &valid)?;
    let caption = include_str!("../../fixtures/grounding/agentic/sources/caption.md").trim();
    let caption_page = text_column(72, 720, &[caption])?;
    write_file(
        &generated.join("first-answer.pdf"),
        &[PageContent::new(&caption_page)],
        false,
    )?;
    let (truncated, _) = valid.split_at(valid.len() / 2);
    fs::write(generated.join("truncated.pdf"), truncated)?;

    // A two-line printed title with an unrelated running header and no PDF metadata.
    let mut titled_page = b"BT /F1 12 Tf 72 752 Td (Research notes) Tj ET\n\
        BT /F1 24 Tf 72 710 Td (Learning from) Tj ET\n\
        BT /F1 24 Tf 72 682 Td (Small Data) Tj ET\n"
        .to_vec();
    titled_page.extend(text_column(
        72,
        640,
        &[
            "Avery Example and Sam Example",
            "Abstract",
            "This synthetic study compares approaches to learning from limited observations.",
            "We describe the method and discuss the results in this fixture.",
        ],
    )?);
    write_file(
        &generated.join("paper-title.pdf"),
        &[PageContent::new(&titled_page)],
        false,
    )?;

    let mut columns = text_column(
        72,
        720,
        &[
            "LEFT COLUMN FIRST",
            "Alpha starts the left column.",
            "Beta follows in the left column.",
            "Gamma ends the left column.",
        ],
    )?;
    columns.extend(text_column(
        330,
        720,
        &[
            "RIGHT COLUMN SECOND",
            "Delta starts the right column.",
            "Epsilon follows in the right column.",
            "Zeta ends the right column.",
        ],
    )?);
    write_file(
        &generated.join("two-column.pdf"),
        &[PageContent::new(&columns)],
        false,
    )?;
    write_file(
        &generated.join("no-text-layer.pdf"),
        &[
            PageContent::new(b"0 g 72 700 100 20 re f\n"),
            PageContent::new(b"0.5 g 72 600 200 100 re f\n"),
        ],
        false,
    )?;
    fs::write(
        generated.join("malformed.pdf"),
        b"%PDF-1.7\n1 0 obj\n?broken!\nxref\nnonsense\nstartxref\n9\n%%EOF\n",
    )?;
    write_file(
        &generated.join("over-500-pages.pdf"),
        &[PageContent::new(b"BT /F1 12 Tf 72 720 Td (LIMIT PAGE) Tj ET\n"); PAGE_LIMIT + 1],
        false,
    )?;
    write_file(&generated.join("over-50mb.pdf"), &[OVERSIZED_PAGE], false)
}

fn text_column(x: i32, top: i32, lines: &[&str]) -> io::Result<Vec<u8>> {
    let mut operators = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let y = top - 22 * index as i32;
        write!(operators, "BT /F1 12 Tf {x} {y} Td (")?;
        for byte in line.bytes() {
            if matches!(byte, b'(' | b')' | b'\\') {
                operators.push(b'\\');
            }
            operators.push(byte);
        }
        operators.extend_from_slice(b") Tj ET\n");
    }
    Ok(operators)
}

#[derive(Clone, Copy)]
struct PageContent<'a> {
    bytes: &'a [u8],
    padding: u64,
}

impl<'a> PageContent<'a> {
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, padding: 0 }
    }

    fn stream_length(&self) -> u64 {
        self.bytes.len() as u64 + self.padding
    }

    fn write_stream(&self, output: &mut impl Write) -> io::Result<()> {
        writeln!(output, "<< /Length {} >>\nstream", self.stream_length())?;
        output.write_all(self.bytes)?;
        // Whitespace is valid in a content stream. Copy it without allocating the full stream.
        io::copy(&mut io::repeat(b' ').take(self.padding), output)?;
        output.write_all(b"\nendstream")
    }
}

fn write_file(path: &Path, pages: &[PageContent<'_>], encrypted: bool) -> io::Result<()> {
    write_pdf(BufWriter::new(File::create(path)?), pages, encrypted)
}

fn write_pdf(
    output: impl Write + Seek,
    pages: &[PageContent<'_>],
    encrypted: bool,
) -> io::Result<()> {
    let mut pdf = PdfWriter::new(output)?;
    // Objects 1–3 are the catalog, the page tree root, and the shared Helvetica font.
    // Pages and their respective content streams are allocated in pairs starting at 4.
    pdf.object(|output| output.write_all(b"<< /Type /Catalog /Pages 2 0 R >>"))?;
    pdf.object(|output| {
        write!(output, "<< /Type /Pages /Count {} /Kids [", pages.len())?;
        for (index, _) in pages.iter().enumerate() {
            write!(output, " {} 0 R", 4 + 2 * index)?;
        }
        output.write_all(b" ] >>")
    })?;
    pdf.object(|output| {
        output.write_all(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
    })?;
    for (index, page) in pages.iter().enumerate() {
        let stream_id = 5 + 2 * index;
        pdf.object(|output| {
            write!(
                output,
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
                 /Resources << /Font << /F1 3 0 R >> >> /Contents {stream_id} 0 R >>"
            )
        })?;
        pdf.object(|output| page.write_stream(output))?;
    }
    let encryption_id = if encrypted {
        Some(pdf.object(|output| output.write_all(ENCRYPTION_DICTIONARY))?)
    } else {
        None
    };
    pdf.finish(encryption_id)
}

struct PdfWriter<W> {
    output: W,
    offsets: Vec<u64>,
}

impl<W: Write + Seek> PdfWriter<W> {
    fn new(mut output: W) -> io::Result<Self> {
        output.write_all(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n")?;
        Ok(Self {
            output,
            offsets: Vec::new(),
        })
    }

    fn object(&mut self, write_body: impl FnOnce(&mut W) -> io::Result<()>) -> io::Result<usize> {
        let number = self.offsets.len() + 1;
        self.offsets.push(self.output.stream_position()?);
        writeln!(self.output, "{number} 0 obj")?;
        write_body(&mut self.output)?;
        self.output.write_all(b"\nendobj\n")?;
        Ok(number)
    }

    fn finish(mut self, encryption_id: Option<usize>) -> io::Result<()> {
        let xref_offset = self.output.stream_position()?;
        let size = self.offsets.len() + 1;
        writeln!(self.output, "xref\n0 {size}\n0000000000 65535 f ")?;
        for offset in self.offsets {
            writeln!(self.output, "{offset:010} 00000 n ")?;
        }

        write!(self.output, "trailer\n<< /Size {size} /Root 1 0 R")?;
        if let Some(id) = encryption_id {
            write!(
                self.output,
                " /Encrypt {id} 0 R /ID [<{ENCRYPTED_FILE_ID}> <{ENCRYPTED_FILE_ID}>]"
            )?;
        }
        writeln!(self.output, " >>\nstartxref\n{xref_offset}\n%%EOF")?;
        self.output.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error;

    #[test]
    fn writes_cross_references_at_byte_offsets() -> Result<(), Box<dyn Error>> {
        let mut pdf = Cursor::new(Vec::new());
        write_pdf(&mut pdf, &[PageContent::new(b"0 g 1 2 3 4 re f\n")], false)?;
        let bytes = pdf.into_inner();
        let text = String::from_utf8_lossy(&bytes);
        let (_, startxref) = text.rsplit_once("startxref\n").ok_or("missing startxref")?;
        let (offset, _) = startxref.split_once('\n').ok_or("missing xref offset")?;
        let xref = std::str::from_utf8(
            bytes
                .get(offset.parse::<usize>()?..)
                .ok_or("bad xref offset")?,
        )?;
        let mut lines = xref.lines();
        assert_eq!(lines.next(), Some("xref"));
        assert_eq!(lines.next(), Some("0 6"));
        assert_eq!(lines.next(), Some("0000000000 65535 f "));

        for number in 1..=5 {
            let entry = lines.next().ok_or("missing xref entry")?;
            let (offset, status) = entry.split_once(' ').ok_or("malformed xref entry")?;
            assert_eq!(offset.len(), 10);
            assert_eq!(status, "00000 n ");
            let object = bytes
                .get(offset.parse::<usize>()?..)
                .ok_or("bad object offset")?;
            assert!(object.starts_with(format!("{number} 0 obj\n").as_bytes()));
        }

        assert!(xref.contains("trailer\n<< /Size 6 /Root 1 0 R >>"));
        Ok(())
    }

    #[test]
    fn escapes_pdf_literal_string_delimiters() -> io::Result<()> {
        assert_eq!(
            text_column(10, 20, &[r"A (B) \ C"])?,
            b"BT /F1 12 Tf 10 20 Td (A \\(B\\) \\\\ C) Tj ET\n"
        );
        Ok(())
    }

    #[test]
    fn padded_stream_declares_all_bytes_and_exceeds_the_file_limit_at_full_size() -> io::Result<()>
    {
        let mut output = Vec::new();
        PageContent {
            bytes: b"q Q\n",
            padding: 7,
        }
        .write_stream(&mut output)?;
        assert_eq!(output, b"<< /Length 11 >>\nstream\nq Q\n       \nendstream");
        assert!(OVERSIZED_PAGE.stream_length() > 52_428_800);
        Ok(())
    }
}
