# Checks
Use cargo xtask check and cargo leptos build. Use a public test topic in headless Playwright. Exercise each picker, Auto, manual selection, indexing notice dismissal, keyboard navigation, mobile layout and Activity.

## Browser checks

1. Work in an isolated copy of a topic containing a single selected public paper. Open Retrieval. Verify that opening the overview sends no model checks and that opening Embedding triggers only its four probes.
2. Select an embedding without a prepared index. Delay the count response and confirm the UI shows a pending check instead of the previous count. Confirm is disabled while the count loads. Dismiss the notice, click **Confirm** and verify that a new tab still requires explicit preparation.
   Close the dialog. Click **Prepare index** in the composer and verify that **Chat settings** opens without any provider checks or indexing requests. Choose **Embedding** to reach the preparation button. Repeat with a ready index using **Retrieval**.
3. Return to Auto. Send a question, inspect the answer and citation, then pin a second reader with **Confirm** and repeat. Compare the selected reader, embedding and reranker in Activity.
4. Change reviewer, synthesis and reranking. Reset chat, inspect the OCR installation, toggle native-only mode, and restore the original OCR preference. Close with Escape and check the trigger regains focus.
5. Check for horizontal overflow at 320 and 390 pixels. Verify that the browser console has no errors.
6. For each role and OCR, select another option and verify the list remains open. Cancel, go back, close or press Escape and check the saved selection. Confirm a different option, reopen and verify persistence. Confirming an embedding must never send passages. Only the separate preparation button may do so.
