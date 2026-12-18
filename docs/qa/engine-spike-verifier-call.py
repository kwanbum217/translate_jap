#!/usr/bin/env python3
"""Hybrid (D) verifier measurement for spike R2.

Sends ONE request to the Qwen4-35B verifier for the flagged regions of one page.
Input: all JP lines of the page + the current TranslateGemma KO candidate for each flagged region.
Output (expected JSON): [{"idx": n, "verdict": "accept|fix|retranslate", "ko": "..."}].
Records wall latency, Ollama timing fields and the verifier's edits. Writes a NEW result file.

Usage: python3 -I engine-spike-verifier-call.py <input_pages.json> <translategemma_result.json> <page_file> <out.json>
"""
import json, sys, time, urllib.request

OLLAMA = "http://127.0.0.1:11434"
MODEL = "richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS"
SCHEMA = {
    "type": "array",
    "items": {
        "type": "object",
        "properties": {
            "idx": {"type": "integer"},
            "verdict": {"type": "string", "enum": ["accept", "fix", "retranslate"]},
            "ko": {"type": "string"},
        },
        "required": ["idx", "verdict", "ko"],
    },
}
SYSTEM = (
    "너는 일본어 만화 번역 검증자다. 각 영역의 한국어 후보가 원문 의미와 맞는지 확인하라. "
    "후보가 원문과 맞고 자연스러우면 accept, 일부만 고치면 fix, 의미가 틀리거나 설명·여러 후보가 섞였으면 retranslate 로 판정하라. "
    "fix/retranslate 이면 ko 에 최종 한국어 번역문 한 개만 넣어라. 설명 문장 금지. 출력은 JSON 배열만."
)


def main():
    inp, gem_path, page_file, out = sys.argv[1:5]
    inp_doc = json.load(open(inp, encoding="utf-8"))
    gem = json.load(open(gem_path, encoding="utf-8"))
    page = next(p for p in inp_doc["pages"] if p["original_file"] == page_file)
    gem_page = next(p for p in gem["pages"] if p["original_file"] == page_file)
    cand = {r["idx"]: r["ko"] for r in gem_page["regions"]}
    all_lines = "\n".join(f"{r['idx']}: {r['jp']}" for r in page["regions"] if r.get("jp"))
    flagged = [r for r in page["regions"] if r["idx"] in FLAG_SET]
    fl_lines = "\n".join(
        f"- idx {r['idx']} | 원문: {r['jp']} | 현재 후보: {cand.get(r['idx'], '').strip()}" for r in flagged
    )
    user = (
        f"[페이지 전체 원문]\n{all_lines}\n\n"
        f"[검증 대상 영역(플래그됨)]\n{fl_lines}\n\n"
        "각 대상 영역에 대해 JSON 배열로 답하라. 예: [{\"idx\":0,\"verdict\":\"fix\",\"ko\":\"...\"}]"
    )
    payload = {
        "model": MODEL,
        "messages": [{"role": "system", "content": SYSTEM}, {"role": "user", "content": user}],
        "stream": False,
        "think": False,
        "keep_alive": -1,
        "format": SCHEMA,
        "options": {"temperature": 0.2, "num_ctx": 8192, "num_predict": 1024},
    }
    req = urllib.request.Request(
        f"{OLLAMA}/api/chat", data=json.dumps(payload).encode(), headers={"Content-Type": "application/json"}
    )
    t0 = time.perf_counter()
    with urllib.request.urlopen(req, timeout=900) as resp:
        obj = json.loads(resp.read())
    wall_ms = int((time.perf_counter() - t0) * 1000)
    content = obj.get("message", {}).get("content", "")
    result = {
        "model": MODEL,
        "page_file": page_file,
        "flagged_idx": sorted(FLAG_SET),
        "wall_ms": wall_ms,
        "load_duration_ms": (obj.get("load_duration") or 0) // 1_000_000,
        "prompt_eval_count": obj.get("prompt_eval_count"),
        "eval_count": obj.get("eval_count"),
        "raw": content,
    }
    try:
        result["verdicts"] = json.loads(content)
        result["parse_ok"] = True
    except Exception as e:
        result["verdicts"] = []
        result["parse_ok"] = False
        result["parse_error"] = str(e)
    with open(out, "w", encoding="utf-8") as f:
        json.dump(result, f, ensure_ascii=False, indent=2)
    print(json.dumps({k: v for k, v in result.items() if k != "raw"}, ensure_ascii=False))


FLAG_SET = set()
if __name__ == "__main__":
    # flagged region idx list is passed as 5th arg, comma separated
    FLAG_SET = {int(x) for x in sys.argv[5].split(",")}
    main()
