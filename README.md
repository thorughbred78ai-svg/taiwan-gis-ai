# 台灣 GIS + 本機 Ollama 整合層 / Taiwan GIS + Local Ollama Integration

第1批整合層（暫不公開，第3批套件化）。Rust axum `127.0.0.1:8931`，socket activation、mimalloc。

整合 RustGIS Hub（18790）圖層目錄（即時圖層 + 桃園開放資料）與本機 Ollama proxy（11435，qwen3.5:0.8b/2b 白名單）。

## 功能 / Features
- 圖層清單/搜尋/統計（feature 數、幾何型別、bbox、屬性鍵、樣本）
- 自然語言問答：只依實際圖層資料回答、附來源、無資料明示「無法判讀」不編造
- 白名單操作：`load_layer`/`query_stats`；危險操作 `refresh_cache`/`hub_refresh_basemaps` 需 `confirm=true`
- 雙語 UI（繁體中文/English）

## API
- `GET /healthz`、`GET /api/layers`、`GET /api/layers/{id}/stats`
- `POST /api/ask` `{question, layer_id?, model?}`
- `POST /api/action` `{action, layer_id?, confirm?}`

限制：AI 摘要需專業判斷，非官方警報；Hub/Ollama 未啟動時無法判讀；資料不出本機。

## Batch 2: auto summary / reports (v0.2.0)
- POST /api/report {kind: realtime|daily, layer_ids?, model?} — multi-layer stats, Ollama summary (0.8b realtime / 2b daily), snapshot trend delta, Markdown/HTML/CSV in response. Default layers: realtime alert/warning layers. Unjudgeable when no data; AI disclosure included.
- GET /api/snapshots — stored count snapshots (trend comparison source, cap 500).
- Timer example (zero-resident, socket wakes service): systemd/taiwan-gis-ai-report.{service,timer}; copy to ~/.config/systemd/user/ and systemctl --user enable --now taiwan-gis-ai-report.timer to enable daily 08:00 report JSON.
