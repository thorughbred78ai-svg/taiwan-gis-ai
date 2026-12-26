# Telegram example / Telegram 範例

Creator: HHHuang. License: MIT. **Not connected by default** — run it with
your own BotFather token to verify. 預設未連接，請以自己的 token 驗證。

```bash
# Token 只放環境變數（建議 ~/.config/... mode 600 的 env 檔），勿入 repo、勿經聊天
export TELEGRAM_BOT_TOKEN=<your-token>
export TELEGRAM_ALLOWED_CHAT_IDS=你的chat_id   # 先傳 /id 給 bot 取得
export GIS_AI_BASE=http://127.0.0.1:8931
python3 telegram/bot.py
python3 telegram/bot.py --self-test   # offline checks
python3 telegram/bot.py --dry-run     # query local API once, no Telegram
```

Commands: `/health`, `/layers`, `/ask <question>`, `/report`, `/id`.
Only whitelisted chats are answered (except `/id`). Subscription push:
poll `/api/layers` count / `/api/snapshots` on a schedule (systemd timer /
cron), baseline on first run (no backfill), dedupe by layer id + count,
and forward changes. AI 摘要需專業判斷、非官方警報；無法判讀不代表安全。
