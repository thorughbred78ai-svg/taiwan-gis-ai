#!/usr/bin/env python3
"""Offline unit tests for telegram/bot.py. Creator: HHHuang. MIT."""
import os, sys, unittest
sys.path.insert(0, os.path.dirname(__file__))
import bot


class FmtTest(unittest.TestCase):
    def test_health(self):
        s = bot.fmt_health({"version": "1.0.0", "status": "ok", "hub": "h",
                            "ollama": "o", "models": ["qwen3.5:0.8b"]})
        self.assertIn("1.0.0", s)

    def test_layers_empty_cannot_judge(self):
        self.assertIn("無法判讀", bot.fmt_layers({"layers": []}))

    def test_ask_unjudgeable(self):
        self.assertIn("無法判讀", bot.fmt_ask({"judgeable": False, "answer": "x"}))

    def test_poll_dedupe_baseline(self):
        st = {"baseline_done": False, "last_count": None}
        self.assertIsNone(bot.poll_change(st, 114))
        self.assertIsNone(bot.poll_change(st, 114))
        self.assertIn("115", bot.poll_change(st, 115))


if __name__ == "__main__":
    unittest.main()
