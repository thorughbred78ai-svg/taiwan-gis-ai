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
| GET | `/ogc` | OGC API - Features landing page (links) |
| GET | `/ogc/conformance` | OGC conformance classes (core, geojson) |
| GET | `/ogc/collections` | All catalog layers as collections (114 when tested; counts/extents not guessed) |
| GET | `/ogc/collections/{id}` | Collection metadata + live numberMatched/extent/geometry types |
| GET | `/ogc/collections/{id}/items?limit=&offset=&bbox=minLon,minLat,maxLon,maxLat&q=` | GeoJSON FeatureCollection, numberMatched/Returned, next/prev links |
| GET | `/ogc/collections/{id}/items/{featureId}` | Single GeoJSON Feature (`f{index}` in current upstream snapshot) |
| GET | `/wfs?service=WFS&version=2.0.0&request=GetCapabilities\|DescribeFeatureType\|GetFeature&typeNames=gisai:{id}&count=&startIndex=&bbox=&q=&outputFormat=application/geo+json` | WFS 2.0; GetFeature GeoJSON or GML (default), typeNames required, max 8 layers |
| GET | `/wms?service=WMS&version=1.3.0&request=GetCapabilities\|GetMap\|GetFeatureInfo&layers={id}&bbox=&crs=CRS:84&width=&height=&format=image/svg+xml&i=&j=` | WMS 1.3; GetMap SVG (points/lines/polygons) or BMP (points only), GetFeatureInfo JSON. EPSG:4326 bbox is lat,lon per WMS 1.3; CRS:84 is lon,lat. layers required, max 8 |

OGC/WFS/WMS collections are the live Hub catalog (realtime + Taoyuan,
114 when tested), fetched per request with a 60s cache. Unknown
collection: HTTP 404. Hub upstream failure: HTTP 502 with
cannot-judge (無法判讀) — never an empty "safe" result. Feature ids
are `f{index}` snapshot positions and may change on upstream refresh.
Taoyuan collection ids contain a colon (`tycg:{pid}`); in WFS use
`typeNames=gisai:tycg:{pid}`.

Models whitelist: `qwen3.5:0.8b`, `qwen3.5:2b`. Question max 500 chars.
Actions whitelist: `load_layer`, `query_stats` (safe);
`refresh_cache`, `hub_refresh_basemaps` (dangerous, need `confirm=true`,
else HTTP 403; non-whitelisted action HTTP 400).

Report response includes summary, per-layer stats, snapshot delta
(null when no previous snapshot), Markdown/HTML/CSV exports, sources,
generated time (+08:00) and AI disclosure. Default layers are realtime
alert/warning layers; at most 8 layer_ids.

Examples: see `../examples/curl.sh`.

## PMTiles + six-language UI (batch1, 2026-12-31)

- `GET /pmtiles/{collection}.pmtiles?max_zoom=10` — single-file PMTiles v3
  archive (MVT, uncompressed, generated on demand, deduplicated contents).
  Example: `curl -o out.pmtiles http://127.0.0.1:8931/pmtiles/<layer-id>.pmtiles`
- `GET /api/pmtiles` — endpoint documentation and collection list (JSON).
- Single-range requests are supported (206), so pmtiles.js / MapLibre GL
  protocol handlers can stream the archive.
- Limitations (cannot_judge): features without geometry are excluded and
  never guessed; a collection with no geometry, `max_zoom` outside 0–14, or
  a tile count over the 8192 cap returns `cannot_judge` JSON — never an
  empty archive, and never "safe". Geometry is not clipped/simplified
  beyond the existing MVT encoder. Self-tested locally only, not certified.
- Homepage language switcher: 繁體中文 / English / 日本語 / 한국어 /
  Français / Deutsch (`?lang=ja|ko|fr|de`, persisted in localStorage).
  Partial translation: homepage main copy only; untranslated content stays
  in Traditional Chinese / English and is labelled as such in the UI.

## Local AI features / 本機 AI 功能（批次 2）

- `GET /api/ai/status` · `POST /api/ai/start|stop|task` — summary/classify/qa/anomaly/report_draft, local Ollama qwen first (confidence ≥0.80), cloud escalation only on low confidence/complex and never for confidential/personal data; no cloud key = `cannot_judge`; high risk requires human confirmation; load-adaptive model/concurrency/timeout; start/stop toggles this service's gate only. See `docs/AI.md`.
- MCP: tools `ai_status`/`ai_task`/`ai_start`/`ai_stop`（gov-data-mcp）。
