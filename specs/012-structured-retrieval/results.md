# Release 6 first benchmark

MMLongBench-Doc question 436 asks how many more QA pairs SnapNTell has than ViQuAE. The previous baseline could retrieve page 5 but abstained.

The new extractor recovers two labelled rows from Table 1 on PDF page 5. It uses the original text positions to distinguish Unique Entities, QA Pairs, and Images. The notebook looks up both operands in the scoped passage index and checks that both cells belong to the same table and metric. It reports **71,980** from **75,680** and **3,700** with both row citations on page 5.

The saved run used local embeddings and completed while the generation server was offline. Its artifacts are in `data/benchmarks/release-6/snapntell-structured/`. The survey chart and matched-cohort screening remain open.
