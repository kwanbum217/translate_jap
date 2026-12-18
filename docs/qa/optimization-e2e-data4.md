# 웨이브 5 후 최종 E2E 원시 데이터 (review4)

Change tier: 탐색. 이 문서는 `docs/reviews/optimization-e2e-review4.md` 의 근거 데이터다. 값은 전부 실행 로그에서 스크립트로 추출했다.

## 1. 경로

| 구분 | 경로 (gitignored) |
|---|---|
| 콜드 실행 로그 | `data/outputs/opt-bench5-20261218-200700/run.log` (`run.clean.log`: ANSI 제거본) |
| 콜드 종료 코드 | `data/outputs/opt-bench5-20261218-200700/exit.txt` (`EXIT=0`) |
| 콜드 출력 | `data/outputs/opt-bench5-20261218-200700/out/` (pages 36, `translated.cbz`, `translation.{json,md,html}`) |
| 웜 실행 로그 | `data/outputs/opt-bench5-20261218-200700/run-warm.log` (`run-warm.clean.log`) |
| 웜 종료 코드 | `data/outputs/opt-bench5-20261218-200700/exit-warm.txt` (`EXIT=2`) |
| 웜 출력 | `data/outputs/opt-bench5-20261218-200700/out-warm/` |
| 진단 실행(pipeline window=1, 웜 데이터) | `data/outputs/opt-bench5-20261218-200700/run-diag-w1.log`, `data/outputs/opt-bench5-20261218-200700/exit-diag-w1.txt` (`EXIT=0`), `data/outputs/opt-bench5-20261218-200700/out-diag-w1/` |
| 공용 데이터 디렉터리 | `data/outputs/opt-bench5-20261218-200700/data/` (콜드 실행으로 생성, 웜·진단 실행이 재사용하며 책 3권이 누적됨) |
| 분석 스크립트 | `/private/tmp/claude-501/s/635153692397/scratchpad/opt5/scripts/analyze.py`, `quality.py` (`python3 -I` 로 실행) |
| 테스트 로그 | `/private/tmp/claude-501/s/635153692397/scratchpad/opt5/workspace-test-nofailfast.log` |
| 릴리스 빌드 로그 | `/private/tmp/claude-501/s/635153692397/scratchpad/opt5/build-release.log` |

시작/종료 시각(KST): 콜드 20:07:48 → 20:11:27, 웜 20:12:09 → 20:13:38, 진단 20:14:44 → 20:17:47.

## 2. 콜드 실행 시간 (`/usr/bin/time -l`)

```
      219.27 real       285.50 user       106.37 sys
          1880375296  maximum resident set size   (1.75 GiB)
          4845212256  peak memory footprint       (4.51 GiB)
```

## 3. 웜 실행 시간 (`/usr/bin/time -l`)

```
       88.94 real        11.70 user         2.03 sys
          1200652288  maximum resident set size   (1.12 GiB)
          1443825464  peak memory footprint       (1.34 GiB)
```

## 4. 진단 실행 (웜 데이터, `TRANSLATE_JAP_PIPELINE_WINDOW=1`) 시간

```
      182.37 real       11.77 user         2.54 sys
```

## 5. 분석 스크립트 출력 — 콜드 (`analyze.py`)

