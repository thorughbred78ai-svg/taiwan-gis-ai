# 台湾 GIS AI（taiwan-gis-ai）

[繁體中文](README.md) | [English](README.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Français](README.fr.md) | [Deutsch](README.de.md)

[繁體中文](README.md#繁體中文) | [English](README.md#english) | 日本語

台湾の GIS レイヤーを、ローカルで動く Ollama モデルに質問できる Rust 製サービスです。リアルタイムの気象・水情・警報と桃園市のオープンデータを含む 114 レイヤー（RustGIS Hub 目録、実測値）を統合し、質疑応答・要約・自動レポートをすべて本機内で処理します。クラウド API キーは不要で、データは外部に送信されません。

作成者：HHHuang。ライセンス：MIT。ヘッダーロゴなし、鍵・個人情報なし。

## 機能
- レイヤー一覧／検索／統計：フィーチャ数、ジオメトリ種別、bbox、属性キー、サンプル
- 自然言語での質疑応答：実際のレイヤーデータのみに基づき出典を明示。データがない場合は「判定不能（cannot_judge）」と明示し、捏造しません
- 自動要約／レポート：複数レイヤーの統計整理、Markdown/HTML/CSV 出力、スナップショット差分（前回がない場合は null）
- 許可リスト操作：`load_layer` / `query_stats`。危険な操作 `refresh_cache` / `hub_refresh_basemaps` は `confirm=true` が必要
- 二言語 UI（繁体字中国語／English）。systemd socket activation、アイドル 600 秒で終了、mimalloc
- OGC API - Features（`/ogc`、`/ogc/conformance`、`/ogc/collections`、`/ogc/collections/{id}/items` GeoJSON、bbox/limit/offset/q、単一フィーチャ）、WFS 2.0（`/wfs`）、WMS 1.3（`/wms`）。114 レイヤーは Hub 目録からリアルタイム取得し、上流が失敗した場合は判定不能と明示します
- Telegram クエリ／通知の例（`telegram/`）、AI エージェント用 Skill（`SKILL.md`）、MCP 対応説明（`mcp/`、内蔵 MCP サーバーはありません）

## 前提と構成
```
RustGIS Hub 127.0.0.1:18790（レイヤー目録 / GeoJSON）
        |
taiwan-gis-ai 127.0.0.1:8931（Rust axum、本パッケージ）
        |
Ollama proxy 127.0.0.1:11435（qwen3.5:0.8b / qwen3.5:2b）
```
RustGIS Hub と Ollama（qwen3.5:0.8b、qwen3.5:2b）を別途用意してください。Hub／Ollama が起動していない場合は「判定不能」を返し、データや回答を捏造しません。

## クイックスタート
```bash
git clone https://github.com/thorughbred78ai-svg/taiwan-gis-ai
cd taiwan-gis-ai
cargo run --release        # http://127.0.0.1:8931
```
Release バイナリ（SHA256 と cosign 署名付き、`docs/SIGNING.md` 参照）も利用できます。

## 注意
本ツールは非公式の統合ツールです。防災・交通などの判断は主管機関の最新公告を優先してください。「判定不能」やデータなしは安全を意味しません。AI 出力は専門的判断を経る必要があり、行政処分や公式警報の唯一の根拠にはできません。

## 静的ホスト型デモ

https://thorughbred78ai-svg.github.io/flagship-demo.html#taiwan-gis-ai

スクリーンショットと合成サンプルのみ。バックエンド／ライブデータはありません。cannot_judge は安全を意味しません。
