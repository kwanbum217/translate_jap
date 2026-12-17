#!/usr/bin/env python3
"""로컬 Ollama 워밍업 + 텍스트 번역 속도 벤치마크 (translate_jap PLAN.md 부록).

사용:
    python3 scripts/bench_ollama.py            # 워밍업 후 텍스트 프롬프트 크기별 측정
    python3 scripts/bench_ollama.py --warm-only
모델명은 환경변수 OLLAMA_MODEL 로 바꿀 수 있다.
"""
import json
import os
import sys
import time
import urllib.request

def _normalize_ollama_url(raw: str) -> str:
    """OLLAMA_HOST 는 서버 바인드 주소(예: 0.0.0.0)일 수 있으므로 클라이언트 URL 로 정규화한다."""
    raw = raw.strip().rstrip("/")
    scheme = "http://"
    if raw.startswith("https://"):
        scheme, raw = "https://", raw[len("https://"):]
    elif raw.startswith("http://"):
        raw = raw[len("http://"):]
    if ":" in raw and not raw.endswith("]") and raw.rsplit(":", 1)[1].isdigit():
        host, port = raw.rsplit(":", 1)
    else:
        host, port = raw, "11434"
    if host in ("0.0.0.0", "::", "[::]"):
        host = "127.0.0.1"
    return f"{scheme}{host}:{port}"


BASE = _normalize_ollama_url(
    os.environ.get("OLLAMA_BASE_URL") or os.environ.get("OLLAMA_HOST") or "http://localhost:11434"
)
MODEL = os.environ.get(
    "OLLAMA_MODEL",
    "richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS",
)
NUM_CTX = 8192

SAMPLE = "1. おい、起きろ。授業が始まるぞ。\n"


def chat(prompt: str, num_predict: int = 256, label: str = "") -> dict:
    body = {
        "model": MODEL,
        "messages": [{"role": "user", "content": prompt}],
        "stream": False,
        "think": False,
        "keep_alive": -1,
        "options": {
            "num_ctx": NUM_CTX,
            "temperature": 0.2,
            "num_predict": num_predict,
        },
    }
    req = urllib.request.Request(
        f"{BASE}/api/chat",
        data=json.dumps(body).encode(),
        headers={"Content-Type": "application/json"},
    )
    t0 = time.time()
    with urllib.request.urlopen(req, timeout=900) as r:
        d = json.loads(r.read())
    wall = time.time() - t0
    ev = d.get("eval_count", 0)
    ed = max(d.get("eval_duration", 1) / 1e9, 1e-9)
    pe = d.get("prompt_eval_count", 0)
    pd = max(d.get("prompt_eval_duration", 1) / 1e9, 1e-9)
    print(
        f"[{label}] wall={wall:.1f}s load={d.get('load_duration', 0) / 1e9:.2f}s "
        f"prompt={pe}t/{pd:.2f}s ({pe / pd:.0f}t/s) "
        f"gen={ev}t/{ed:.2f}s ({ev / ed:.1f}t/s)",
        flush=True,
    )
    return d


def main() -> None:
    print(f"model={MODEL} num_ctx={NUM_CTX}", flush=True)
    chat("안녕", num_predict=8, label="warmup")
    if "--warm-only" in sys.argv:
        return

    head = "다음 일본어 만화 대사를 한국어로 번역해줘. 번호 유지, 번역문만.\n\n"
    for n, label in [(5, "small ~50t"), (40, "medium ~400t"), (100, "large ~1000t")]:
        chat(head + SAMPLE * n, num_predict=200, label=label)
    chat("한국어로 400자 정도의 짧은 소설을 써줘.", num_predict=400, label="long gen")


if __name__ == "__main__":
    main()
