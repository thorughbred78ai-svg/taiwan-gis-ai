#!/usr/bin/env python3
"""taiwan-gis-ai Telegram query/push example. Creator: HHHuang. MIT.

Token only from TELEGRAM_BOT_TOKEN env; chat whitelist
TELEGRAM_ALLOWED_CHAT_IDS. Commands: /health /layers /ask <q> /report /id
Subscription push helper: poll layer count, baseline first run (no
backfill), dedupe by count change. Not connected by default; run with
your own BotFather token to verify. AI summaries need professional
judgement; cannot-judge never means safe.
"""
import json, os, sys, time, urllib.request

BASE = os.environ.get("GIS_AI_BASE", "http://127.0.0.1:8931")
STATE = os.path.join(os.path.dirname(__file__), ".state.json")


def api(path, payload=None, timeout=180):
    data = json.dumps(payload).encode() if payload is not None else None
    req = urllib.request.Request(BASE + path, data=data,
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.load(r)


def fmt_health(j):
    return (f"taiwan-gis-ai {j.get('version')} status={j.get('status')} "
            f"hub={j.get('hub')} ollama={j.get('ollama')} "
            f"models={','.join(j.get('models') or [])}")


def fmt_layers(j):
    layers = j.get("layers") or []
    if not layers:
        return "無法判讀：圖層清單為空（Hub 未啟動？），不代表無事件。"
    lines = [f"圖層共 {j.get('count', len(layers))} 筆，前 10 筆："]
    lines += [f"- {l.get('id')}: {l.get('title')}" for l in layers[:10]]
    return "\n".join(lines)


def fmt_ask(j):
    if not j.get("judgeable", True):
        return f"無法判讀：{j.get('answer', '')}"
    return f"{j.get('answer', '')}\n（AI 摘要需專業判斷，非官方警報）"


def fmt_report(j):
    summary = j.get("summary") or j.get("answer") or ""
    if not summary:
        return "無法判讀：報告摘要為空（Hub/Ollama 未啟動？）。"
    return f"{summary}\n（AI 報告需專業判斷，非官方警報）"


def handle_command(text):
    parts = text.strip().split(maxsplit=1)
    cmd = parts[0].split("@")[0] if parts else ""
    arg = parts[1].strip() if len(parts) > 1 else ""
    if cmd == "/health":
        return fmt_health(api("/healthz", timeout=15))
    if cmd == "/layers":
        return fmt_layers(api("/api/layers", timeout=30))
    if cmd == "/ask" and arg:
        return fmt_ask(api("/api/ask", {"question": arg}))
    if cmd == "/report":
        return fmt_report(api("/api/report", {"kind": "realtime"}))
    return "指令：/health /layers /ask <問題> /report /id"


def poll_change(state, count):
    """Subscription push dedupe: baseline first run, notify on change."""
    if not state.get("baseline_done"):
        state["baseline_done"] = True
        state["last_count"] = count
        return None
    if count != state.get("last_count"):
        old = state.get("last_count")
        state["last_count"] = count
        return f"圖層數變化：{old} -> {count}"
    return None


def load_state():
    try:
        with open(STATE) as f:
            return json.load(f)
    except Exception:
        return {"offset": 0, "baseline_done": False, "last_count": None}


def save_state(s):
    with open(STATE, "w") as f:
        json.dump(s, f)


def tg(token, method, payload):
    req = urllib.request.Request(
        f"https://api.telegram.org/bot{token}/{method}",
        data=json.dumps(payload).encode(),
        headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=40) as r:
        return json.load(r)


def self_test():
    assert "1.0.0" in fmt_health({"version": "1.0.0", "status": "ok",
                                  "hub": "h", "ollama": "o", "models": ["m"]})
    assert "無法判讀" in fmt_layers({"layers": []})
    assert "無法判讀" in fmt_ask({"judgeable": False, "answer": "x"})
    st = {"baseline_done": False, "last_count": None}
    assert poll_change(st, 114) is None          # baseline, no backfill
    assert poll_change(st, 114) is None          # dedupe
    assert "114 -> 115" in poll_change(st, 115)  # change notifies
    print("self-test ok")
    return 0


def main():
    if "--self-test" in sys.argv:
        return self_test()
    if "--dry-run" in sys.argv:
        print(fmt_health(api("/healthz", timeout=15)))
        print(fmt_layers(api("/api/layers", timeout=30))[:500])
        return 0
    token = os.environ.get("TELEGRAM_BOT_TOKEN", "")
    allowed = {x.strip() for x in
               os.environ.get("TELEGRAM_ALLOWED_CHAT_IDS", "").split(",") if x.strip()}
    if not token:
        print("TELEGRAM_BOT_TOKEN not set; example not connected.", file=sys.stderr)
        return 2
    state = load_state()
    while True:
        try:
            updates = tg(token, "getUpdates",
                         {"offset": state["offset"], "timeout": 25}).get("result", [])
            for u in updates:
                state["offset"] = u["update_id"] + 1
                msg = u.get("message") or {}
                chat = str((msg.get("chat") or {}).get("id", ""))
                text = msg.get("text", "")
                if text.startswith("/id"):
                    tg(token, "sendMessage", {"chat_id": chat, "text": f"chat id: {chat}"})
                elif chat in allowed and text.startswith("/"):
                    try:
                        reply = handle_command(text)
                    except Exception as e:  # upstream failure = cannot judge
                        reply = f"無法判讀：{e}"
                    tg(token, "sendMessage", {"chat_id": chat, "text": reply[:4000]})
            save_state(state)
        except Exception as e:
            print(f"poll error: {e}", file=sys.stderr)
            time.sleep(10)


if __name__ == "__main__":
    sys.exit(main())
