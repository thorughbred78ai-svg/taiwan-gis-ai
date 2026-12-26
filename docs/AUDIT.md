# Dependency audit / 依賴稽核

Creator: HHHuang. License: MIT.

```bash
cargo install cargo-audit   # once
cargo audit                 # checks Cargo.lock against RustSec advisories
```

- v1.0.0 (2026-12-26): cargo-audit scanned 60 crate dependencies from
  the committed `Cargo.lock`; **0 known vulnerabilities**.
  v1.0.0 實測掃描 60 個依賴，已知漏洞 0。
- Run `cargo audit` before each release and after dependency updates.
- The dependency surface is intentionally small (axum, tokio, serde,
  serde_json, mimalloc) to keep audit scope narrow.
- Dependabot alerts on GitHub should be reviewed and merged promptly;
  do not ignore advisories without recording the reason here.
- Secret scan of the repository found 0 hits before publication.
