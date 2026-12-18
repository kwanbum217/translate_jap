#!/usr/bin/env python3
"""Automatic policy enforcement for translate_jap orchestration.

Subcommands:
  spec <file>                Validate one worker spec (Change tier, Read first/AGENTS.md, TDD block).
  pre-commit                 Git pre-commit checks (staged specs, policy docs, hook sync).
  commit-msg <msg-file>      Git commit-msg checks (TDD test evidence, core-tier human approval).
  repo                       Validate repository policy wiring (docs, AGENTS links, hooks, pi extension sync).
  worker-start <spec> ...    Validate spec then exec `orca orchestration worker-start`.

Exit code 0 = pass, 1 = policy violation (message explains the fix).
"""
from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Iterable

ROOT = Path(__file__).resolve().parents[2]

POLICY_LINKS = [
    "docs/orchestration/TDD_DISPATCH.md",
    "docs/orchestration/APPROVAL_TIERS.md",
    "docs/orchestration/METRICS.md",
    "docs/orchestration/REVIEW_SHADOW.md",
    "docs/orchestration/shadow-log.md",
    "docs/orchestration/specs/00-spec-template.md",
]

# Paths that require a human approval trailer in the commit message.
CORE_PATHS = [
    "crates/core/",
    "crates/llm/",
    "crates/ml/",
    "crates/server/src/store.rs",
    "crates/server/src/api.rs",
]

TIERS = ("탐색", "일상", "핵심")
TDD_BUILDER_HEADING = "## TDD 필수 규칙 (반드시 준수)"
TDD_REVIEWER_HEADING = "## TDD 준수 검증 필수"
REVIEWER_MARKERS = ("TDD 준수", "TDD 검증", "TDD 체크리스트", TDD_REVIEWER_HEADING)


def run(cmd: list[str], cwd: Path = ROOT, check: bool = True) -> subprocess.CompletedProcess[str]:
    proc = subprocess.run(cmd, cwd=str(cwd), text=True, capture_output=True)
    if check and proc.returncode != 0:
        raise RuntimeError(f"command failed ({proc.returncode}): {' '.join(cmd)}\n{proc.stderr.strip()}")
    return proc


def section(text: str, heading: str) -> str | None:
    """Return body of a markdown `## Heading` section (until next same/higher heading)."""
    pat = re.compile(r"^##\s+" + re.escape(heading) + r"\s*$", re.MULTILINE)
    m = pat.search(text)
    if not m:
        return None
    rest = text[m.end():]
    nxt = re.search(r"^##\s+", rest, re.MULTILINE)
    return rest[: nxt.start()] if nxt else rest


def spec_problems(path: Path) -> list[str]:
    if not path.is_file():
        return [f"spec not found: {path}"]
    text = path.read_text(encoding="utf-8")
    name = path.name
    problems: list[str] = []
    first_lines = "\n".join(text.splitlines()[:3])
    is_reviewer = ("reviewer" in first_lines.lower()) or ("리뷰어" in first_lines)

    mission = section(text, "Mission")
    if mission is None or not mission.strip():
        problems.append("missing/empty `## Mission` section")

    tier = section(text, "Change tier")
    if tier is None:
        problems.append("missing `## Change tier` (탐색/일상/핵심 중 하나)")
    elif not any(t in tier for t in TIERS):
        problems.append("`## Change tier` must name one of: 탐색, 일상, 핵심")

    read_first = section(text, "Read first")
    if read_first is None:
        problems.append("missing `## Read first` section")
    elif "AGENTS.md" not in read_first:
        problems.append("`## Read first` must include `AGENTS.md`")

    if is_reviewer:
        if not any(marker in text for marker in REVIEWER_MARKERS):
            problems.append("reviewer spec must include TDD verification block (`## TDD 준수 검증 필수` 또는 TDD 준수/검증 체크리스트)")
    else:
        if TDD_BUILDER_HEADING not in text:
            problems.append("builder spec must include `## TDD 필수 규칙 (반드시 준수)` block")
        elif "실패하는 테스트를 먼저" not in text:
            problems.append("builder TDD block must require '실패하는 테스트를 먼저' (Red before Green)")

    if name != "00-spec-template.md":
        if not any(h in text for h in ("## Verification", "## Output", "## Steps", "## Required")):
            problems.append("spec must include Verification/Output/Steps/Required section")

    return problems


