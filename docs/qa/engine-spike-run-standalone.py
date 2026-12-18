#!/usr/bin/env python3
"""Run standalone translation engine (B or C) over input_pages.json via Ollama API.
Records per-request latency, saves results JSON. Read-only: no source changes."""
import json, sys, time, urllib.request, urllib.error

OLLAMA = "http://127.0.0.1:11434"

def ollama_chat(model, system, user, temperature=0.2):
    payload = {
        "model": model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user},
        ],
        "stream": False,
        "options": {
            "temperature": temperature,
            "keep_alive": -1,
            "num_ctx": 8192,
            "think": False,
        },
    }
    data = json.dumps(payload).encode()
    req = urllib.request.Request(
        f"{OLLAMA}/api/chat",
        data=data,
        headers={"Content-Type": "application/json"},
    )
    t0 = time.time()
    try:
        with urllib.request.urlopen(req, timeout=300) as resp:
            body = resp.read()
        elapsed_ms = int((time.time() - t0) * 1000)
        obj = json.loads(body)
        msg = obj.get("message", {})
        return {
            "ok": True,
            "content": msg.get("content", ""),
            "elapsed_ms": elapsed_ms,
            "prompt_eval_count": obj.get("prompt_eval_count"),
            "eval_count": obj.get("eval_count"),
            "prompt_eval_ms": obj.get("prompt_eval_ms"),
            "eval_ms": obj.get("eval_ms"),
        }
    except Exception as e:
        elapsed_ms = int((time.time() - t0) * 1000)
        return {
            "ok": False,
            "error": str(e),
            "elapsed_ms": elapsed_ms,
            "content": "",
        }

def translate_region(model, jp, page_ctx, system):
    user = (
        f"[페이지 문맥(앞뒤 영역)]\n{page_ctx}\n\n"
        f"[번역 대상]\n{jp}\n"
    )
    return ollama_chat(model, system, user)

def main():
    model = sys.argv[1]
    infile = sys.argv[2]
    outfile = sys.argv[3]
    system = "일본어 만화 대사를 한국어로 번역하라. 설명 없이 번역문만 출력하라. 한국어 자연스럽게."

    with open(infile, encoding="utf-8") as f:
        data = json.load(f)

    results = {
        "model": model,
        "system": system,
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
            res = translate_region(model, jp, ctx, system)
            entry = {
                "idx": r["idx"],
                "class": r["class"],
                "jp": jp,
                "ko": res.get("content", ""),
                "ok": res.get("ok", False),
                "elapsed_ms": res.get("elapsed_ms", 0),
                "error": res.get("error"),
            }
            page_result["regions"].append(entry)
            results["summary"]["total_regions"] += 1
            if res.get("ok"):
                results["summary"]["ok"] += 1
            else:
                results["summary"]["fail"] += 1
            results["summary"]["total_ms"] += res.get("elapsed_ms", 0)
        results["pages"].append(page_result)

    with open(outfile, "w", encoding="utf-8") as f:
        json.dump(results, f, ensure_ascii=False, indent=2)

    s = results["summary"]
    print(f"Model: {model}")
    print(f"Regions: {s['total_regions']}, OK: {s['ok']}, FAIL: {s['fail']}")
    print(f"Total latency: {s['total_ms']} ms, avg/region: {s['total_ms']/max(1,s['total_regions']):.0f} ms")
    print(f"Output: {outfile}")

if __name__ == "__main__":
    main()
