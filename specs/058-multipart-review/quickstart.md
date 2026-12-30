# Verification
Run from the repository root.

```powershell
cargo xtask fixtures
cargo test --locked -p notebook --test grounding multipart
cargo test --locked -p search facet_tests
cargo xtask check
```
