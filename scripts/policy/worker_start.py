#!/usr/bin/env python3
"""Validate a worker spec and start an Orca worker (enforced wrapper).

Usage:
  python3 scripts/policy/worker_start.py <spec-file> [orca worker-start args...]

Defaults added when absent: --environment local, --worktree current, --spec-file <spec>.
Receipt example:
  python3 scripts/policy/worker_start.py docs/orchestration/specs/33-x.md \
    --agent pi --model openrouter/recursive/flint-v1.1:free --task-title "..." --json \
    > docs/orchestration/receipts/33-x.json
"""
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_policy  # noqa: E402

if __name__ == "__main__":
    raise SystemExit(check_policy.cmd_worker_start(sys.argv[1:]))
