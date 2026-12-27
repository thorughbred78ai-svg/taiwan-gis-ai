# Reproducible build / 可重現建置

Creator: HHHuang. License: MIT.

```bash
git clone https://github.com/thorughbred78ai-svg/taiwan-gis-ai
cd taiwan-gis-ai
cargo build --release --locked
./target/release/taiwan-gis-ai   # http://127.0.0.1:8931
cargo test --locked
```

- Toolchain: stable Rust (built with cargo 1.100.1 on Omarchy/Arch Linux,
  x86_64). `Cargo.lock` is committed; `--locked` pins dependency versions.
  Verify the source commit with `git rev-parse HEAD` and the Release
  binary with `SHA256SUMS` + cosign (see `SIGNING.md`).
- Features: `mimalloc` is on by default; `--no-default-features` reverts
  to the system allocator.
- Runtime needs: system `curl`, a RustGIS Hub on `127.0.0.1:18790`, and
  an Ollama proxy on `127.0.0.1:11435` serving qwen3.5:0.8b/2b.
- Environment: `IDLE_TIMEOUT_SECS` (default 600, 0 = never exit),
  `GIS_AI_DATA_DIR` (default `~/.local/share/taiwan-gis-ai`),
  `PORT` (default 8931, 0 = ephemeral), `LISTEN_FDS` for systemd socket activation (wins over `PORT`). Recommended:
  `MIMALLOC_ARENA_EAGER_COMMIT=0` and `MIMALLOC_PURGE_DELAY=0`.

## Desktop (Tauri) / 桌面版

```bash
cargo install tauri-cli --locked --version '^2'
cargo tauri build --no-bundle   # src-tauri/target/release/taiwan-gis-ai-desktop
# or without the CLI: (cd src-tauri && cargo build --release)
```

`src-tauri/` is a separate Cargo workspace (own `Cargo.lock`) so the
server crate builds without WebKitGTK. Linux build/runtime needs
`webkit2gtk-4.1` and `gtk3`. The desktop binary embeds the server on an
ephemeral 127.0.0.1 port; `GIS_AI_DESKTOP_PORT` pins it for testing.
