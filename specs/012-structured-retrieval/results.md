# Release 6 first benchmark

MMLongBench-Doc question 436 asks how many more QA pairs SnapNTell has than ViQuAE. The previous baseline could retrieve page 5 but abstained.

The new extractor recovers two labelled rows from Table 1 on PDF page 5. It uses the original text positions to distinguish Unique Entities, QA Pairs, and Images. The notebook looks up both operands in the scoped passage index and checks that both cells belong to the same table and metric. It reports **71,980** from **75,680** and **3,700** with both row citations on page 5.

The saved run used local embeddings and completed while the generation server was offline. Its artifacts are in `data/benchmarks/release-6/snapntell-structured/`.

## Original survey chart

Question 174 asks which country had the highest percentage of respondents for whom traditional values mean a lot. Both arms used an extraction window from original PDF page 11, retaining that original page number. The baseline used the OCR regions without chart rows. It answered Oman and flagged incomplete evidence. The final extractor matched the two printed series to their legend colors and verified complementary values for all 19 plotted categories. The first series has Oman at 60%, with Egypt, Qatar, and UAE next at 57%. These values agree with the rendered source.

The notebook selected the matching chart series and returned **Oman, at 60%**, citing original PDF page **11**. The answer was computed from the chart evidence without a generation call. This is a page-supplied test. It verifies extraction, evidence selection, calculation, and citation provenance on the original page. Full 45-page scan ingestion is tracked under Release 5.

## Matched control

The fixed control cohort contains seven whole-document questions covering native text, charts, tables, and a figure. Both runs used Qwen2.5-7B and Qwen3-Embedding-0.6B. The control baseline includes the previously shipped SnapNTell fix.

| Measure | Before chart change | After chart change |
|---|---:|---:|
| Correct answers by manual review | 1/7 | 1/7 |
| Retrieved every annotated page | 7/7 | 7/7 |
| Cited at least one annotated page | 3/7 | 3/7 |
| Abstentions | 4/7 | 4/7 |

All seven cases retained the same retrieved pages, citation pages, and outcomes. The figure response changed phrasing and was incorrect in both runs. The control shows no observed regression on this cohort. It does not establish a benchmark-wide gain. This release prioritizes supported table operands and chart series in scoped lookups. General cross-encoder reranking remains untested.

The two targeted acceptance checks and matched control passed, so Release 7 can proceed. Visual parsing currently supports a narrow chart layout with two aligned percentage series. The low absolute control score remains visible as a baseline for future work.

Artifacts under `data/benchmarks/release-6/` include `survey-before-original/`, `survey-after-original/`, `survey-structured-original.json`, `matched-before/`, `matched-after/`, and `paired-native.json`. All evaluation calls used local services.
