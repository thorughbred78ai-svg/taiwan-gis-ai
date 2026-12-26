# Security Policy / 資安政策

Creator: HHHuang. License: MIT.

## Supported versions / 支援版本
Only the latest release (v1.0.0) is supported. / 僅支援最新版本。

## Reporting / 通報
Please report vulnerabilities via GitHub Issues (or a private security
advisory if enabled). Do not include secrets, tokens, or personal data in
reports. / 請透過 GitHub Issues 通報，勿附金鑰或個資。

## Design boundaries / 設計邊界
- Binds `127.0.0.1:8931` only, no login: do not expose to the internet.
  本機綁定、無登入，勿公開至網際網路。
- No cloud API key is required or stored. Questions, layer data and
  snapshots stay on the local machine. 免雲端金鑰；資料不出本機。
- Upstream access is whitelisted to the local RustGIS Hub
  (`127.0.0.1:18790`) and Ollama proxy (`127.0.0.1:11435`); GeoJSON URLs
  outside the Hub whitelist are rejected (SSRF guard). Models are
  whitelisted to qwen3.5:0.8b/2b. 上游與模型皆白名單。
- Actions are whitelisted; dangerous actions require `confirm=true`.
  操作白名單，危險操作需確認。
- Telegram example reads its token only from the environment and enforces
  a chat whitelist. Telegram 範例 token 只讀環境變數並有白名單。
- Release binaries ship with SHA256 checksums and a cosign signature
  bundle; see `docs/SIGNING.md`. Release 附 SHA256 與 cosign 簽章。
- Unofficial tool; AI output needs professional judgement.
  非官方工具；AI 輸出需專業判斷。
