#!/usr/bin/env python3
"""scripts/model_gate_report.py 단위 테스트 (TDD: Red 작성 후 구현).

모든 픽스처는 합성 로그/JSON 을 tempfile 에 작성하며, 실제 data/ 디렉터리,
모델 파일, 네트워크에 의존하지 않는다.
"""
import json
import os
import subprocess
import sys
import tempfile
import unittest

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
REPORT = os.path.join(REPO_ROOT, "scripts", "model_gate_report.py")

LOG_OK = "2026-12-18T15:23:15.774162Z  INFO batch finished book_id=abc total=36 done=36 failed=0 cancelled=false\n"
LOG_FAIL = "2026-12-18T15:23:15.774162Z  INFO batch finished book_id=abc total=36 done=29 failed=7 cancelled=false\n"
LOG_CANCELLED = "2026-12-18T15:23:15.774162Z  INFO batch finished book_id=abc total=36 done=36 failed=0 cancelled=true\n"
LOG_ISSUES = (
    "2026-12-18T15:18:07 WARN translation validation failed, retrying attempt=1 "
    "issues=[JapaneseRemains { id: 2, text: \"x\" }, ChineseMix { id: 5, text: \"y\" }]\n"
    "2026-12-18T15:18:17 WARN translation validation failed after retries attempt=3 "
    "issues=[LatinRemains { id: 7, text: \"z\" }, NumberMismatch { id: 9, text: \"w\" }]\n"
)


def _doc(regions_by_page):
    """TranslationDocument 모양의 합성 dict."""
    pages = []
    for pidx, regions in enumerate(regions_by_page):
        pages.append(
            {
                "page_idx": pidx,
                "page_number": pidx + 1,
                "original_file": f"{pidx:03d}.webp",
                "translated_file": f"pages/{pidx + 1:03d}.webp",
                "regions": [
                    {"idx": r.get("idx", i), "class": "speech", "jp": r.get("jp", ""), "ko": r.get("ko", "")}
                    for i, r in enumerate(regions)
                ],
            }
        )
    return {"title": "fixture", "generated_at": 1, "source": None, "pages": pages}


def _region(jp, ko, idx=0):
    return {"jp": jp, "ko": ko, "idx": idx}


