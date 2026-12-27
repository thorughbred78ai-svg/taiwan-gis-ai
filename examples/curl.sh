#!/usr/bin/env bash
# taiwan-gis-ai examples. Creator: HHHuang. MIT.
set -euo pipefail
BASE="${GIS_AI_BASE:-http://127.0.0.1:8931}"
curl -s "$BASE/healthz"; echo
curl -s "$BASE/api/layers" | head -c 600; echo
curl -s "$BASE/api/layers/cwa-warnings/stats" | head -c 600; echo
curl -s -X POST "$BASE/api/ask" -H 'Content-Type: application/json' \
  -d '{"question":"目前有哪些警特報？"}'; echo
curl -s -X POST "$BASE/api/report" -H 'Content-Type: application/json' \
  -d '{"kind":"realtime"}' | head -c 800; echo
curl -s "$BASE/api/snapshots" | head -c 300; echo
curl -s "$BASE/ogc/collections" | head -c 600; echo
curl -s "$BASE/ogc/collections/cwa-warnings/items?limit=5" | head -c 600; echo
curl -s "$BASE/wfs?service=WFS&version=2.0.0&request=GetCapabilities" | head -c 400; echo
curl -s "$BASE/wms?service=WMS&version=1.3.0&request=GetCapabilities" | head -c 400; echo
