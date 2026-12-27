# Taiwan GIS AI — Ask your map, locally

> **Pain point:** GIS layers are hard to read and cloud AI sends your data away. Taiwan GIS AI connects 114 realtime Taiwan GIS layers (weather, water, alerts, Taoyuan open data) to a **local Ollama model** for Q&A, summaries and automatic reports — data never leaves your machine, no cloud key.

**One-line install:** `git clone https://github.com/thorughbred78ai-svg/taiwan-gis-ai && cd taiwan-gis-ai && cargo run --release` → http://127.0.0.1:8931

![screenshot](docs/screenshot.png)

**Ecosystem:** [Gov Data MCP](https://github.com/thorughbred78ai-svg/taiwan-gov-data-mcp) · [Showcase](https://thorughbred78ai-svg.github.io/) · [All projects](https://github.com/thorughbred78ai-svg)

---
# 台灣 GIS AI / Taiwan GIS AI

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-axum-orange.svg)](https://www.rust-lang.org/)
[![Creator](https://img.shields.io/badge/Creator-HHHuang-blue.svg)](https://github.com/thorughbred78ai-svg)

[繁體中文](#繁體中文) | [English](#english)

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

### 誠實邊界
- 非官方工具；AI 摘要需專業判斷、非官方警報，重要決策依主管機關與專業技師
- 無資料／上游失敗一律「無法判讀」，不代表安全或無事件
- 問答 context 為統計 + 5 筆樣本，大圖層細節需選定圖層
- 本機 127.0.0.1 無登入，勿直接公開至網際網路
- 無 header logo；範例資料為實際圖層統計，快照僅存本機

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

### Honest limits
- Unofficial tool; AI summaries need professional judgement and are not
  official alerts; rely on authorities and licensed engineers for decisions
- Missing data / upstream failure means "cannot judge", never "safe"
- Q&A context is stats + 5 samples; select a layer for large-layer detail
- Binds 127.0.0.1 with no login; do not expose directly to the internet
- No header logo; snapshots are stored locally only

Creator: HHHuang. See also the [Taiwan Water Open Series](https://github.com/thorughbred78ai-svg/taiwan-water-open-series).

## 互動地圖 / Interactive map

- 繁體中文：MapLibre GL JS 4.7.1 + OpenFreeMap 向量圖磚互動地圖；點選圖層載入其 GeoJSON（Hub 白名單代理，前 20,000 圖徵，截斷明示），縮放/拖曳/popup，NLSC 可切換。無 GeoJSON 明示無法判讀，不標示安全。
- English: Interactive MapLibre GL JS 4.7.1 map with OpenFreeMap vector tiles; selecting a layer loads its GeoJSON (hub-whitelist proxy, first 20,000 features, truncation disclosed) with zoom/pan/popups and NLSC switching. Missing GeoJSON is cannot-judge, never safe.
