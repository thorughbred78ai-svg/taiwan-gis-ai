# API

Creator: HHHuang. License: MIT. Base: `http://127.0.0.1:8931` (no login,
local only). Upstream (Hub 18790 / Ollama 11435) failure returns
`judgeable: false` with a 無法判讀 / cannot-judge message — never fake data.

| Method | Path | Description |
|---|---|---|
| GET | `/` | Bilingual web UI |
| GET | `/healthz` | Health: status, version, hub, ollama, models |
| GET | `/api/layers` | Layer catalog (realtime + Taoyuan), count, fetched_at |
| GET | `/api/layers/{id}/stats` | Feature count, geometry types, bbox, property keys, 5 samples |
| POST | `/api/ask` | `{question, layer_id?, model?}` grounded Q&A with sources |
| POST | `/api/action` | `{action, layer_id?, confirm?}` whitelist actions |
| POST | `/api/report` | `{kind: realtime\|daily, layer_ids?, model?}` auto report |
| GET | `/api/snapshots` | Stored count snapshots (trend source, cap 500) |

Models whitelist: `qwen3.5:0.8b`, `qwen3.5:2b`. Question max 500 chars.
Actions whitelist: `load_layer`, `query_stats` (safe);
`refresh_cache`, `hub_refresh_basemaps` (dangerous, need `confirm=true`,
else HTTP 403; non-whitelisted action HTTP 400).

Report response includes summary, per-layer stats, snapshot delta
(null when no previous snapshot), Markdown/HTML/CSV exports, sources,
generated time (+08:00) and AI disclosure. Default layers are realtime
alert/warning layers; at most 8 layer_ids.

Examples: see `../examples/curl.sh`.
