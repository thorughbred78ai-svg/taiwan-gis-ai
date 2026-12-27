---
name: taiwan-gis-ai
description: Ask natural-language questions over Taiwan GIS layers (RustGIS Hub) answered by local Ollama, get layer stats, and generate auto summary reports. Use for Taiwan weather/water/alert layer Q&A or GIS report drafting.
---

# Taiwan GIS AI / 台灣 GIS AI

Creator: HHHuang. License: MIT. Unofficial tool; AI summaries need
professional judgement and are not official alerts. Local only:
RustGIS Hub 127.0.0.1:18790 + Ollama proxy 127.0.0.1:11435
(qwen3.5:0.8b/2b whitelist). No cloud key.

## Start
```bash
cargo run --release  # http://127.0.0.1:8931
```

## API (see docs/API.md)
- `GET /healthz`, `GET /api/layers`, `GET /api/layers/{id}/stats`
- `POST /api/ask` `{question, layer_id?, model?}`
- `POST /api/action` `{action, layer_id?, confirm?}` (whitelist)
- `POST /api/report` `{kind: realtime|daily, layer_ids?, model?}`
- `GET /api/snapshots`
- OGC API - Features: `GET /ogc`, `/ogc/conformance`, `/ogc/collections`,
  `/ogc/collections/{id}/items?limit=&offset=&bbox=&q=` (GeoJSON),
  `/ogc/collections/{id}/items/{featureId}`
- WFS 2.0: `GET /wfs?service=WFS&version=2.0.0&request=GetCapabilities|DescribeFeatureType|GetFeature&typeNames=gisai:{id}&outputFormat=application/geo+json`
- WMS 1.3: `GET /wms?service=WMS&version=1.3.0&request=GetCapabilities|GetMap|GetFeatureInfo&layers={id}&bbox=&crs=CRS:84&format=image/svg+xml`

```bash
curl -s -X POST http://127.0.0.1:8931/api/ask -H 'Content-Type: application/json' \
  -d '{"question":"目前有哪些警特報？"}'
```

## Limits / 安全
- Answers are grounded in layer stats + samples only; "cannot judge"
  (無法判讀) means missing data, never "safe".
- Dangerous actions need explicit user confirmation (`confirm=true`).
- Binds 127.0.0.1, no login; do not expose to the internet.
