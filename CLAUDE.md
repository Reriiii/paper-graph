@AGENTS.md

## Claude Code specifics

- Invoke spec-kit and project skills with a slash: `/speckit-specify`, `/rust-quality-gate`, etc.
- **Implementation is orchestrated**: run tasks with `/codex-orchestrate [scope]`. Claude plans
  batches, dispatches Codex workers (routing by task tier), reviews diffs, runs the quality gates
  itself, merges, and checks tasks off. Claude does not write task code directly, except for merge
  fixes and pre-batch stubs. Unresolved tasks go back to the owner.
- `AGENTS.md` (imported above) is the shared source of guidance. Put rules that apply to every
  agent there, not here. Only Claude-only notes belong in this file.
