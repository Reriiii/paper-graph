# Decisions

Use a portable directory so a reader can run the existing server without Rust. Avoid bundling a checkout or recursively copying output directories which may contain private files. A separate installer would add signing and platform dependencies.

The existing send action retains drafts and reconciles receipts. Use its guards for retries. Show saved failures with their last recorded stage. Keep network interruption visible until the saved result has been checked. The existing Settings page can probe providers on demand.
