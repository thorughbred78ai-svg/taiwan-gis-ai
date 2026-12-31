# Privacy / 隱私說明

Creator: HHHuang. License: MIT.

- This tool runs locally (`127.0.0.1:8931`, no login, no accounts, no
  telemetry, no analytics). 本工具於本機執行，無帳號、無遙測。
- No cloud API key is required or stored; questions and layer data are
  sent only to the local Ollama proxy (`127.0.0.1:11435`) and layer data
  is fetched only from the local RustGIS Hub (`127.0.0.1:18790`).
  免雲端金鑰；資料僅在本機 Hub 與 Ollama 間流動，不上傳。
- External connections: none by this package itself. The Hub may fetch
  government open data upstream; see the Hub's own privacy notes.
  本套件本身無對外連線；Hub 上游抓取政府開放資料另見其說明。
- Snapshots/reports are stored only in `~/.local/share/taiwan-gis-ai`
  (or `GIS_AI_DATA_DIR`). Delete that folder to erase them.
  快照與報告僅存本機，刪除該資料夾即清除。
- The Telegram example is not connected by default; if you run it, your
  bot token stays in your environment and messages go to Telegram.
  Telegram 範例預設未連接；自行執行時 token 只在你的環境變數。
- Desktop app (Tauri): the embedded server binds an ephemeral
  `127.0.0.1` port only, same local Hub/Ollama flows, no telemetry.
  The map UI loads MapLibre and basemap tiles from external CDN/tile
  servers (same as the browser version), so tile requests leave the
  machine; layer data and questions do not. 桌面版內嵌伺服器僅綁
  127.0.0.1 隨機埠、無遙測；地圖圖磚/MapLibre 由外部 CDN 載入，
  圖層與問答不出本機。

## Personal data protection (hh-pii-v1, hh-spec-v5)
- Collect nothing by default; keep the data inventory in this file current (fields/purpose/source/retention/deletion; unknown retention = `cannot_judge`, never assumed safe). Follow `docs/PERSONAL-DATA-PROTECTION.md`: zero-trust API (authn + object-level authz per request, deny by default, fail closed 503 `cannot_judge` when keys unconfigured, bind 127.0.0.1 default), rate limit + cumulative anomaly detection against low-and-slow scraping, bulk-export caps and kill switch, DLP scan/redact before logs/AI prompts/exports/errors/commits (`scripts/check_pii.py`, values never printed), mask personal data in UI/logs, keys in env files mode 600, confidential/personal/unknown never to cloud AI. One clean scan never proves safe.
- 預設不蒐集個資；資料清冊（欄位／目的／來源／保留／刪除）須保持最新，未知保留期 = `cannot_judge`。依 `docs/PERSONAL-DATA-PROTECTION.md` 執行 API 零信任、限流與累積量異常偵測、出口 DLP 掃描遮蔽；機密／個資／未知永不送雲端 AI；單一掃描乾淨不代表安全。