class ModelGateReportCLITest(unittest.TestCase):
    """프로세스 수준: 종료 코드와 stdout JSON."""

    def _run(self, log_text, json_obj=None, model=None, json_name="translation.json"):
        d = tempfile.mkdtemp()
        log_path = os.path.join(d, "run.log")
        with open(log_path, "w", encoding="utf-8") as f:
            f.write(log_text)
        json_path = os.path.join(d, json_name)
        if json_obj is not None:
            with open(json_path, "w", encoding="utf-8") as f:
                json.dump(json_obj, f, ensure_ascii=False)
        cmd = [sys.executable, REPORT, log_path, json_path]
        if model is not None:
            cmd += ["--model", model]
        return subprocess.run(cmd, capture_output=True, text=True), d

    def _json(self, proc):
        return json.loads(proc.stdout)

    def test_clean_run_pass(self):
        proc, _ = self._run(LOG_OK, _doc([[_region("안녕하세요", "hello")]] * 36), model="m")
        self.assertEqual(proc.returncode, 0)
        out = self._json(proc)
        self.assertTrue(out["pass"])
        self.assertEqual(out["done"], 36)
        self.assertEqual(out["failed"], 0)
        self.assertEqual(out["untranslated_ratio"], 0.0)
        self.assertEqual(out["model"], "m")

    def test_ansi_colored_log_is_parsed(self):
        esc = "\x1b"
        colored = (
            f"{esc}[2m2026-12-19T04:21:29Z{esc}[0m {esc}[32m INFO{esc}[0m batch finished "
            f"{esc}[3mbook_id{esc}[0m{esc}[2m={esc}[0mabc {esc}[3mtotal{esc}[0m{esc}[2m={esc}[0m36 "
            f"{esc}[3mdone{esc}[0m{esc}[2m={esc}[0m31 {esc}[3mfailed{esc}[0m{esc}[2m={esc}[0m5 "
            f"{esc}[3mcancelled{esc}[0m{esc}[2m={esc}[0mfalse\n"
        )
        proc, _ = self._run(colored, _doc([[_region("안녕하세요", "hello")]] * 36), model="m")
        self.assertEqual(proc.returncode, 1)
        out = self._json(proc)
        self.assertEqual((out["done"], out["failed"]), (31, 5))

    def test_failed_pages_fail(self):
        proc, _ = self._run(LOG_FAIL, _doc([[]] * 36), model="m")
        self.assertEqual(proc.returncode, 1)
        out = self._json(proc)
        self.assertFalse(out["pass"])
        self.assertEqual(out["done"], 29)
        self.assertEqual(out["failed"], 7)

    def test_untranslated_ratio_above_limit_fail(self):
        # 50 개 지역 중 2 개 미번역 -> 0.04 >= 0.02
        regions = [[_region("a", "b")] * 49 + [_region("c", "c")] + [_region("d", "d")]]
        proc, _ = self._run(LOG_OK, _doc(regions * 1), model="m")
        self.assertEqual(proc.returncode, 1)
        self.assertFalse(self._json(proc)["pass"])

    def test_untranslated_ratio_exactly_limit_is_fail(self):
        # 50 개 중 1 개 -> 0.02, 판정은 strictly < 0.02 이므로 불합격
        regions = [[_region("a", "b")] * 49 + [_region("c", "c")]]
        proc, _ = self._run(LOG_OK, _doc(regions), model="m")
        self.assertEqual(proc.returncode, 1)
        self.assertAlmostEqual(self._json(proc)["untranslated_ratio"], 0.02)
        self.assertFalse(self._json(proc)["pass"])

    def test_untranslated_ratio_just_below_limit_pass(self):
        # 51 개 중 1 개 -> 0.0196... < 0.02
        regions = [[_region("a", "b")] * 50 + [_region("c", "c")]]
        proc, _ = self._run(LOG_OK, _doc(regions), model="m")
        self.assertEqual(proc.returncode, 0)
        self.assertTrue(self._json(proc)["pass"])

    def test_ko_equals_jp_is_untranslated(self):
        proc, _ = self._run(
            LOG_OK, _doc([[_region("원문 그대로", "원문 그대로"), _region("번역", "번역됨")]])
        )
        self.assertEqual(proc.returncode, 1)
        self.assertAlmostEqual(self._json(proc)["untranslated_ratio"], 0.5)

    def test_high_kana_ratio_is_untranslated(self):
        # 가나 비율이 높은 번역문(한국어 미번역)은 미번역으로 집계
        proc, _ = self._run(LOG_OK, _doc([[_region("あーいうえお", "あーいうえお")]]))
        self.assertEqual(proc.returncode, 1)
        self.assertEqual(self._json(proc)["untranslated_ratio"], 1.0)

    def test_translated_korean_not_untranslated(self):
        proc, _ = self._run(LOG_OK, _doc([[_region("キャラ", "캐릭터")]]))
        self.assertEqual(proc.returncode, 0)
        self.assertEqual(self._json(proc)["untranslated_ratio"], 0.0)
        self.assertTrue(self._json(proc)["pass"])

    def test_zero_regions_ratio_zero(self):
        proc, _ = self._run(LOG_OK, _doc([[]]), model="m")
        self.assertEqual(proc.returncode, 0)
        self.assertEqual(self._json(proc)["untranslated_ratio"], 0.0)
        self.assertTrue(self._json(proc)["pass"])

    def test_cancelled_still_parsed(self):
        proc, _ = self._run(LOG_CANCELLED, _doc([[]]), model="m")
        self.assertEqual(proc.returncode, 0)

    def test_model_default_unknown(self):
        proc, _ = self._run(LOG_OK, _doc([[]]))
        self.assertEqual(self._json(proc)["model"], "unknown")

    def test_missing_log_exit2(self):
        proc, _ = self._run("", None)
        # _run 으로 파일을 썼으므로, 존재하지 않는 경로로 직접 호출
        cmd = [sys.executable, REPORT, "/nonexistent/run.log", os.path.join(tempfile.mkdtemp(), "x.json")]
        p2 = subprocess.run(cmd, capture_output=True, text=True)
        self.assertEqual(p2.returncode, 2)
        self.assertIn("읽을 수 없습니다", p2.stderr)

    def test_empty_log_exit2(self):
        d = tempfile.mkdtemp()
        lp = os.path.join(d, "run.log")
        with open(lp, "w"):
            pass
        jp = os.path.join(d, "t.json")
        with open(jp, "w") as f:
            json.dump(_doc([[]]), f)
        p = subprocess.run([sys.executable, REPORT, lp, jp], capture_output=True, text=True)
        self.assertEqual(p.returncode, 2)

    def test_empty_translation_json_exit2(self):
        d = tempfile.mkdtemp()
        lp = os.path.join(d, "run.log")
        with open(lp, "w") as f:
            f.write(LOG_OK)
        jp = os.path.join(d, "t.json")
        with open(jp, "w"):
            pass
        p = subprocess.run([sys.executable, REPORT, lp, jp], capture_output=True, text=True)
        self.assertEqual(p.returncode, 2)

    def test_corrupt_json_exit2(self):
        d = tempfile.mkdtemp()
        lp = os.path.join(d, "run.log")
        with open(lp, "w") as f:
            f.write(LOG_OK)
        jp = os.path.join(d, "t.json")
        with open(jp, "w") as f:
            f.write("{not json")
        p = subprocess.run([sys.executable, REPORT, lp, jp], capture_output=True, text=True)
        self.assertEqual(p.returncode, 2)

    def test_missing_batch_finished_exit2(self):
        d = tempfile.mkdtemp()
        lp = os.path.join(d, "run.log")
        with open(lp, "w") as f:
            f.write("2026-12-18 INFO some other line\n")
        jp = os.path.join(d, "t.json")
        with open(jp, "w") as f:
            json.dump(_doc([[]]), f)
        p = subprocess.run([sys.executable, REPORT, lp, jp], capture_output=True, text=True)
        self.assertEqual(p.returncode, 2)

    def test_issue_aggregation_on_stderr(self):
        proc, _ = self._run(LOG_ISSUES + LOG_OK, _doc([[]]), model="m")
        self.assertEqual(proc.returncode, 0)
        err = proc.stderr
        self.assertIn("JapaneseRemains=1", err)
        self.assertIn("ChineseMix=1", err)
        self.assertIn("LatinRemains=1", err)
        self.assertIn("NumberMismatch=1", err)


if __name__ == "__main__":
    unittest.main()
