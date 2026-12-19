# Running the NVIDIA evidence experiments

The web service still uses audited Super. These commands exercise public
QASPER fixtures from the workspace root. Keep all generated files in ignored
storage. Traces include quotes, paragraph content, drafts, questions and
verification results. Never use private uploads with this runner.

## Offline checks

```powershell
cargo test -p notebook --test grounding grounding_witness
cargo test -p notebook --lib
cargo test -p notebook --example agentic_score
cargo build -p notebook --example agentic_eval --example agentic_score
```

## Hosted text comparison

Supply NVIDIA_API_KEY through the process environment. The runner reads
`data/benchmarks/qasper/qasper-test-v0.3.json`. From the workspace root,
run one arm at a time. Each command prints question IDs, stage changes,
timing and the number of scorable predictions. The three numbers are sorted
paper offset, paper count and seconds remaining in this session. Each turn
inherits the existing 300-second maximum for experiments.

```powershell
$d = 'data/benchmarks/028-eval'
New-Item -ItemType Directory -Force $d | Out-Null
& target/debug/examples/agentic_eval.exe 43 6 6200 route-control 2> "$d/control.log"
& target/debug/examples/agentic_eval.exe 43 6 6200 route-witness 2> "$d/witness.log"
```

In another PowerShell terminal, follow progress during the second run.

```powershell
Get-Content data/benchmarks/028-eval/witness.log -Tail 8 -Wait
```

| Arm | Change |
| --- | --- |
| `route-control` | Audited Super plus public replay diagnostics |
| `route-witness` | Flag ambiguous drafts, mark unresolved formulas and get a separate Super reading before review when flagged or in full investigation |
| `route-worker` | Add a Lightning lookup proposal at the first eligible gap |
| `route-shadow` | Record a Decision suggestion, leave Lightning free to choose |
| `route-directed` | Constrain Lightning to the allowed action chosen by Decision |

The one optional worker proposal is an experimental unit. Super retains the
rest of the investigation and the generative audit. A shadow request still
uses time and provider capacity. It cannot change the action schema. The
legacy `decision-review` arm is separate.

Each arm writes its own JSONL checkpoint. Keep a copy before retrying. A
nonzero exit means the run needs attention. Repeating the command resumes
missing rows with the same executable and corpus. Archive old results before
rebuilding. New checkpoints record SHA-256 of both files and reject older,
unmarked rows on resume. Existing unmarked files can still be scored offline.
For image tests pin the PNGs separately. Hosted model revisions can change.

## Offline scoring

```powershell
& target/debug/examples/agentic_score.exe 43 6 --timings --quotes --replay --against "$d/route-control-43-6.jsonl" "$d/route-witness-43-6.jsonl"
```

The main scores count missing predictions as zero. The paired line compares
only common predictions. A win is a higher best-reference answer F1. A hit
means a nonempty overlap with any mapped reference paragraph. A hit alone
cannot establish correctness, completeness or even that the key value was
visible. Timing counts cover saved predictions. Read the stderr logs for
failed attempts. The stage `decision` is Super's planning step. The separate
`route_choice` stage calls Decision 8B.

## Focused hosted probes

With the original public control trace available, replay two saved text gaps
through three policies without executing their queries. This opt-in test
sends public excerpts and audit feedback to NVIDIA. A null proposal or
fallback event reports an unavailable or invalid suggestion.

```powershell
cargo test -p notebook --lib public_lookup_probe -- --ignored --nocapture
```

For public PNG experiments only, place matching QASPER assets in
`data/benchmarks/024-eval/test_figures_and_tables/<paper-id>/`. Both
commands authorize sending the selected original image to NVIDIA Super VL
if requested. The second also authorizes Parse. Parse output guides only
the first transcription. The second call checks the proposal against the
original pixels. Failed verification supplies no visual evidence.

```powershell
$id = '818c85ee26f10622c42ae7bcd0dfbdf84df3a5e0'
& target/debug/examples/agentic_eval.exe 36 3 380 route-vision $id
& target/debug/examples/agentic_eval.exe 36 3 380 route-parse $id
```

For a single completed probe add `--selected` before `--replay` and omit
`--against`. Keep text and image results in separate comparisons.