```
== cold: total=36 done=36 failed=0 cancelled=False pages_timed=36
decode_ms      sum=     2801 p50=    83.0 p95=     109 max=     125
detect_ms      sum=    27258 p50=   668.0 p95=    1072 max=    1398
ocr_ms         sum=    28310 p50=   921.0 p95=    1241 max=    2048
translate_ms   sum=   335521 p50=  8812.0 p95=   18196 max=   32274
inpaint_ms     sum=    51325 p50=  1509.5 p95=    2279 max=    2390
typeset_ms     sum=     6587 p50=   163.0 p95=     332 max=     393
total_ms       sum=   401747 p50= 10692.5 p95=   19860 max=   35191
cache_hit_translate: 0 of 36
per-page (idx, total_ms, translate_ms, inpaint_ms, cache_hit):
  p01 total=  1165 translate=     0 inpaint=   15 hit=False
  p02 total=  1072 translate=     0 inpaint=   16 hit=False
  p03 total= 13091 translate= 10943 inpaint= 2364 hit=False
  p04 total=  6483 translate=  4792 inpaint= 1631 hit=False
  p05 total= 13455 translate= 10956 inpaint= 2390 hit=False
  p06 total=  9118 translate=  7128 inpaint= 1710 hit=False
  p07 total= 14911 translate= 12384 inpaint= 2143 hit=False
  p08 total= 10261 translate=  8352 inpaint= 1658 hit=False
  p09 total= 13669 translate= 11169 inpaint= 2159 hit=False
  p10 total=  8103 translate=  6366 inpaint= 1695 hit=False
  p11 total=  8833 translate=  7232 inpaint= 1633 hit=False
  p12 total= 13357 translate= 11099 inpaint= 2279 hit=False
  p13 total=  7681 translate=  6174 inpaint= 1838 hit=False
  p14 total= 15747 translate= 13554 inpaint= 1516 hit=False
  p15 total= 18812 translate= 16849 inpaint= 1463 hit=False
  p16 total= 11847 translate=  9495 inpaint= 1789 hit=False
  p17 total=  9066 translate=  7700 inpaint= 1372 hit=False
  p18 total=  9566 translate=  7459 inpaint= 1599 hit=False
  p19 total= 16962 translate= 14951 inpaint= 1513 hit=False
  p20 total= 19860 translate= 18196 inpaint= 1406 hit=False
  p21 total= 11763 translate= 10314 inpaint= 1397 hit=False
  p22 total=  7171 translate=  5260 inpaint= 1590 hit=False
  p23 total=  8025 translate=  6101 inpaint= 1459 hit=False
  p24 total= 19784 translate= 16720 inpaint= 1478 hit=False
  p25 total= 35191 translate= 32274 inpaint= 1455 hit=False
  p26 total= 25038 translate= 22505 inpaint= 1467 hit=False
  p27 total= 15436 translate= 13487 inpaint= 1351 hit=False
  p28 total= 16902 translate= 14970 inpaint= 1506 hit=False
  p29 total= 12219 translate= 10469 inpaint= 1415 hit=False
  p30 total= 11124 translate=  9272 inpaint= 1554 hit=False
  p31 total=  8345 translate=  7175 inpaint= 1391 hit=False
  p32 total=  2613 translate=  1527 inpaint= 1566 hit=False
  p33 total=  2629 translate=   648 inpaint= 1472 hit=False
  p34 total=   788 translate=     0 inpaint=   13 hit=False
  p35 total=   675 translate=     0 inpaint=   11 hit=False
  p36 total=   985 translate=     0 inpaint=   11 hit=False
validation warn lines: 20 | after retries: 7
InvalidJson: 0 | lama fallback: 0 | cache unusable: 0
```

## 6. 분석 스크립트 출력 — 웜 (window=2, 기본)

