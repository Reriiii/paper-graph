# Grounded answer reliability

## User scenarios and testing

### US1 (P1) Trust the answer to the question asked
As a researcher I need an answer about the named subject in the requested form. A cited unrelated person, wrong category, or binary reply to a request for a number must not pass as a complete answer. Preserve a supported answer when only a spurious leading yes/no is wrong. Allow actual binary questions and grounded partial answers.

### US2 (P1) Diagnose failures without exposing private documents
As an evaluator I need to separate empty evidence, explicit refusal, rejected drafts and successful answers, including recovery attempts. Preserve original predictions and keep production diagnostics free of private text.

### US3 (P1) Measure evidence and answer quality
As an evaluator I need source ranges and ranks retained separately per attempt. Export numeric and multipart answers without silently dropping later supported items. Report broad page overlap separately from precise localization. Keep the previous scoring protocol usable.

## Requirements and edge cases
Researchers must not be pointed to intervening pages without text. New passages must stay within two consecutive physical pages, while preserving two-page continuations and Unicode source offsets. Existing indexed documents remain untouched.
Keep existing budgets, scope checks, citations and explicit abstentions. Do not generate a number from an unrelated passage. Never use gold answers for prediction. Missing documents, empty context, invalid citations, mixed-language text, ambiguous bindings and multiple items need explicit handling. Avoid logging user content.

## Success criteria
Offline regressions cover wrong-subject, wrong-form, supported and out-of-scope cases. Evaluate saved outputs and report both improvements and losses. Distinguish live results from replay. All workspace quality gates must pass.

## Assumptions
Start with the existing text and visual providers. Benchmarks are public document diagnostics. No provider or model switch, no external inference, no access to private notebooks.
