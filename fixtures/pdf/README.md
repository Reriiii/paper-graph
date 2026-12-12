# Synthetic PDF fixtures

These PDFs are generated for paper-graph. They contain synthetic text and drawings,
with no third-party documents, images, or embedded fonts. The text uses the PDF
standard Helvetica font by name. The DOI and arXiv identifiers are fixture values.

Run `cargo xtask fixtures` from the workspace to regenerate these files in
`fixtures/pdf/generated/`. The directory is git-ignored because it is reproducible
and includes a file larger than 50 MiB.

| File | Contents |
| --- | --- |
| `valid-3pages.pdf` | Page 1 has `Introduction` and `PAGE ONE ALPHA`, page 2 has `PAGE TWO BETA`, and page 3 has `PAGE THREE GAMMA` followed by `References`. The reference entries contain `10.99999/synthetic-alpha` and `9912.99999`. |
| `two-column.pdf` | One page with `LEFT COLUMN FIRST` and `RIGHT COLUMN SECOND` and distinct text in each column. |
| `no-text-layer.pdf` | Two pages made up of vector rectangles. |
| `truncated.pdf` | The first half of `valid-3pages.pdf`, ending before the cross-reference table and trailer. |
| `malformed.pdf` | A PDF header followed by a broken object and cross-reference table. |
| `over-500-pages.pdf` | 501 pages, each containing `LIMIT PAGE`. |
| `over-50mb.pdf` | A valid single-page PDF over 52,428,800 bytes with uncompressed whitespace padding in its content stream. |

`fixtures/pdf/encrypted.pdf` is the small checked-in sample for the encrypted-PDF
error case. It uses the Standard Security Handler (revision 2) with the non-empty
user password `paper-graph-fixture`. Run `cargo xtask fixtures --encrypted-sample`
to regenerate that file explicitly.
