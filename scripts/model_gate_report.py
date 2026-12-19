#!/usr/bin/env python3
"""번역 모델 후보 게이트 판독기.

사용:
    python3 scripts/model_gate_report.py <run.log> <translation.json> [--model MODEL]

<run.log> 은 translate-jap translate 실행 시 남긴 로그(표준 에러/출력 통합)로,
``batch finished book_id=... total=N done=M failed=K cancelled=...`` 행을 포함해야 한다.
<translation.json> 는 서버가 기록하는 TranslationDocument(
pages[].regions[].jp / ko ) JSON 파일이다.

판정:
    pass = (failed == 0) AND (미번역 비율 < 0.02)
미번역 지역: ko 가 원문 jp 와 동일하거나, ko 에서 가나(히라가나/카타카나) 비율이
KANA_UNTRANSLATED_RATIO(기본 0.5) 이상인 지역.

표준 출력: {"model","done","failed","untranslated_ratio","pass"} 한 줄 JSON
표준 에러: 이슈 유형 집계(JapaneseRemains/ChineseMix/LatinRemains/NumberMismatch 등)

종료 코드:
    0 통과, 1 판정 불합격, 2 입력 오류(파일 없음/비어 있음/손상, batch finished 행 없음)
"""
import argparse
import json
import re
import sys

KANA_UNTRANSLATED_RATIO = 0.5
UNTRANSLATED_RATIO_LIMIT = 0.02

_BATCH_FINISHED = re.compile(
    r"batch finished\b.*?total=(?P<total>\d+)\s+done=(?P<done>\d+)"
    r"\s+failed=(?P<failed>\d+)\s+cancelled=(?P<cancelled>true|false)"
)
_ISSUE_TOKEN = re.compile(r"([A-Za-z_][A-Za-z0-9_]*)\s*[\(\{]")
_ANSI = re.compile(r"\x1b\[[0-9;]*m")
_KANA = re.compile(r"[\u3040-\u309f\u30a0-\u30ff]")


def parse_batch_finished(text):
    """run.log 에서 batch finished 요약을 파싱해 dict 반환. 없으면 None."""
    m = _BATCH_FINISHED.search(text)
    if not m:
        return None
    data = m.groupdict()
    return {
        "total": int(data["total"]),
        "done": int(data["done"]),
        "failed": int(data["failed"]),
        "cancelled": data["cancelled"] == "true",
    }


def aggregate_issues(text):
    """로그의 issues=[...] 에서 이슈 유형별 occurrence 수를 집계."""
    counts = {}
    for line in text.splitlines():
        idx = line.find("issues=[")
        if idx < 0:
            continue
        for token in _ISSUE_TOKEN.findall(line[idx:]):
            counts[token] = counts.get(token, 0) + 1
    return counts


def kana_ratio(text):
    """문자열 중 가나 문자의 비율(0.0~1.0). 빈 문자열은 0.0."""
    text = text or ""
    if not text:
        return 0.0
    return len(_KANA.findall(text)) / len(text)


def is_untranslated(jp, ko):
    """번역이 누락된 지역인지 판정.

    - ko 가 jp 와 같으면(원문 반환) 미번역
    - ko 의 가나 비율이 임계 이상이면(일본어 잔류) 미번역
    """
    jp = (jp or "").strip()
    ko = (ko or "").strip()
    if jp and ko == jp:
        return True
    if ko and kana_ratio(ko) >= KANA_UNTRANSLATED_RATIO:
        return True
    return False


def compute_untranslated_ratio(doc):
    """TranslationDocument dict 에서 미번역 지역 비율(0.0~1.0)."""
    total = 0
    untranslated = 0
    for page in doc.get("pages", []):
        for region in page.get("regions", []):
            total += 1
            if is_untranslated(region.get("jp"), region.get("ko")):
                untranslated += 1
    return (untranslated / total) if total else 0.0


def judge(failed, untranslated_ratio):
    return failed == 0 and untranslated_ratio < UNTRANSLATED_RATIO_LIMIT


def _fail(message):
    print(f"model_gate_report: {message}", file=sys.stderr)
    return 2


def main(argv=None):
    parser = argparse.ArgumentParser(description="번역 모델 후보 게이트 판독기")
    parser.add_argument("run_log", help="translate-jap 실행 로그 파일")
    parser.add_argument("translation_json", help="translation.json 문서 파일")
    parser.add_argument("--model", default="unknown", help="판정 대상 모델명")
    args = parser.parse_args(argv)

    for path in (args.run_log, args.translation_json):
        try:
            with open(path, "r", encoding="utf-8") as f:
                content = f.read()
        except OSError:
            return _fail(f"입력 파일을 읽을 수 없습니다: {path}")
        if not content.strip():
            return _fail(f"입력 파일이 비어 있습니다: {path}")

    with open(args.run_log, "r", encoding="utf-8") as f:
        log_text = _ANSI.sub("", f.read())

    batch = parse_batch_finished(log_text)
    if batch is None:
        return _fail(
            "run.log 에 'batch finished ... done=... failed=... cancelled=...' 행이 없습니다"
        )

    try:
        with open(args.translation_json, "r", encoding="utf-8") as f:
            doc = json.load(f)
    except (ValueError, json.JSONDecodeError) as exc:
        return _fail(f"translation.json 파싱 실패: {exc}")
    if not isinstance(doc, dict) or not isinstance(doc.get("pages"), list):
        return _fail("translation.json 가 TranslationDocument 형태가 아닙니다(pages 필요)")

    issues = aggregate_issues(log_text)
    if issues:
        summary = " ".join(f"{k}={v}" for k, v in sorted(issues.items()))
        print(f"issues: {summary}", file=sys.stderr)

    ratio = compute_untranslated_ratio(doc)
    result = {
        "model": args.model,
        "done": batch["done"],
        "failed": batch["failed"],
        "untranslated_ratio": round(ratio, 4),
        "pass": judge(batch["failed"], ratio),
    }
    print(json.dumps(result, ensure_ascii=False))
    return 0 if result["pass"] else 1


if __name__ == "__main__":
    sys.exit(main())