```
== warm: total=36 done=35 failed=1 cancelled=False pages_timed=35
decode_ms      sum=     2901 p50=    87.0 p95=     114 max=     123
detect_ms      sum=      714 p50=    17.0 p95=      42 max=      50
ocr_ms         sum=       60 p50=     1.0 p95=       8 max=       9
translate_ms   sum=    62414 p50=     1.0 p95=    7068 max=   14895
inpaint_ms     sum=     1550 p50=    45.0 p95=      65 max=      71
typeset_ms     sum=     4975 p50=   117.0 p95=     231 max=     404
total_ms       sum=    72313 p50=   302.0 p95=    7326 max=   15412
cache_hit_translate: 19 of 35
per-page (idx, total_ms, translate_ms, inpaint_ms, cache_hit):
  p01 total=   305 translate=     0 inpaint=   12 hit=False
  p02 total=   283 translate=     0 inpaint=   12 hit=False
  p03 total=   272 translate=     1 inpaint=   41 hit=True
  p04 total=   240 translate=     1 inpaint=   42 hit=True
  p05 total=   282 translate=     1 inpaint=   45 hit=True
  p06 total=   252 translate=     1 inpaint=   46 hit=True
  p07 total=   262 translate=     0 inpaint=   41 hit=True
  p08 total=   230 translate=     2 inpaint=   43 hit=True
  p09 total=   280 translate=     1 inpaint=   42 hit=True
  p10 total=   242 translate=     0 inpaint=   43 hit=True
  p11 total=   256 translate=     0 inpaint=   45 hit=True
  p12 total=  4538 translate=  4264 inpaint=   45 hit=False
  p13 total=   269 translate=     0 inpaint=   47 hit=True
  p14 total= 15412 translate= 14895 inpaint=   50 hit=False
  p15 total=   371 translate=     1 inpaint=   55 hit=True
  p16 total=  5868 translate=  5602 inpaint=   56 hit=False
  p17 total=   357 translate=     1 inpaint=   71 hit=True
  p18 total=  5936 translate=  5600 inpaint=   53 hit=False
  p19 total=   302 translate=     1 inpaint=   49 hit=True
  p20 total=  4962 translate=  4712 inpaint=   52 hit=False
  p21 total=   319 translate=     4 inpaint=   62 hit=True
  p22 total=  4461 translate=  4208 inpaint=   40 hit=False
  p23 total=   288 translate=     0 inpaint=   43 hit=True
  p25 total=   289 translate=     7 inpaint=   45 hit=True
  p26 total=  9236 translate=  8927 inpaint=   65 hit=False
  p27 total=   646 translate=    14 inpaint=   59 hit=True
  p28 total=  7326 translate=  7068 inpaint=   65 hit=False
  p29 total=   341 translate=     8 inpaint=   62 hit=True
  p30 total=  5873 translate=  5533 inpaint=   59 hit=False
  p31 total=   269 translate=     0 inpaint=   50 hit=True
  p32 total=   750 translate=   581 inpaint=   43 hit=False
  p33 total=  1171 translate=   981 inpaint=   33 hit=False
  p34 total=   150 translate=     0 inpaint=   12 hit=False
  p35 total=   123 translate=     0 inpaint=   11 hit=False
  p36 total=   152 translate=     0 inpaint=   11 hit=False
validation warn lines: 5 | after retries: 2
InvalidJson: 0 | lama fallback: 0 | cache unusable: 0
```

## 7. 분석 스크립트 출력 — 진단 (window=1, 웜 데이터)

```
== diag-window1: total=36 done=36 failed=0 cancelled=False pages_timed=36
decode_ms      sum=     2661 p50=    80.0 p95=     101 max=     109
detect_ms      sum=      616 p50=    17.0 p95=      20 max=      23
ocr_ms         sum=       50 p50=     1.0 p95=       4 max=       6
translate_ms   sum=   166508 p50=  5002.0 p95=    7289 max=   22123
inpaint_ms     sum=     1555 p50=    47.0 p95=      58 max=      68
typeset_ms     sum=     6257 p50=   156.0 p95=     293 max=     614
total_ms       sum=   176504 p50=  5225.5 p95=    7555 max=   22761
cache_hit_translate: 2 of 36
per-page (idx, total_ms, translate_ms, inpaint_ms, cache_hit):
  p01 total=   370 translate=     0 inpaint=   12 hit=False
  p02 total=   125 translate=     0 inpaint=   12 hit=False
  p03 total=   258 translate=     1 inpaint=   53 hit=True
  p04 total=  5064 translate=  4838 inpaint=   40 hit=False
  p05 total=  4650 translate=  4412 inpaint=   54 hit=False
  p06 total=  6962 translate=  6624 inpaint=   43 hit=False
  p07 total= 10335 translate= 10064 inpaint=   49 hit=False
  p08 total=  5387 translate=  5166 inpaint=   42 hit=False
  p09 total=  6125 translate=  5841 inpaint=   53 hit=False
  p10 total=  5421 translate=  5173 inpaint=   44 hit=False
  p11 total=  6659 translate=  6372 inpaint=   54 hit=False
  p12 total=  5529 translate=  5180 inpaint=   50 hit=False
  p13 total=  3057 translate=  2805 inpaint=   58 hit=False
  p14 total=  6368 translate=  6051 inpaint=   56 hit=False
  p15 total=  4945 translate=  4606 inpaint=   58 hit=False
  p16 total=  6496 translate=  5751 inpaint=   55 hit=False
  p17 total=  3430 translate=  3121 inpaint=   47 hit=False
  p18 total=  7354 translate=  7080 inpaint=   48 hit=False
  p19 total=  7555 translate=  7289 inpaint=   48 hit=False
  p20 total=  5059 translate=  4758 inpaint=   47 hit=False
  p21 total=  2652 translate=  2379 inpaint=   53 hit=False
  p22 total=  4558 translate=  4308 inpaint=   47 hit=False
  p23 total=  3915 translate=  3662 inpaint=   43 hit=False
  p24 total=  6724 translate=  6466 inpaint=   42 hit=False
  p25 total= 22761 translate= 22123 inpaint=   42 hit=False
  p26 total=  6993 translate=  6735 inpaint=   49 hit=False
  p27 total=  5837 translate=  5601 inpaint=   68 hit=False
  p28 total=  6457 translate=  6177 inpaint=   45 hit=False
  p29 total=  6218 translate=  5960 inpaint=   53 hit=False
  p30 total=  5699 translate=  5413 inpaint=   51 hit=False
  p31 total=  2261 translate=  2013 inpaint=   46 hit=False
  p32 total=   705 translate=   539 inpaint=   30 hit=False
  p33 total=   196 translate=     0 inpaint=   31 hit=True
  p34 total=   141 translate=     0 inpaint=   11 hit=False
  p35 total=   113 translate=     0 inpaint=   10 hit=False
  p36 total=   125 translate=     0 inpaint=   11 hit=False
validation warn lines: 13 | after retries: 2
InvalidJson: 0 | lama fallback: 0 | cache unusable: 0
```