def staged_files() -> list[str]:
    out = run(["git", "diff", "--cached", "--name-only", "--diff-filter=ACMR"], check=False)
    if out.returncode != 0:
        return []
    return [line.strip() for line in out.stdout.splitlines() if line.strip()]


def staged_diff() -> str:
    out = run(["git", "diff", "--cached", "-U0"], check=False)
    return out.stdout if out.returncode == 0 else ""


def find_local_hook() -> Path:
    return Path.home() / ".pi" / "agent" / "extensions" / "orca-worker-mode.ts"


def sync_hook(auto_copy: bool) -> list[str]:
    problems: list[str] = []
    repo_hook = ROOT / "scripts" / "hooks" / "orca-worker-mode.ts"
    local_hook = find_local_hook()
    if not repo_hook.is_file():
        return [f"missing repo hook copy: {repo_hook}"]
    if not local_hook.parent.is_dir():
        return problems  # pi not installed on this machine
    if local_hook.is_file() and local_hook.read_bytes() == repo_hook.read_bytes():
        return problems
    if auto_copy:
        shutil.copyfile(repo_hook, local_hook)
        return problems
    problems.append(
        "local pi hook out of sync with scripts/hooks/orca-worker-mode.ts; "
        "run `bash scripts/policy/install_hooks.sh`"
    )
    return problems


def cmd_spec(args: argparse.Namespace) -> int:
    path = Path(args.file)
    if not path.is_absolute():
        path = (Path.cwd() / path).resolve()
    problems = spec_problems(path)
    if problems:
        print(f"❌ spec policy violation: {args.file}", file=sys.stderr)
        for p in problems:
            print(f"  - {p}", file=sys.stderr)
        return 1
    print(f"✅ spec policy OK: {args.file}")
    return 0


def cmd_repo(_args: argparse.Namespace) -> int:
    problems: list[str] = []
    for rel in POLICY_LINKS:
        if not (ROOT / rel).is_file():
            problems.append(f"missing policy file: {rel}")
    agents = (ROOT / "AGENTS.md").read_text(encoding="utf-8") if (ROOT / "AGENTS.md").is_file() else ""
    if not agents:
        problems.append("missing AGENTS.md")
    for rel in POLICY_LINKS:
        if rel not in agents:
            problems.append(f"AGENTS.md does not link policy file: {rel}")
    tmpl = ROOT / "docs/orchestration/specs/00-spec-template.md"
    if tmpl.is_file():
        text = tmpl.read_text(encoding="utf-8")
        if "## Change tier" not in text:
            problems.append("spec template missing `## Change tier`")
        if TDD_BUILDER_HEADING not in text:
            problems.append("spec template missing builder TDD block")
    hooks_path = run(["git", "config", "--get", "core.hooksPath"], check=False)
    if hooks_path.stdout.strip() != ".githooks":
        problems.append("git hooksPath is not `.githooks`; run `bash scripts/policy/install_hooks.sh`")
    problems.extend(sync_hook(auto_copy=False))
    for rel in (".githooks/pre-commit", ".githooks/commit-msg"):
        if not (ROOT / rel).is_file():
            problems.append(f"missing git hook: {rel}")
    if problems:
        print("❌ repository policy check failed:", file=sys.stderr)
        for p in problems:
            print(f"  - {p}", file=sys.stderr)
        return 1
    print("✅ repository policy OK")
    return 0


def cmd_pre_commit(_args: argparse.Namespace) -> int:
    files = staged_files()
    problems: list[str] = []
    for rel in files:
        if rel.startswith("docs/orchestration/specs/") and rel.endswith(".md"):
            if Path(rel).name == "00-spec-template.md":
                continue
            for p in spec_problems(ROOT / rel):
                problems.append(f"{rel}: {p}")
    # Keep local pi hook in sync automatically when pi exists.
    problems.extend(sync_hook(auto_copy=True))
    if problems:
        print("❌ pre-commit policy check failed:", file=sys.stderr)
        for p in problems:
            print(f"  - {p}", file=sys.stderr)
        print("Fix the spec (see docs/orchestration/TDD_DISPATCH.md, APPROVAL_TIERS.md) and retry.", file=sys.stderr)
        return 1
    return 0


