#!/usr/bin/env python3
"""Orca orchestration inbox metrics for docs/orchestration/METRICS.md.

Reads the JSON emitted by:
  orca orchestration inbox --run <run_id> --limit 200 --full --json

Prints:
  1. A per-sender timeline (first/last message, counts by type).
  2. Coordinator response lag after each worker message (status/question/escalation/worker_done).
  3. A Markdown summary ready to paste into METRICS.md.

Usage:
  python3 scripts/orca_metrics.py --inbox /tmp/inbox_full.json
  orca orchestration inbox --run <id> --limit 200 --full --json | python3 scripts/orca_metrics.py
"""
from __future__ import annotations

import argparse
import datetime as dt
import json
import sys
from collections import defaultdict
from typing import Any

COORDINATOR_PREFIX = "term_"
WORKER_TYPES = ("worker_done", "status", "question", "escalation")


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inbox", help="Path to inbox JSON (default: stdin)")
    parser.add_argument(
        "--terminal",
        default="",
        help="Coordinator terminal handle to treat as coordinator sender",
    )
    return parser.parse_args()


def load_messages(path: str | None) -> list[dict[str, Any]]:
    if path:
        with open(path, encoding="utf-8") as fh:
            data = json.load(fh)
    else:
        data = json.load(sys.stdin)
    result = data.get("result", data)
    messages = result.get("messages", [])
    if not isinstance(messages, list):
        raise SystemExit("inbox JSON has no result.messages list")
    return messages


def parse_ts(raw: str | None) -> dt.datetime | None:
    if not raw:
        return None
    try:
        return dt.datetime.fromisoformat(raw.replace("Z", "+00:00"))
    except ValueError:
        return None


def fmt_delta(seconds: float | None) -> str:
    if seconds is None:
        return "-"
    sign = "-" if seconds < 0 else ""
    seconds = abs(seconds)
    if seconds < 60:
        return f"{sign}{int(seconds)}s"
    if seconds < 3600:
        return f"{sign}{int(seconds // 60)}m"
    return f"{sign}{int(seconds // 3600)}h{int((seconds % 3600) // 60):02d}m"


def main() -> int:
    args = parse_args()
    messages = load_messages(args.inbox)
    if not messages:
        print("no messages")
        return 0

    # Oldest first.
    messages.sort(key=lambda m: m.get("created_at") or m.get("createdAt") or "")

    per_sender: dict[str, dict[str, Any]] = {}
    coord_msgs: list[tuple[str, dt.datetime]] = []

    for msg in messages:
        sender = msg.get("from_handle") or msg.get("fromHandle") or "?"
        ts = parse_ts(msg.get("created_at") or msg.get("createdAt"))
        entry = per_sender.setdefault(
            sender,
            {"first": ts, "last": ts, "counts": defaultdict(int), "first_status": None},
        )
        if ts:
            if entry["first"] is None or ts < entry["first"]:
                entry["first"] = ts
            if entry["last"] is None or ts > entry["last"]:
                entry["last"] = ts
        mtype = msg.get("type") or "unknown"
        entry["counts"][mtype] += 1
        if mtype == "status":
            entry["first_status"] = entry["first_status"] or ts
    if args.terminal:
        coord_msgs = [
            (msg.get("from_handle") or "?", parse_ts(msg.get("created_at")))
            for msg in messages
            if (msg.get("from_handle") == args.terminal)
            and parse_ts(msg.get("created_at"))
        ]

    print("## Sender timeline (oldest → newest)\n")
    print("| Sender | Messages | Types | First | Last | Span |")
    print("|---|---:|---|---|---|---|")
    for sender, info in sorted(
        per_sender.items(), key=lambda kv: kv[1]["first"] or dt.datetime.min.replace(tzinfo=dt.timezone.utc)
    ):
        types = ", ".join(f"{k}:{v}" for k, v in sorted(info["counts"].items()))
        span = (
            fmt_delta((info["last"] - info["first"]).total_seconds())
            if info["first"] and info["last"]
            else "-"
        )
        first = info["first"].strftime("%m-%d %H:%M") if info["first"] else "-"
        last = info["last"].strftime("%m-%d %H:%M") if info["last"] else "-"
        short = sender if len(sender) <= 42 else sender[:20] + "…" + sender[-18:]
        print(f"| `{short}` | {sum(info['counts'].values())} | {types} | {first} | {last} | {span} |")

    print("\n## Worker message log (report lag inputs)\n")
    print("| Time | Type | Sender | Subject |")
    print("|---|---|---|---|")
    for msg in messages:
        if msg.get("type") not in WORKER_TYPES:
            continue
        ts = parse_ts(msg.get("created_at") or msg.get("createdAt"))
        sender = msg.get("from_handle") or "?"
        if args.terminal and sender == args.terminal:
            continue
        subject = (msg.get("subject") or "").replace("|", "\\|")[:80]
        t = ts.strftime("%m-%d %H:%M") if ts else "-"
        short = sender if len(sender) <= 24 else "…" + sender[-18:]
        print(f"| {t} | {msg.get('type')} | `{short}` | {subject} |")

    if args.terminal:
        print(f"\n## Coordinator (`{args.terminal}`) response lag\n")
        print("| Worker msg | Worker time | Next coordinator msg | Lag |")
        print("|---|---|---|---|")
        for msg in messages:
            sender = msg.get("from_handle") or "?"
            if sender == args.terminal or msg.get("type") not in ("question", "escalation"):
                continue
            wts = parse_ts(msg.get("created_at") or msg.get("createdAt"))
            if not wts:
                continue
            next_coord = next(
                (cts for _, cts in coord_msgs if cts and cts >= wts), None
            )
            lag = fmt_delta((next_coord - wts).total_seconds()) if next_coord else "미응답"
            nxt = next_coord.strftime("%m-%d %H:%M") if next_coord else "-"
            print(
                f"| {msg.get('id')} | {wts.strftime('%m-%d %H:%M')} | {nxt} | {lag} |"
            )

    print("\n## Paste-ready rows\n")
    print("| 작업 / dispatch | 모델 | tier | t0 | t3 | Lead | 검증 t4 | First-pass? | Rework | Escaped defect | 테스트 증감 | 비고 |")
    print("|---|---|---|---|---|---|---|---|---|---|---|---|")
    print("|  |  |  |  |  |  |  |  |  |  |  |  |")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