## 8. 검증 경고·재시도 로그 (\`translation validation failed\`)

콜드 (\`run.clean.log\`), 시각 순. 로그에는 page_idx가 없어 페이지 매핑은 하지 않았다.

```
2026-12-18T11:08:03.890770Z  WARN translation validation failed, retrying attempt=1 issues=[ChineseMix { id: 2, text: "장买东西를 잊을 정도로" }]
2026-12-18T11:08:05.174310Z  WARN translation validation failed, retrying attempt=2 issues=[ChineseMix { id: 2, text: "장买东西를 잊을 정도로" }]
2026-12-18T11:08:05.520040Z  WARN translation validation failed after retries attempt=3 issues=[ChineseMix { id: 2, text: "장买东西를 잊을 정도로" }]
2026-12-18T11:08:14.610204Z  WARN translation validation failed, retrying attempt=1 issues=[JapaneseRemains { id: 3, text: "祭り 같은 거 좋아했지..." }]
2026-12-18T11:08:27.412136Z  WARN translation validation failed, retrying attempt=1 issues=[ChineseMix { id: 4, text: "观望정도는..." }]
2026-12-18T11:08:28.430708Z  WARN translation validation failed, retrying attempt=2 issues=[ChineseMix { id: 4, text: "样子 정도는... 정도면..." }]
2026-12-18T11:08:29.126676Z  WARN translation validation failed after retries attempt=3 issues=[ChineseMix { id: 4, text: "样子 정도는... 정도면..." }]
2026-12-18T11:08:54.109849Z  WARN translation validation failed, retrying attempt=1 issues=[ChineseMix { id: 3, text: "자, 다음这里是...♪" }]
2026-12-18T11:08:55.090097Z  WARN translation validation failed, retrying attempt=2 issues=[ChineseMix { id: 3, text: "자, 다음这里是...♪" }]
2026-12-18T11:08:55.448876Z  WARN translation validation failed after retries attempt=3 issues=[ChineseMix { id: 3, text: "자, 다음这里是...♪" }]
2026-12-18T11:09:10.883878Z  WARN translation validation failed, retrying attempt=1 issues=[JapaneseRemains { id: 0, text: "한산한祭り 속에서......" }, ChineseMix { id: 2, text: "사과 사탕最好~♪" }, JapaneseRemains { id: 9, text: "이렇게
2026-12-18T11:09:13.473216Z  WARN translation validation failed, retrying attempt=2 issues=[JapaneseRemains { id: 9, text: "이렇게 거리에 서서 축제의来往을眺め면서" }, JapaneseRemains { id: 20, text: "チラチラ而いていく..." }, ChineseMix { id: 20,
2026-12-18T11:09:14.898642Z  WARN translation validation failed after retries attempt=3 issues=[JapaneseRemains { id: 9, text: "이렇게 거리에 서서 축제의来往을眺め면서" }]
2026-12-18T11:09:22.815560Z  WARN translation validation failed, retrying attempt=1 issues=[ChineseMix { id: 15, text: "아...내...가...面...에..." }]
2026-12-18T11:09:31.889847Z  WARN translation validation failed, retrying attempt=1 issues=[JapaneseRemains { id: 6, text: "안되는...야... ツぅ...♡" }]
2026-12-18T11:09:46.457144Z  WARN translation validation failed, retrying attempt=1 issues=[JapaneseRemains { id: 3, text: "아무도 불의를 눈치채지 않고 책망하지도 않는구나...♪ 가족 같은 건 잊어버려버려 호미ぃ...♪" }, JapaneseRemains { id: 11, text: "암퇘지가効
2026-12-18T11:09:48.714505Z  WARN translation validation failed, retrying attempt=2 issues=[JapaneseRemains { id: 16, text: "레아...なんて...♡아...♪오오...오♡♡" }]
2026-12-18T11:09:54.874513Z  WARN translation validation failed, retrying attempt=1 issues=[JapaneseRemains { id: 12, text: "아...아아...!...クッ♡가...!...クッ♡♡" }]
2026-12-18T11:09:55.923791Z  WARN translation validation failed, retrying attempt=2 issues=[JapaneseRemains { id: 12, text: "아...아아...!...クッ♡가...!...クッ♡♡" }]
2026-12-18T11:09:56.490767Z  WARN translation validation failed after retries attempt=3 issues=[JapaneseRemains { id: 12, text: "아...아아...!...クッ♡가...!...クッ♡♡" }]
2026-12-18T11:10:15.588951Z  WARN translation validation failed, retrying attempt=1 issues=[ChineseMix { id: 3, text: "相当 조용하네..." }, ChineseMix { id: 5, text: "아......그......那样......?" }, JapaneseRemains { id: 10, text:
2026-12-18T11:10:17.849451Z  WARN translation validation failed, retrying attempt=2 issues=[ChineseMix { id: 3, text: "相当 조용하네..." }, ChineseMix { id: 5, text: "아......그......那样......?" }, JapaneseRemains { id: 10, text:
2026-12-18T11:10:19.995723Z  WARN translation validation failed after retries attempt=3 issues=[ChineseMix { id: 3, text: "相当 조용하네..." }, ChineseMix { id: 5, text: "아......그......的那样......?" }, JapaneseRemains { id: 10, 
2026-12-18T11:10:33.128943Z  WARN translation validation failed, retrying attempt=1 issues=[ChineseMix { id: 7, text: "그...那就是...그거야!" }, JapaneseRemains { id: 13, text: "ヘ...ヘー키 지금... 꽤... 좋은... 느낌으로... 되어버렸어...!♡" }, J
2026-12-18T11:10:35.438910Z  WARN translation validation failed, retrying attempt=2 issues=[ChineseMix { id: 7, text: "그...그거...那就是...야!" }, JapaneseRemains { id: 13, text: "ヘ...ヘー키 지금...꽤...좋은...느낌으로...되어버렸어...!♡" }, Ja
2026-12-18T11:10:37.651261Z  WARN translation validation failed after retries attempt=3 issues=[ChineseMix { id: 7, text: "그...그거...那般...야!" }, JapaneseRemains { id: 13, text: "ヘ...ヘー키 지금...꽤...좋은...느낌으로...되어버렸어...!♡" },
2026-12-18T11:10:58.221136Z  WARN translation validation failed, retrying attempt=1 issues=[JapaneseRemains { id: 6, text: "...어...어......そう...ね......♡" }, ChineseMix { id: 7, text: "그게...最好...네♡" }, JapaneseRemains { id
```

웜 (\`run-warm.clean.log\`):

```
2026-12-18T11:12:23.689711Z  WARN translation validation failed, retrying attempt=1 issues=[JapaneseRemains { id: 0, text: "활기찬祭りの中で......" }, ChineseMix { id: 0, text: "활기찬祭りの中で......" }, ChineseMix { id: 2, text: "사과 사
2026-12-18T11:12:25.950126Z  WARN translation validation failed, retrying attempt=2 issues=[JapaneseRemains { id: 9, text: "이렇게 거리에 서서 축제의来往을眺めとるのも" }, ChineseMix { id: 9, text: "이렇게 거리에 서서 축제의来往을眺めとるのも" }, JapaneseRemai
2026-12-18T11:12:27.322326Z  WARN translation validation failed after retries attempt=3 issues=[JapaneseRemains { id: 9, text: "이렇게 거리에 서서 축제의来往을眺めとる것도" }, JapaneseRemains { id: 20, text: "チラチラ看着いく..." }, ChineseMix { id
2026-12-18T11:13:01.226729Z  WARN translation validation failed, retrying attempt=1 issues=[ChineseMix { id: 3, text: "相当 조용하네..." }, JapaneseRemains { id: 5, text: "아......そ......そう......?" }, JapaneseRemains { id: 10, 
2026-12-18T11:13:04.182415Z  WARN translation validation failed, retrying attempt=2 issues=[ChineseMix { id: 3, text: "相当 조용하네..." }, JapaneseRemains { id: 5, text: "아......そ......そう......?" }, JapaneseRemains { id: 10, 
2026-12-18T11:13:05.983123Z  WARN translation validation failed after retries attempt=3 issues=[ChineseMix { id: 3, text: "相当 조용하네..." }, JapaneseRemains { id: 5, text: "아......そ......そう......?" }, JapaneseRemains { id: 
[page.failed] page 24 FAILED: llm error: translation validation failed after 3 attempt(s)
2026-12-18T11:13:17.839723Z  WARN translation validation failed, retrying attempt=1 issues=[JapaneseRemains { id: 4, text: "매우...元気...で...ッ...的...♡" }, ChineseMix { id: 4, text: "매우...元気...で...ッ...的...♡" }, JapaneseRemai
```

## 9. 번역 품질 텍스트 점검 (\`quality.py\`)

```
[콜드 out/translation.json]
pages: 36 keys: ['page_idx', 'page_number', 'original_file', 'translated_file', 'regions']
total regions: 473
pages with all-empty ko (failed/fallback): []
ko residue (kana/hanja) count: 7
   (6, 8, '올해는 아버지인 키토 씨가 일 때문에 못 데려going给出的情况下... 그래서 이번엔 대신 데려줄 수 있을까')
   (14, 9, '이렇게 거리 위에 서서 축제의人来人往을 바라보는 것도')
   (17, 0, '야・・・똥・・・메・・・')
   (18, 13, '자ー...님... 요...♪ 미안해...♪')
   (19, 11, '암퇘지가效했나♪')
   (22, 6, '...想起来하니까 화가 나네... 지금 뭐 하고 있는 거야...?')
   (30, 7, '키도 집의 아내, 머리 짧아진 애俩의 엄마...!')
--- p1: 0 regions
--- p3: 14 regions
    0 | ...最近... => ...최근...

[웜 out-warm/translation.json]
pages: 36 keys: ['page_idx', 'page_number', 'original_file', 'translated_file', 'regions']
total regions: 473
pages with all-empty ko (failed/fallback): [24]
ko residue (kana/hanja) count: 7
   (6, 8, '올해는 아버지인 키토 씨가 일 때문에 못 데려going给出的情况下... 그래서 이번엔 대신 데려줄 수 있을까')
   (14, 2, '사과 사탕 최고ー♪')
   (17, 0, '야・・・똥・・・메・・・')
   (18, 3, '집人이나 아들이 눈치채는 걱정도 없지...♪ 오♡')
   (19, 11, '암퇘지가效했나♪')
   (22, 6, '...想起来하면 화가 나네... 지금 뭐 하고 있는 거야...?')
   (30, 7, '키도 집의 신부, 머리 짧아진 애俩의 엄마…!')
--- p1: 0 regions
--- p3: 14 regions
    0 | ...最近... => ...최근...

[콜드 p20 · p26 · p33 · p1 · p3 발췌]
--- p1: 0 regions
--- p3: 14 regions
    0 | ...最近... => ...최근...
    1 | ...あれだけフットワークの軽かった母が => ...그만큼 부지런했던 엄마가
    2 | 買い物を忘れるほど => 장보기를 잊을 정도로
    3 | 隣へと入り浸っていることが増え... => 옆집에 자주 들며...
    4 | こう毎日...始終こんなこと続いていると... => 이렇게 매일... 계속 이런 일이 이어지고 있으니...
    5 | ホラ早く・・・ => 자, 빨리...
    6 | ママ♪ => 엄마♪
    7 | 時には夜になってからも => 밤이 되어도
    8 | 子どもらの無遠慮な呼び出しに応じている... => 아이들의 무례한 부름에 응하고 있다...
    9 | ...はじめは別に大して気にもしてなかった僕だけれど... => ...처음엔 그다지 신경 쓰지 않았지만...
    10 | いったい => 도대체
    11 | 母はいつも隣に最近越して来た子どもたちの元へ通い続けている気 => 엄마는 늘 옆집으로 온 아이들에게 계속 달려가는 것 같다...
    12 | 誰の母親なんだかって... => 누구 엄마인지...
    13 |  => 
--- p20: 16 regions
    0 | スケベを人に晒してっ => 색기를 드러내서 exposed 하세요
    1 | 牝豚でなくてなんじゃっ!! => 암퇘지로 전락하라!!
    2 | お♡ => 오♡
    3 | おォっ♡ => 오오♡
    4 | 本性晒して => 본성을 드러내며
    5 | 本気の牝豚になれっ => 진짜 암퇘지가 되어라
    6 |  => 
    7 | 好美ぃ!! => 좋아아!!
    8 | こんだけ感じちょる女がッ => 이만큼 느끼고 있는 여자가
    9 | もっと => 더
    10 | い......あ...ふたお...おっメス......っおお => 으......아...후아...오오......!......오오오......!!
    11 | ママぁっ => 엄마아!
    12 | や...あぁッイ...っクッ♡イクッ♡♡ => 자...아아...!...쿠...!...쿠♡♡
    13 | メスプタママぁっ♪ => 암퇘지 엄마아♪
    14 | んほぉおオォおォおぉおッ!! => 느호오오!......오오오!!
    15 | ......はぉオぉぉッ => ......하오오오!
--- p26: 22 regions
    0 | 2人とも...一緒に...いるわ...ッ♡ => 두 사람도... 함께... 있어...♡
    1 | はっ => 핫
    2 | スゴいって......なぁにがそんなにスゴいのさ...... => 엄지척이라... 뭐가 그렇게 대단한데...
    3 | は♡ => 하♡
    4 | とっても...元気...で...ッスゴい...の...♡ => 정말... 기분이... 좋아서... 대단한... 거...♡
    5 | 2人とも...すごく => 두 사람도... 정말
    6 | け...元気......で...ッ♡ふーん => 기분이... 좋아서...♡ 흐음
    7 | ......ふーん... => ...흐음...
    8 | そりゃ... => 그건...
    9 | は♡ => 하♡
    10 | バカッ => 바보
    11 | はっ => 핫
    12 | ...母さん...もう...っ => ...엄마... 이제...
    13 | ど...どうか......っ => 어... 어때...
    14 | なっちゃいそう・・・っ♡ => 되어 버릴 것 같아...♡
    15 | えッ? => 엣?
    16 | あ......ああ...っ => 아...... 아...
    17 | 仲良さそうでホントによかったですね......っ => 서로 잘 지내는 것 같아서 정말 좋네요...
    18 | それは......別......変な意味じゃなくて... => 그건... 별다른 뜻이 아니라...
    19 | あっ => 앗
--- p33: 1 regions
    0 | 33 => 33
```

## 10. 페이지 목록 — 실패

- 콜드: 실패 0 (\`batch finished ... total=36 done=36 failed=0\`).
- 웜: p24 (idx 23) 실패, \`[page.failed] page 24 FAILED: llm error: translation validation failed after 3 attempt(s)\`. 실패 페이지 출력은 원본 폴백(out-warm/pages 에 존재).
- 진단 (window=1): 실패 0.