def message_has_trailer(msg: str, key: str) -> bool:
    return re.search(rf"^{re.escape(key)}:\s*\S+", msg, re.MULTILINE | re.IGNORECASE) is not None


def cmd_commit_msg(args: argparse.Namespace) -> int:
    msg_path = Path(args.msg_file)
    msg = msg_path.read_text(encoding="utf-8") if msg_path.is_file() else ""
    if re.match(r"^(Merge|Revert)\b", msg.strip()):
        return 0

    files = staged_files()
    diff = staged_diff()
    problems: list[str] = []

    # 1) TDD evidence: staged Rust changes must add tests (or carry a TDD-Exempt trailer).
    rust_changed = [
        f for f in files
        if f.startswith("crates/") and f.endswith(".rs") and not f.startswith("crates/ui/")
    ]
    ui_changed = [f for f in files if f.startswith("crates/ui/") and (f.endswith(".rs") or f.endswith(".css"))]
    test_added = bool(
        re.search(r"^\+.*#\[(?:tokio::)?test\]", diff, re.MULTILINE)
        or any("/tests/" in f for f in files)
    )
    if (rust_changed or ui_changed) and not test_added:
        if not message_has_trailer(msg, "TDD-Exempt"):
            problems.append(
                "staged Rust/UI changes add no tests (need added `#[test]`/`#[tokio::test]` or a tests/ file). "
                "Add a failing-first test, or add commit trailer `TDD-Exempt: <reason>`."
            )

    # 2) Core tier requires human approval trailer.
    core_touched = [f for f in files if any(f == p or f.startswith(p) for p in CORE_PATHS)]
    if core_touched and not message_has_trailer(msg, "Human-Approved"):
        problems.append(
            "core-tier files changed (" + ", ".join(core_touched[:5])
            + ("…" if len(core_touched) > 5 else "") + "); "
            "obtain human approval (APPROVAL_TIERS.md) and add commit trailer `Human-Approved: <who/date>`."
        )

    if problems:
        print("❌ commit-msg policy check failed:", file=sys.stderr)
        for p in problems:
            print(f"  - {p}", file=sys.stderr)
        return 1
    return 0


def cmd_worker_start(argv: list[str]) -> int:
    if len(argv) < 1:
        print("usage: check_policy.py worker-start <spec-file> [orca worker-start args...]", file=sys.stderr)
        return 2
    spec = Path(argv[0])
    spec_abs = spec if spec.is_absolute() else (Path.cwd() / spec).resolve()
    problems = spec_problems(spec_abs)
    if problems:
        print(f"❌ refusing worker-start: spec policy violation: {argv[0]}", file=sys.stderr)
        for p in problems:
            print(f"  - {p}", file=sys.stderr)
        return 1
    remaining = argv[1:]
    cmd = ["orca", "orchestration", "worker-start"]
    if "--environment" not in remaining:
        cmd += ["--environment", "local"]
    cmd += ["--spec-file", str(spec_abs)]
    if "--worktree" not in remaining:
        cmd += ["--worktree", "current"]
    cmd += remaining
    os.execvp(cmd[0], cmd)
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_spec = sub.add_parser("spec")
    p_spec.add_argument("file")
    p_spec.set_defaults(func=cmd_spec)

    p_pre = sub.add_parser("pre-commit")
    p_pre.set_defaults(func=cmd_pre_commit)

    p_msg = sub.add_parser("commit-msg")
    p_msg.add_argument("msg_file")
    p_msg.set_defaults(func=cmd_commit_msg)

    p_repo = sub.add_parser("repo")
    p_repo.set_defaults(func=cmd_repo)

    p_ws = sub.add_parser("worker-start")
    p_ws.add_argument("args", nargs=argparse.REMAINDER)

    args = parser.parse_args()
    if args.cmd == "worker-start":
        return cmd_worker_start(args.args)
    return int(args.func(args))


if __name__ == "__main__":
    raise SystemExit(main())
