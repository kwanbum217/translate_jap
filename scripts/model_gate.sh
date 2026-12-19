#!/usr/bin/env bash
#
# scripts/model_gate.sh — 번역 모델 후보 한 줄 게이트
#
# 모델 후보를 고정 기준으로 콜드 실행해 판정한다. Ollama 호출은
# translate-jap 바이너리가 수행하며, 이 스크립트는 직접 호출하지 않는다.
#
# 사용:
#   scripts/model_gate.sh <ollama-model> [--from N --to M] [--out DIR]
#
#   <ollama-model>  Ollama 모델명
#                   (예: huihui_ai/Qwen3.8-abliterated:27b-q3_K)
#   --from N        시작 페이지, 1-based inclusive (기본 1)
#   --to M          끝 페이지, 1-based inclusive (기본 36)
#   --out DIR       게이트 산출물 디렉터리
#                   (기본: data/outputs/model-gate-<UTC시각>)
#
# 샘플: 기본 ~/Downloads/山姫の実 好美 第3話 (36p, 01.webp .. 36.webp)
#       MODEL_GATE_SAMPLE_DIR 로 대체 가능.
#
# 콜드 실행 조건:
#   - 신규 임시 데이터 디렉터리(캐시/DB 없음)
#   - --force --json (번역·렌더 캐시 무시, 배치 요약 JSON 출력)
#   - TRANSLATE_JAP_MODELS_DIR=data/models (로컬 ONNX 모델 고정)
#
# 산출물: <out>/run.log (uptime 시작/종료 + /usr/bin/time -l 기록 통합)
#         <out>/translation.json (translate-jap 번역 문서)
#         stdout: scripts/model_gate_report.py 판정 JSON
#
# 종료 코드: 보고서의 판정 코드(0 통과 / 1 불합격 / 2 입력 오류)
set -euo pipefail

usage() {
  echo "usage: $0 <ollama-model> [--from N --to M] [--out DIR]" >&2
  echo "  <ollama-model>  Ollama 모델명" >&2
  echo "                  (예: huihui_ai/Qwen3.8-abliterated:27b-q3_K)" >&2
  echo "  --from N        시작 페이지 1-based inclusive (기본 1)" >&2
  echo "  --to M          끝 페이지 1-based inclusive (기본 36)" >&2
  echo "  --out DIR       게이트 산출물 디렉터리" >&2
  echo "                  (기본: data/outputs/model-gate-<UTC시각>)" >&2
  exit 2
}

[ $# -ge 1 ] || usage
MODEL="$1"
shift

FROM=1
TO=36
OUT=""
while [ $# -gt 0 ]; do
  case "$1" in
    --from)
      FROM="$2"
      shift 2
      ;;
    --to)
      TO="$2"
      shift 2
      ;;
    --out)
      OUT="$2"
      shift 2
      ;;
    -h | --help)
      usage
      ;;
    *)
      echo "unknown argument: $1" >&2
      usage
      ;;
  esac
done

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SAMPLE_DIR="${MODEL_GATE_SAMPLE_DIR:-$HOME/Downloads/山姫の実 好美 第3話}"
BIN=""
for cand in "$REPO_ROOT/target/release/translate-jap" "$REPO_ROOT/target/debug/translate-jap"; do
  if [ -x "$cand" ]; then
    BIN="$cand"
    break
  fi
done
[ -n "$BIN" ] || {
  echo "model_gate: translate-jap 바이너리를 찾지 못했습니다" >&2
  echo "  cargo build --release -p translate-jap-server 로 미리 빌드하십시오." >&2
  exit 3
}
[ -d "$SAMPLE_DIR" ] || {
  echo "model_gate: 샘플 디렉터리가 없습니다: $SAMPLE_DIR" >&2
  echo "  MODEL_GATE_SAMPLE_DIR 로 다른 샘플 경로를 지정하십시오." >&2
  exit 3
}

OUT="${OUT:-$REPO_ROOT/data/outputs/model-gate-$(date -u +%Y%m%d-%H%M%S)}"
mkdir -p "$OUT"

# 콜드 실행을 위해 신규 임시 데이터 디렉터리 사용(캐시·DB 없음), 종료 시 정리.
DATA_DIR="$(mktemp -d "${TMPDIR:-/tmp}/tj-gate-data.XXXXXX")"
trap 'rm -rf "$DATA_DIR"' EXIT

RUN_LOG="$OUT/run.log"
TRANSLATE_OUT="$OUT/translate.stdout"

export TRANSLATE_JAP_DATA_DIR="$DATA_DIR"
export TRANSLATE_JAP_MODELS_DIR="$REPO_ROOT/data/models"
export OLLAMA_MODEL="$MODEL"

{
  echo "### model_gate start $(date -u +%Y-%m-%dT%H:%M:%SZ) model=$MODEL from=$FROM to=$TO"
  uptime
  echo
} | tee "$RUN_LOG"

set +e
/usr/bin/time -l "$BIN" translate "$SAMPLE_DIR" \
  --from "$FROM" --to "$TO" --out "$OUT" --force --json \
  >"$TRANSLATE_OUT" 2>&1
translate_status=$?
set -e

{
  cat "$TRANSLATE_OUT"
  echo
  echo "### model_gate end $(date -u +%Y-%m-%dT%H:%M:%SZ) translate_exit=$translate_status"
  uptime
  echo
} >> "$RUN_LOG"

cat "$RUN_LOG"

REPORT="$REPO_ROOT/scripts/model_gate_report.py"
python3 "$REPORT" "$RUN_LOG" "$OUT/translation.json" --model "$MODEL"
report_status=$?

exit "$report_status"
