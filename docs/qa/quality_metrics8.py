#!/usr/bin/env python3
"""Reproducible text-level quality baseline for a translate-jap translation.json."""
import argparse
import json
import random
import re
from collections import Counter
from pathlib import Path

HAN = re.compile(r"[\u3400-\u4dbf\u4e00-\u9fff\uf900-\ufaff]")
KANA = re.compile(r"[\u3041-\u3096\u30a1-\u30fa\u31f0-\u31ff\uff66-\uff9d]")
LATIN = re.compile(r"(?<![A-Za-z])[A-Za-z]{4,}(?![A-Za-z])")
PUNCT = re.compile(r"[・ー]")
NUMBER = re.compile(r"\d+")
KATA = re.compile(r"[\u30a1-\u30faー]{2,}")


def category(region):
    jp = region.get("jp") or ""
    cls = (region.get("class") or "other").lower()
    if cls == "sfx":
        return "SFX"
    if any(c in jp for c in ("作者", "あとがき", "©", "著")):
        return "author"
    if len(jp) <= 8:
        return "short"
    if len(jp) >= 45:
        return "long"
    if re.search(r"[\u4e00-\u9fff\u3040-\u30ff]", jp):
        return "vertical_or_dialogue"
    return "other"


def run(path, sample_size, seed):
    doc = json.loads(path.read_text(encoding="utf-8"))
    entries, page_rows = [], []
    totals = Counter()
    numeric_examples = []
    katakana_frequency = Counter()
    for page in doc.get("pages", []):
        page_no = int(page.get("page_number", page.get("page_idx", 0) + 1))
        pc = Counter()
        for reg in page.get("regions", []):
            jp, ko = reg.get("jp") or "", reg.get("ko") or ""
            counts = {
                "hanja": int(bool(HAN.search(ko))),
                "kana": int(bool(KANA.search(ko))),
                "latin_4plus": len(LATIN.findall(ko)),
                "punct_pollution": int(bool(PUNCT.search(ko))),
                "empty_translation": int(not ko.strip() and bool(jp.strip())),
            }
            jnum, knum = NUMBER.findall(jp), NUMBER.findall(ko)
            counts["number_mismatch"] = int(bool(jnum) and jnum != knum)
            for key, value in counts.items():
                pc[key] += value
                totals[key] += value
            if counts["number_mismatch"]:
                numeric_examples.append({"page": page_no, "idx": reg.get("idx"), "jp_numbers": jnum, "ko_numbers": knum})
            for term in KATA.findall(jp):
                katakana_frequency[term] += 1
            entries.append({"page": page_no, "idx": reg.get("idx"), "class": reg.get("class", "other"),
                            "jp": jp, "ko": ko, "category": category(reg), **counts})
        page_rows.append({"page": page_no, "regions": len(page.get("regions", [])), **dict(pc)})

    # A deterministic, approximately stratified sample; category quotas differ only by rounding.
    buckets = {}
    for row in entries:
        if row["jp"].strip() and row["ko"].strip():
            buckets.setdefault(row["category"], []).append(row)
    rng = random.Random(seed)
    names = sorted(buckets)
    for bucket in buckets.values():
        rng.shuffle(bucket)
    selected = []
    while len(selected) < sample_size and any(buckets.values()):
        for name in names:
            if buckets[name] and len(selected) < sample_size:
                selected.append(buckets[name].pop())
    rng.shuffle(selected)
    glossary = [{"src": term, "frequency": n} for term, n in sorted(katakana_frequency.items(), key=lambda x: (-x[1], x[0])) if n >= 2]
    blind, key = [], []
    for i, r in enumerate(selected, 1):
        swap = bool(rng.getrandbits(1))
        blind.append({"sample_id": f"S{i:02}", "side_a": r["ko"] if swap else r["jp"],
                      "side_b": r["jp"] if swap else r["ko"], "tags": []})
        key.append({"sample_id": f"S{i:02}", "page": r["page"], "idx": r["idx"],
                    "category": r["category"], "translation_side": "A" if swap else "B"})
    return {
        "source": str(path), "pages": len(page_rows), "regions": len(entries), "seed": seed,
        "automatic_totals": dict(totals), "pages_detail": page_rows,
        "number_mismatch_examples": numeric_examples, "glossary_candidates_proxy": glossary,
        "blind_sample": blind, "blind_answer_key": key,
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("translation_json", type=Path)
    ap.add_argument("--sample-size", type=int, default=60)
    ap.add_argument("--seed", type=int, default=20261218)
    ap.add_argument("--output", type=Path)
    args = ap.parse_args()
    result = run(args.translation_json, args.sample_size, args.seed)
    rendered = json.dumps(result, ensure_ascii=False, indent=2) + "\n"
    if args.output:
        args.output.write_text(rendered, encoding="utf-8")
    else:
        print(rendered, end="")


if __name__ == "__main__":
    main()
