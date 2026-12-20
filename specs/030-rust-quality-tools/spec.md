# Rust quality tools and CI

Branch `030-rust-quality-tools` · 2026-12-20

## Contributor workflow

1. A contributor can run the existing offline workspace, server and browser build
   checks locally. Pull requests and pushes run those checks automatically.
2. A maintainer can detect unexpected dependency sources, advisories, unapproved
   licenses, unused direct dependencies and spelling mistakes before merging.
3. A developer can use editor analysis, run a focused test and measure coverage
   on Windows with the repository's pinned compiler.

## Acceptance

- A clean checkout generates its own test PDFs and runs without model keys.
- A stalled in-process page request fails within ten seconds and identifies
  the route. The SSR suite must finish even on a multi-core CI runner.
- Production panic shortcuts and unfinished code fail linting. Tests can assert
  failure paths. Existing indexed accesses are assessed before enforcement.
- The dependency and spelling checks pass on this revision. The contributor
  guide includes repeatable setup and focused test and coverage commands.
