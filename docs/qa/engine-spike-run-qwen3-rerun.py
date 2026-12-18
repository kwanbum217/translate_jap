#!/usr/bin/env python3
"""Rerun of engine-spike-run-standalone.py for Qwen3 8B (spike R2).

Differences from engine-spike-run-standalone.py (original kept unchanged):
- `think` and `keep_alive` are sent at the TOP level of the /api/chat payload
  (Ollama ignores them when nested under `options`; the original run had them nested).
- Records Ollama timing fields (total_duration, load_duration, eval_count, ...) per request.
- Stops retrying nothing; a failed request is recorded with ok=false and the error string.
- Writes to a NEW output file (never overwrites an existing result).

Usage: python3 -I engine-spike-run-qwen3-rerun.py <model> <input.json> <output.json>
"""
import json, sys, time, urllib.request

OLLAMA = "http://127.0.0.1:11434"
SYSTEM = "일본어 만화 대사를 한국어로 번역하라. 설명 없이 번역문만 출력하라. 한국어 자연스럽게."


def ollama_chat(model, system, user, temperature=0.2):
    payload = {
        "model": model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user},
        ],
        "stream": False,
        "think": False,
        "keep_alive": -1,
        "options": {"temperature": temperature, "num_ctx": 8192},
    }
    data = json.dumps(payload).encode()
    req = urllib.request.Request(
        f"{OLLAMA}/api/chat", data=data, headers={"Content-Type": "application/json"}
    )
    t0 = time.perf_counter()
    try:
        with urllib.request.urlopen(req, timeout=300) as resp:
            body = resp.read()
        elapsed_ms = int((time.perf_counter() - t0) * 1000)
        obj = json.loads(body)
        msg = obj.get("message", {})
        return {
            "ok": True,
            "content": msg.get("content", ""),
            "thinking_present": bool(msg.get("thinking")),
            "elapsed_ms": elapsed_ms,
            "total_duration_ms": (obj.get("total_duration") or 0) // 1_000_000,
            "load_duration_ms": (obj.get("load_duration") or 0) // 1_000_000,
            "prompt_eval_count": obj.get("prompt_eval_count"),
            "eval_count": obj.get("eval_count"),
        }
    except Exception as e:  # record and continue; no silent retry
        return {
            "ok": False,
            "content": "",
            "error": str(e),
            "elapsed_ms": int((time.perf_counter() - t0) * 1000),
        }


def translate_region(model, jp, page_ctx):
    user = f"[페이지 문맥(앞뒤 영역)]\n{page_ctx}\n\n[번역 대상]\n{jp}\n"
    return ollama_chat(model, SYSTEM, user)


def main():
    model, infile, outfile = sys.argv[1], sys.argv[2], sys.argv[3]
    with open(infile, encoding="utf-8") as f:
        data = json.load(f)
    results = {
        "model": model,
        "system": SYSTEM,
        "runner": "engine-spike-run-qwen3-rerun.py (think/keep_alive top-level)",
        "pages": [],
        "summary": {"total_regions": 0, "ok": 0, "fail": 0, "total_ms": 0},
    }
    for page in data["pages"]:
        page_result = {
            "page_idx": page["page_idx"],
            "page_number": page["page_number"],
            "original_file": page["original_file"],
            "regions": [],
        }
        all_jp = [r["jp"] for r in page["regions"] if r.get("jp")]
        ctx = " / ".join(all_jp) if all_jp else "(없음)"
        for r in page["regions"]:
            jp = r.get("jp", "")
            if not jp:
                continue
            res = translate_region(model, jp, ctx)
            entry = {
                "idx": r["idx"],
                "class": r["class"],
                "jp": jp,
                "ko": res.get("content", ""),
                "ok": res.get("ok", False),
                "elapsed_ms": res.get("elapsed_ms", 0),
                "error": res.get("error"),
                "eval_count": res.get("eval_count"),
                "load_duration_ms": res.get("load_duration_ms"),
                "thinking_present": res.get("thinking_present"),
            }
            page_result["regions"].append(entry)
            s = results["summary"]
            s["total_regions"] += 1
            s["ok" if res.get("ok") else "fail"] += 1
            s["total_ms"] += res.get("elapsed_ms", 0)
            print(f"[{s['total_regions']:02d}] p{page['page_number']} r{r['idx']} ok={res.get('ok')} {res.get('elapsed_ms')}ms", flush=True)
        results["pages"].append(page_result)
    with open(outfile, "w", encoding="utf-8") as f:
        json.dump(results, f, ensure_ascii=False, indent=2)
    s = results["summary"]
    print(f"Model: {model}  Regions: {s['total_regions']}  OK: {s['ok']}  FAIL: {s['fail']}  total_ms: {s['total_ms']}")
    print(f"Output: {outfile}")


if __name__ == "__main__":
    main()
