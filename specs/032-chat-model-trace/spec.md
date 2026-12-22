# Chat model selection and answer activity

## User scenarios and testing
### US1 (P1) Choose the model for a question
From the composer, choose an available model and ask a question. The choice survives a reload in the same topic and tab. Change it for a follow-up without changing the workspace default, source selection, or earlier answers.

### US2 (P1) Inspect live and saved activity
Expand the status during a response to see the actual processing steps in order and elapsed time. On completion see a compact summary above the answer, expand it again after reload, and check the citations. Missing evidence or errors must be distinguishable from success.

## Requirements
- FR-001 Offer only the configured provider's supported models. Keep a single local model visible. Ignore obsolete picker values from a prior provider. Reject arbitrary remote model IDs.
- FR-002 Freeze the selected model during submission and apply it to reading and review. Leave retrieval settings and global defaults intact.
- FR-003 Show observable activity and timing. Exclude private reasoning, drafts, raw queries, credentials and document excerpts from activity.
- FR-004 Keep activity with each assistant turn, separate from answer content, notes and prompts. Old conversations without activity remain readable.
- FR-005 Support keyboard and narrow screens. Preserve validated citations, spending limits and source authorization.

## Success criteria
Two consecutive turns can show different models. Every recorded step corresponds to executed work. A reload retains the answer's model, timing and outcome. No additional model calls are made for activity.

## Assumptions
The model picker operates within the workspace provider. The initial language follows the existing English interface.
