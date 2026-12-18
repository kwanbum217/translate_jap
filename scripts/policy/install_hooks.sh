#!/usr/bin/env bash
# Install repository policy enforcement:
#  - git hooks (.githooks/pre-commit, .githooks/commit-msg)
#  - local pi worker-mode extension synced from scripts/hooks/orca-worker-mode.ts
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

git config core.hooksPath .githooks
chmod +x .githooks/pre-commit .githooks/commit-msg \
  scripts/policy/check_policy.py scripts/policy/worker_start.py scripts/policy/install_hooks.sh

if [ -d "$HOME/.pi/agent" ]; then
  mkdir -p "$HOME/.pi/agent/extensions"
  if [ -f "$HOME/.pi/agent/extensions/orca-worker-mode.ts" ] && \
     ! cmp -s scripts/hooks/orca-worker-mode.ts "$HOME/.pi/agent/extensions/orca-worker-mode.ts"; then
    cp "$HOME/.pi/agent/extensions/orca-worker-mode.ts" \
       "$HOME/.pi/agent/extensions/orca-worker-mode.ts.bak-$(date +%Y%m%d%H%M%S)"
  fi
  cp scripts/hooks/orca-worker-mode.ts "$HOME/.pi/agent/extensions/orca-worker-mode.ts"
  echo "synced ~/.pi/agent/extensions/orca-worker-mode.ts"
fi

echo "policy enforcement installed (git hooksPath=.githooks)"
python3 scripts/policy/check_policy.py repo
