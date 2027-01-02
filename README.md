# Taiwan GIS AI — Ask your map, locally

<!-- hh-flagship-demo-v1 -->
> **Static hosted demo:** [https://thorughbred78ai-svg.github.io/flagship-demo.html#taiwan-gis-ai](https://thorughbred78ai-svg.github.io/flagship-demo.html#taiwan-gis-ai) — screenshot + synthetic sample output, no backend/live data. **Local trial:** `cargo run --release` → http://127.0.0.1:8931

> **Pain point:** GIS layers are hard to read and cloud AI sends your data away. Taiwan GIS AI connects 114 realtime Taiwan GIS layers (weather, water, alerts, Taoyuan open data) to a **local Ollama model** for Q&A, summaries and automatic reports — data never leaves your machine, no cloud key.

**One-line install:** `git clone https://github.com/thorughbred78ai-svg/taiwan-gis-ai && cd taiwan-gis-ai && cargo run --release` → http://127.0.0.1:8931

![screenshot](docs/screenshot.png)

## Use cases / When to use

- Ask questions about Taiwan GIS layers without sending data to a cloud AI.
- Generate local summaries and reports from weather, water and alert layers.
- Explore OGC/WFS/WMS interfaces over Taiwan realtime layers.

Not for: Not a replacement for professional GIS judgement; AI output needs expert review and missing data is cannot_judge.

## Architecture

![Taiwan GIS AI architecture: 114 realtime Taiwan GIS layers from the RustGIS Hub catalog feed a Rust axum service with layer statistics and OGC/WFS/WMS interfaces, answering through a local Ollama model and a bilingual browser UI; data stays on-device.](docs/architecture.png)

<details>
<summary>Architecture diagram source (Mermaid)</summary>

```mermaid
flowchart LR
  LAYERS[114 realtime GIS layers] --> SVC[Rust axum service]
  SVC --> OGC[OGC Features / WFS / WMS]
  SVC --> AI[Local Ollama qwen3.5]
  AI --> UI[Bilingual browser UI + reports]
```

</details>


**Ecosystem:** [Gov Data MCP](https://github.com/thorughbred78ai-svg/taiwan-gov-data-mcp) · [Showcase](https://thorughbred78ai-svg.github.io/) · [All projects](https://github.com/thorughbred78ai-svg)

---
# 台灣 GIS AI / Taiwan GIS AI

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-axum-orange.svg)](https://www.rust-lang.org/)
[![Creator](https://img.shields.io/badge/Creator-HHHuang-blue.svg)](https://github.com/thorughbred78ai-svg)

[繁體中文](#繁體中文) | [English](#english) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Français](README.fr.md) | [Deutsch](README.de.md)

![screenshot](docs/screenshot.png)

## 繁體中文

Rust GIS 圖層 + 本機 Ollama AI 問答、資料摘要與自動文字整理。整合
RustGIS Hub 圖層目錄（即時天氣／水情／警報 + 桃園開放資料，實測 114 圖層）
與本機 Ollama（qwen3.5:0.8b/2b 白名單），資料不出本機、免雲端金鑰。

### 功能
- 圖層清單／搜尋／統計：feature 數、幾何型別、bbox、屬性鍵、樣本
- 自然語言問答：只依實際圖層資料回答、附來源；無資料明示「無法判讀」不編造
- 自動摘要／報告：多圖層統計整理，即時（0.8b）／每日（2b）報告，
  Markdown/HTML/CSV 匯出，快照趨勢 delta（無前次標 null 不編造）
- 白名單操作：`load_layer`/`query_stats`；危險操作
  `refresh_cache`/`hub_refresh_basemaps` 需 `confirm=true`
- 雙語 UI（繁體中文/English）；systemd socket activation、idle 600 秒退出、mimalloc
- OGC API - Features（`/ogc`、`/ogc/conformance`、`/ogc/collections`、
  `/ogc/collections/{id}/items` GeoJSON bbox/limit/offset/q、單一 feature）、
  WFS 2.0（`/wfs` GetCapabilities/DescribeFeatureType/GetFeature GeoJSON+GML）、
  WMS 1.3（`/wms` GetCapabilities/GetMap SVG+BMP/GetFeatureInfo JSON）：
  114 圖層即時取自 Hub 目錄，不預載、不假造；上游失敗明示無法判讀
- Telegram 查詢／推播範例（`telegram/`）、AI Agent Skill（`SKILL.md`）、
  MCP 對應說明（`mcp/`，無內建 MCP server）

### 架構與前提
```
RustGIS Hub 127.0.0.1:18790（圖層目錄/GeoJSON）
        |
taiwan-gis-ai 127.0.0.1:8931（Rust axum，本套件）
        |
Ollama proxy 127.0.0.1:11435（qwen3.5:0.8b / qwen3.5:2b）
```
需自備 RustGIS Hub 與 Ollama（模型 qwen3.5:0.8b、qwen3.5:2b）；
Hub/Ollama 未啟動時回「無法判讀」，不假造資料或答案。

### 快速開始
```bash
cargo run --release        # http://127.0.0.1:8931
```
或下載 Release binary 執行（附 SHA256 與 cosign 簽章，見 `docs/SIGNING.md`）。
systemd socket 範例見 `systemd/`；每日報告 timer 範例
`systemd/taiwan-gis-ai-report.{service,timer}`（零常駐，預設未啟用）。
`IDLE_TIMEOUT_SECS=0` 可停用 idle 退出。
`PORT` 可改監聽埠（預設 8931；`PORT=0` 為隨機空閒埠，啟動訊息會印出實際位址；
埠被占用或值無效時優雅退出並說明，不 panic）。systemd socket activation 優先於 `PORT`。

### 桌面版（Tauri，v1.2.0 起）
`src-tauri/` 為 Tauri v2 桌面殼：啟動時於程序內嵌同一 axum server，
綁 `127.0.0.1` 隨機空閒埠（不撞 8931 服務、視窗開啟期間不 idle 退出），
WebView 載入同一雙語 UI。Hub（18790）與 Ollama（11435）前提不變；
上游未啟動仍明示「無法判讀」。`GIS_AI_DESKTOP_PORT` 可指定固定埠（測試用）。

```bash
# 下載 Release 的 taiwan-gis-ai-desktop-v1.2.0-linux-x86_64 後：
chmod +x taiwan-gis-ai-desktop-v1.2.0-linux-x86_64
./taiwan-gis-ai-desktop-v1.2.0-linux-x86_64
# 或自行建置（需 webkit2gtk-4.1 / gtk3 開發套件）：
cargo install tauri-cli --locked --version '^2'
cargo tauri build --no-bundle   # 產物 src-tauri/target/release/taiwan-gis-ai-desktop
```

Linux 執行需系統 `webkit2gtk-4.1` 與 `gtk3`（Arch: `pacman -S webkit2gtk-4.1 gtk3`）。
目前 Release 提供桌面 binary（附 SHA256 + cosign），未附 .deb/AppImage 安裝包；
`tauri.conf.json` 已設定 deb/appimage bundle 目標，可自行 `cargo tauri build` 產生。
地圖底圖/MapLibre 仍由 UI 向外部 CDN/圖磚載入（同瀏覽器版）；圖層與 AI 問答只走本機 Hub/Ollama。

### 誠實邊界
- 非官方工具；AI 摘要需專業判斷、非官方警報，重要決策依主管機關與專業技師
- 無資料／上游失敗一律「無法判讀」，不代表安全或無事件
- 問答 context 為統計 + 5 筆樣本，大圖層細節需選定圖層
- 本機 127.0.0.1 無登入，勿直接公開至網際網路
- 無 header logo；範例資料為實際圖層統計，快照僅存本機
- OGC/WFS/WMS 限制：feature id 為目前上游快照位置 `f{index}`（上游多無 id，
  刷新後可能改變）；WFS/WMS 須指定圖層（最多 8，不一次抓全部 114 層）；
  WMS BMP 僅繪點、SVG 繪點/線/面，GeometryCollection 不繪（SVG 註解計數）；
  無幾何圖徵在 bbox 查詢時排除（位置無法判讀）

Creator: HHHuang。相關專案見 [台灣水資源開放系列](https://github.com/thorughbred78ai-svg/taiwan-water-open-series)。

## English

Rust GIS layers + local Ollama AI Q&A, data summarisation and automatic
report writing. Integrates the RustGIS Hub layer catalog (realtime
weather/water/alert layers + Taoyuan open data; 114 layers when tested)
with local Ollama (qwen3.5:0.8b/2b whitelist). Data stays on your
machine; no cloud key needed.

### Features
- Layer list/search/stats: feature count, geometry types, bbox, property keys, samples
- Natural-language Q&A grounded only in actual layer data, with sources;
  missing data is stated as "cannot judge", never fabricated
- Auto summary/reports: multi-layer stats, realtime (0.8b) / daily (2b)
  reports, Markdown/HTML/CSV export, snapshot trend delta (null when no
  previous snapshot, never invented)
- Whitelisted actions: `load_layer`/`query_stats`; dangerous actions
  `refresh_cache`/`hub_refresh_basemaps` require `confirm=true`
- Bilingual UI (zh-TW/English); systemd socket activation, 600s idle
  exit, mimalloc
- OGC API - Features (`/ogc`, `/ogc/conformance`, `/ogc/collections`,
  `/ogc/collections/{id}/items` GeoJSON with bbox/limit/offset/q, single
  feature), WFS 2.0 (`/wfs` GetCapabilities/DescribeFeatureType/GetFeature
  GeoJSON+GML), WMS 1.3 (`/wms` GetCapabilities/GetMap SVG+BMP/
  GetFeatureInfo JSON): all 114 layers fetched live from the Hub catalog,
  never preloaded or fabricated; upstream failure is cannot-judge
- Telegram query/push example (`telegram/`), AI agent skill (`SKILL.md`),
  MCP mapping notes (`mcp/`; no built-in MCP server)

### Architecture and prerequisites
```
RustGIS Hub 127.0.0.1:18790 (layer catalog / GeoJSON)
        |
taiwan-gis-ai 127.0.0.1:8931 (Rust axum, this package)
        |
Ollama proxy 127.0.0.1:11435 (qwen3.5:0.8b / qwen3.5:2b)
```
Bring your own RustGIS Hub and Ollama (models qwen3.5:0.8b, qwen3.5:2b).
If Hub/Ollama is down the service returns "cannot judge" instead of
fabricating data or answers.

### Quick start
```bash
cargo run --release        # http://127.0.0.1:8931
```
Or run the Release binary (SHA256 + cosign bundle; see `docs/SIGNING.md`).
See `systemd/` for socket activation and the daily-report timer example
(zero-resident, not enabled by default). `IDLE_TIMEOUT_SECS=0` disables
idle exit.
`PORT` changes the listen port (default 8931; `PORT=0` picks a free
ephemeral port and prints the bound address; a busy/invalid port exits
gracefully with a message, no panic). systemd socket activation wins over `PORT`.

### Desktop app (Tauri, since v1.2.0)
`src-tauri/` is a Tauri v2 shell: it embeds the same axum server
in-process on an ephemeral `127.0.0.1` port (never collides with the
8931 service; no idle exit while the window is open) and loads the same
bilingual UI in the WebView. Hub (18790) and Ollama (11435)
prerequisites are unchanged; missing upstreams still report
"cannot judge". `GIS_AI_DESKTOP_PORT` pins a fixed port for testing.

```bash
# After downloading taiwan-gis-ai-desktop-v1.2.0-linux-x86_64 from Releases:
chmod +x taiwan-gis-ai-desktop-v1.2.0-linux-x86_64
./taiwan-gis-ai-desktop-v1.2.0-linux-x86_64
# Or build it yourself (needs webkit2gtk-4.1 / gtk3 dev packages):
cargo install tauri-cli --locked --version '^2'
cargo tauri build --no-bundle   # output: src-tauri/target/release/taiwan-gis-ai-desktop
```

Linux runtime needs system `webkit2gtk-4.1` and `gtk3`
(Arch: `pacman -S webkit2gtk-4.1 gtk3`). Releases ship the desktop
binary (SHA256 + cosign), not yet .deb/AppImage installers;
`tauri.conf.json` already declares deb/appimage bundle targets, so
`cargo tauri build` can produce them. Map tiles/MapLibre still load
from external CDN/tiles in the UI (same as the browser version);
layer data and AI Q&A only talk to the local Hub/Ollama.

### Honest limits
- Unofficial tool; AI summaries need professional judgement and are not
  official alerts; rely on authorities and licensed engineers for decisions
- Missing data / upstream failure means "cannot judge", never "safe"
- Q&A context is stats + 5 samples; select a layer for large-layer detail
- Binds 127.0.0.1 with no login; do not expose directly to the internet
- No header logo; snapshots are stored locally only
- OGC/WFS/WMS limits: feature ids are `f{index}` positions in the current
  upstream snapshot (upstream mostly has no ids; may change on refresh);
  WFS/WMS require named layers (max 8, never fetch all 114 at once);
  WMS BMP renders points only, SVG renders points/lines/polygons,
  GeometryCollection is not rendered (counted in an SVG comment);
  geometry-less features are excluded from bbox queries (position
  cannot be judged)

Creator: HHHuang. See also the [Taiwan Water Open Series](https://github.com/thorughbred78ai-svg/taiwan-water-open-series).

## 互動地圖 / Interactive map

- 繁體中文：MapLibre GL JS 4.7.1 + OpenFreeMap 向量圖磚互動地圖；點選圖層載入其 GeoJSON（Hub 白名單代理，前 20,000 圖徵，截斷明示），縮放/拖曳/popup，NLSC 可切換。無 GeoJSON 明示無法判讀，不標示安全。
- English: Interactive MapLibre GL JS 4.7.1 map with OpenFreeMap vector tiles; selecting a layer loads its GeoJSON (hub-whitelist proxy, first 20,000 features, truncation disclosed) with zoom/pan/popups and NLSC switching. Missing GeoJSON is cannot-judge, never safe.

## Geo formats batch 1 / 地理格式批次 1 (unreleased / 未發布)

STAC 1.0 (`/stac`, `/stac/collections`, `/stac/search`), MVT 2.1 vector
tiles (`/tiles/{id}/{z}/{x}/{y}.mvt`, `/tilejson/{id}`), GeoParquet 1.1
export (`/ogc/collections/{id}/items.parquet`), and 3D Tiles 1.1
(`/3dtiles/{id}/tileset.json` + `points.glb`). Self-tested only, not
certified; unknowns are `cannot_judge`, never guessed. See
[docs/GEO-FORMATS.md](docs/GEO-FORMATS.md).

STAC 1.0 目錄/集合/搜尋、MVT 2.1 向量圖磚、GeoParquet 1.1 匯出與
3D Tiles 1.1 tileset + GLB 點雲。僅本機自測、未認證；未知值
`cannot_judge` 不臆測。詳見 [docs/GEO-FORMATS.md](docs/GEO-FORMATS.md)。

## Bind address / 綁定位址

By default the server binds `127.0.0.1` on its default port. Set `PORT` to change the port, or `BIND_ADDR=host:port` to override the full bind address (e.g. `BIND_ADDR=127.0.0.1:9000`). If the address is already in use, the program prints an error and exits non-zero. Binding a non-loopback address exposes the service to your network — do so only intentionally.

預設綁定 `127.0.0.1` 與預設埠。可用 `PORT` 改埠，或以 `BIND_ADDR=host:port` 覆寫完整綁定位址（例如 `BIND_ADDR=127.0.0.1:9000`）。位址已被占用時，程式會印出錯誤並以非零狀態退出。綁定非 loopback 位址會將服務暴露於網路，請僅在有意為之時使用。

---

## Offline behaviour / 離線行為

- 繁體中文：本機服務可離線啟動，但前端 CDN 資源與地圖圖磚需連網，離線時地圖可能空白、部分前端功能不可用；上游即時資料亦需連線至官方來源，斷網或來源失敗時資料無法更新、可能缺漏或過期，不得視為即時狀態或安全結論（無法判讀不等於安全）。本套未提供 service worker 離線快取。
- English: The local service starts offline, but CDN assets and map tiles need connectivity, so offline the map may be blank and some front-end features unavailable; upstream realtime data also requires reaching the official sources, and when the network or a source fails the data cannot update and may be missing or stale — never treat it as live state or a safety conclusion (cannot-judge is not safe). No service-worker offline cache is provided.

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

## Local AI features / 本機 AI 功能

摘要/分類/問答/異常偵測/報告草稿，本機 Ollama qwen 優先、信心<0.80或複雜才升級雲端（機密永不升級、無雲端金鑰 cannot_judge、高風險人工確認、負載自動調整、啟停閘門）。詳見 [docs/AI.md](docs/AI.md)。Local-first AI tasks via ai-router/ai-guardrails; see docs/AI.md.

## Demo / 示範

- [Demo guide / 示範文件](docs/DEMO.md) — local trial, screenshot, honest hosted-demo status. 本機試用、截圖與託管 demo 誠實狀態。
