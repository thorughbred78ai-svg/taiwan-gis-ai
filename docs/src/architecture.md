# Architecture / 架構

- Single library crate (`src/lib.rs`) plus a thin binary; the desktop shell in `src-tauri/` embeds the same library server.
- Layer GeoJSON is fetched only through the local Hub whitelist proxy (SSRF guard); map payloads cap at 20,000 features with truncation disclosed.
- Bind: systemd socket activation or `127.0.0.1:8931` (`PORT`/`BIND_ADDR` override); idle exit 600s.

See `ARCHITECTURE.md` in the repository for detail.
