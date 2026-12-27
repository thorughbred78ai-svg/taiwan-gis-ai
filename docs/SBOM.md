# SBOM / 軟體物料清單

Creator: HHHuang. License: MIT.

Machine-readable CycloneDX SBOM: `sbom.json` in this folder, generated
from the committed `Cargo.lock`. Direct dependencies:

| Crate | Version req | License | Purpose |
|---|---|---|---|
| axum | 0.8 | MIT | HTTP server / routing |
| tokio | 1 | MIT | async runtime |
| serde | 1 | MIT OR Apache-2.0 | serialization |
| serde_json | 1 | MIT OR Apache-2.0 | JSON |
| mimalloc | 3 (optional, default on) | MIT | allocator |

System dependency: `curl` invoked as a subprocess for local Hub/Ollama
HTTP. `Cargo.lock` is the authoritative pinned list.

Desktop shell (`src-tauri/`, separate workspace): direct dependency
`tauri` 2 (MIT OR Apache-2.0) plus this crate; system libraries
`webkit2gtk-4.1` / `gtk3`. Its pinned list is `src-tauri/Cargo.lock`;
`sbom.json` above covers the server crate.
