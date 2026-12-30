# Validate

Use the pinned Rust toolchain from the workspace root. No credentials required.

```powershell
cargo xtask fixtures
cargo test --locked -p notebook evidence_scope
cargo xtask check
```

Verify explicit matches publish with source text, unsupported binary claims are declined, and a recovered answer is reviewed. For paid-route isolation and an optional public diagnostic see [054](../054-free-provider-routing/quickstart.md). Keep the original 200 records separate from targeted reruns.
