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
