# Compare a result across two papers

Use this guide when two papers report scores for the same benchmark. You can check both reports and save a note without a model.

## Put both papers in one topic

1. Open the topic. In **Sources**, expand **Add papers**.
2. Drop both PDFs into the upload area. If you have an identifier instead, enter it in **Import DOI or arXiv ID** and select **Import**.
3. If the paper already belongs to another topic, select **Reuse in this topic**.
4. Wait until both papers show **Ready**. If either paper shows **Metadata only**, [attach its PDF](troubleshooting.md#the-paper-shows-metadata-only).

## Find the two reports

1. Open **Graph** and select **Evidence**.
2. In **Evidence search**, enter the dataset name or metric as the authors spell it. Select **Search**.
3. Under **Evidence connections**, select the dataset or metric to narrow the results.
4. Under **Cross-paper results**, find the row for that dataset and metric. Open the source link under **First report**. Repeat for **Second report**.

If the table has no matching row, check each paper separately. Open **Search** under **Tools**. Choose **Keyword only** and select one paper under **Filters**. Search for the metric, then repeat with the other paper. Open each result by its title.

## Check the comparison

Read the table headings, captions, and footnotes on both pages. Record the value, unit, method, dataset split, and page for each paper.

| If **Relationship** shows | What to check |
| --- | --- |
| **Matching reported value** or **Different reported values** | Confirm that both papers use the same metric definition and test conditions. |
| **Different methods** or **Different conditions** | Name the difference alongside each score. Check whether both reports answer your question. |
| **Comparison context incomplete** | Look in the methods section for the missing detail. If you cannot verify it, leave the comparison open. |

For example, suppose one paper reports 91% accuracy on a validation set. The other reports 89% on a test set. Record both scores with their splits. The two scores alone cannot establish which method performs better on the test set.

## Save the result

Open **Notes** and select **New note**. Give the note a title. Include both paper titles, the page numbers, and any differences that limit the comparison. Select **Save note**.

## Ask Chat to draft the comparison

If you have [configured a model](../README.md#model-setup), you can also request a cited draft.

1. In **Sources**, check the two papers. Confirm that the question box shows **2 sources**.
2. Replace the dataset and metric in this question with the names in your papers.

   > What accuracy does each paper report on the CIFAR-10 test set? Cite each value. Identify the method and flag any missing split or test condition.

3. Select each citation to read the passage beside the answer. Use **Open PDF** to check the original table.
4. If both sources support the draft, select **Save as note** on the answer. Look for **Saved in Notes.**

If Chat omits one result, [check which passages it could use](why-chat-declines.md).
