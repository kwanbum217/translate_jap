# Hugging Face / 커뮤니티 일→한 번역 uncensored 후보 조사

- 작성: Reviewer-Research-HF (Orca worker, task_dfc2d83df817 / ctx_a08608165acc)
- 작성 시각: 2026-12-19 14:56 KST (05:56 UTC)
- 등급: **탐색** (조사 리포트만 작성, 소스·테스트 수정 없음)
- 소유 범위: 이 파일(`docs/reviews/uncensored-candidates-hf.md`)만 작성

## 0. 조사 방법과 근거 수준 (먼저 읽을 것)

| 항목 | 상태 |
|---|---|
| `web_search` 도구 | **사용 불가** (OpenRouter 경유 402 Payment Required 응답). |
| Hugging Face 공개 API (`huggingface.co/api/models...`) | 사용 가능(HTTP 200). 모델 존재·태그·파일명·바이트 크기는 **조회한 1차 사실**이다. |
| `ollama.com/<model>/tags` HTML | 사용 가능. **정확한 pull 태그·파일 크기**는 조회한 1차 사실이다. |
| `html.duckduckgo.com` HTML | 부분 사용(1회 성공, 이후 결과 없음). Arca.live 커뮤니티 글은 Cloudflare 챌린지로 본문 미열람. |
| Reddit JSON API | 차단(비-JSON 응답). 레딧 평가 인용 없음. |

따라서 이 리포트에서 **(확인)** 은 2026-12-19 05:56 UTC 시점 HF/Ollama API·모델 카드에서 직접 조회한 사실이고,
**(추정)** 은 공개 벤치마크·일→한 품질 근거를 찾지 못해 모델 계열/파라미터/양자화 특성으로 추론한 항목이다.
가장 중요한 한계: **일본어→한국어 번역 품질을 정량 비교한 공개 리더보드/벤치를 찾지 못했다.** (HF 검색 `japanese korean translation`, `ja-ko`, `ja2ko`, `jp2ko`, `japanese+korean` 등에서 번역 특화 모델은 사실상 `hell0ks/ja-ko-vn-*` 2건뿐 — (확인)). WMT/리더보드 기반 수치는 없으므로, 후보 간 우열은 **실제 `scripts/model_gate.sh` 36페이지 게이트로만 확정**해야 한다.

기준 제약(배경): 로컬 Ollama, ctx 8192, 페이지당 1회, `format`=JSON 스키마, id 집합 정확 일치, Apple Silicon 통합메모리 24~32GB, 모델 파일 ~16GB 이하 선호. `huihui_ai/gemma-4-abliterated:e4b`는 코디네이터가 평가 중이므로 **후보 제외**.

---

## 1. 후보 표 (8개)

| # | 후보와 정확한 pull 이름 | 파라미터/양자화/크기 (확인) | uncensored 방식 (확인) | 일→한 품질 근거 / 상태 | JSON·구조화 출력 호환 (추정) | 위험 |
|---|---|---|---|---|---|---|
| 1 | **`huihui_ai/gemma-4-abliterated:12b-qat`** (또는 `:12b`, 7.6GB)<br>[태그](https://ollama.com/huihui_ai/gemma-4-abliterated/tags) · [HF 카드](https://huggingface.co/huihui-ai/Huihui-gemma-4-12B-it-abliterated) | Gemma-4-12B-it, 4bit QAT/Q4_K, **7.6GB**, ctx 128K | abliteration, **레이어 23-28만** 제거(thinking/non-thinking 둘 다) | 공개 일→한 벤치 없음(추정). 같은 Gemma 계열 `translategemma:4b`가 게이트에서 "번역 가장 자연스러움(33/3, JSON 오류 중심)" · [게이트 배경] | 높음: Gemma-4 계열은 Ollama `format`/도구 지원, HF 카드에 "12B unified" 멀티모달 (확인) | ①일→한 직접 검증 없음 ②HF 논의 "Issue with corrupted outputs (based on early broken version)" — 초기 배포판 손상 이슈, 재-업로드로 해결 주장([[discussions](https://huggingface.co/huihui-ai/Huihui-gemma-4-12B-it-abliterated/discussions)]) → 최신 pull 후 확인 필요 ③"🚩 Report: Illegal or restricted content" 논의(10댓글) = 무검열 동작 정황 |
| 2 | **`huihui_ai/qwen3-abliterated:14b`** (9.0GB)<br>[태그](https://ollama.com/huihui_ai/qwen3-abliterated/tags) | Qwen3-14B, Q4, **9.0GB**, ctx 40K | abliteration(huihui-ai) | 공개 일→한 벤치 없음(추정). 같은 계열 `qwen3-abliterated:8b`(5.0GB)가 게이트 29/36, 실패 대부분 `JapaneseRemains`(가나 잔존) — [HANDOFF §3-1](../orchestration/HANDOFF-2026-12-19.md). 14B로 키우면 동일 실패 모드 완화 기대 | 높음: Qwen3 계열은 JSON 스키마/`format` 호환성 검증됨(8b로 게이트 동작 확인) | ①8b에서 36p 성인 대사 스모크가 일본어 원문 그대로 출력된 사례 있음(HANDOFF §3-1) — 14b에서 재현 시 탈락 ②context 40K로 8192 요구는 충족 |
| 3 | **`huihui_ai/hy-mt1.5-abliterated:7b-q4_K`** (4.6GB)<br>[태그](https://ollama.com/huihui_ai/hy-mt1.5-abliterated/tags) · [HF 카드](https://huggingface.co/tencent/HY-MT1.5-7B-GGUF) | Hunyuan-MT 1.5 7B, Q4_K, **4.6GB** (7b-q8_0 8.0GB) | abliteration(huihui-ai, `tencent/hy-mt15` 원본) | 번역 특화 모델(33개 언어, 언어 목록에 **ja·ko 포함** 확인), WMT25 우승 모델 업그레이드·용어 개입/문맥 번역/형식 번역 지원(제조사 카드). 공개 일→한 점수는 미확인 | 중간: MT 특화 모델이라 JSON 스키마 준수 훈련 없음. 직전 `hunyuan-mt-abliterated`가 게이트 33/3(ChineseMix·MissingId 다수)로 탈락 — v1.5에서 개선 여부 미지 | **중국어 혼입(`ChineseMix`)** 이력(동일 계열 v1에서 실패), `MissingId` 다수 이력. 4.6GB로 게이트 비용이 가장 낮아 검증 가치는 높음 |
| 4 | **`hf.co/hell0ks/ja-ko-vn-12b-v2-gguf:Q4_K_M`** (7.3GB)<br>[HF 카드](https://huggingface.co/hell0ks/ja-ko-vn-12b-v2-gguf) · [원본](https://huggingface.co/hell0ks/ja-ko-vn-12b-v2) | Gemma-3-12B-pt 파인튜닝, Q4_K_M **7.3GB**(Q4_K_M 7,300,777,344B 확인), ctx 4096 테스트, 다국어 파일 5종(Q3/Q4/Q5/Q6/Q8) | 별도 abliteration 아님. **"Safety RL이 되지 않았습니다. 유저가 입력한 대사에 대해 그대로 번역합니다"** (카드 명시) | **일→한 비주얼노벨 번역 전용**(CPT 문학 ja·ko → VN 원문·번역 SFT → 도메인 DPO). 일본어 원문만 입력, 직역 지향, 고유명사 프롬프트 힌트 지원. 공개 벤치 수치 없음. 한국 커뮤니티(arca.live) 게시글 존재는 검색 결과로 확인했으나 **본문 미열람**(추정 근거로만) | **낮음(추정)**: "프롬프트는 日本語 원문만", "Chat 모드 사용 금지, Completion 모드, 싱글 턴" 카드 지침 → system+user JSON 스키마 형식과 상충. 4096 컨텍스트도 8192 요구에 미달 가능 | JSON 스키마/`format` 미준수 시 `MissingId` 전량 실패 위험, `--jinja` 템플릿 필요. 번역 품질 자체는 후보 중 도메인 적합도 최고 |
| 5 | **`hf.co/augustine223/Huihui-Qwen3.8-27B-abliterated-KO-i1-GGUF:IQ3_M`** (12.8GB) 또는 `:IQ4_XS` (15.3GB)<br>[HF 카드](https://huggingface.co/augustine223/Huihui-Qwen3.8-27B-abliterated-KO-i1-GGUF) | Qwen3.8-27B abliterated, **한국어 보정 imatrix** 양자화. IQ3_M 12.8GB / IQ4_XS 15.3GB / Q4_K_M 16.8GB / Q5_K_M 19.5GB | abliteration(`huihui-ai/Huihui-Qwen3.8-27B-abliterated`) + 한국어 imatrix(KL-div -23.7% 주장, 자체 측정) | 일→한 벤치 없음(추정). 모델 카드의 KLD 표는 **한국어 held-out 언어모델 품질**만 측정. 같은 abliterated Qwen3.8-27B의 일→한 검증 없음 | 높음(추정): Qwen3.8 계열 채팅/구조화 출력 지원(카드가 Ollama `hf.co/...` 실행 예시 제공) | 27B를 IQ3_M(12.8GB)로 낮춰 넣을 때의 품질 저하(KLD 0.058 vs IQ4_XS 0.018), 한국어 대화 보정이지 번역 보정 아님, 27B 로딩 시간·메모리(총 24~32GB 가정 시 빠듯) |
| 6 | **`huihui_ai/Qwen3.8-abliterated:27b-q3_K`** (14GB)<br>[태그](https://ollama.com/huihui_ai/Qwen3.8-abliterated/tags) · [HF 카드](https://huggingface.co/huihui-ai/Huihui-Qwen3.8-27B-abliterated) | Qwen3.8-27B, Q3_K **14GB**(27b 기본 18GB, q4_K_L 22GB), ctx 256K | abliteration: **레이어 18-51만** 제거(앞 15레이어 보존 = 원 성능 보존 주장) | 공개 일→한 벤치 없음(추정). Qwen3.8은 "가장 강력한 Qwen 오픈 계열"이라 카드가 주장하나 번역 특화 아님 | 높음(추정): Qwen3.8 계열, 256K ctx로 8192 충족 | Q3_K는 품질 손실 있음(카드에 Q3_K 14GB / Q4_K_L 22GB만 제공), 27B로 게이트 36p 시간 부담, 16GB 선호 상한 근접 |
| 7 | **`translategemma:12b-it-q4_K_M`** (8.1GB) / **`rinex20/translategemma3:12b`** (6.9GB)<br>[라이브러리 태그](https://ollama.com/library/translategemma/tags) · [rinex20](https://ollama.com/rinex20/translategemma3) | TranslateGemma-12B-it (Gemma 3 기반), Q4_K_M **8.1GB**, ctx 128K (4b 3.3GB / 27b 17GB) | **uncensored 아님** (Google 공식 번역 모델, Gemma 안전 정렬 유지) | 번역 특화(55개 언어 ja·ko 포함, google/translategemma 계열). 게이트의 `translategemma:4b`가 33/3·"번역 가장 자연스러움"을 기록했으나 **노골 표현 오역/순화**가 관찰됨(배경 정보). 배경에 따르면 12b는 미검증 | 높음(추정): 채팅 모델, 구조화 출력 가능. 단 4b는 JSON 오류 3건 | **무검열 아님** — 정책 거부/표현 순화 위험. NSFW 대사 보존에는 부적합할 수 있어 "품질 상한 참조용 기준선(baseline)"으로만 나열 |
| 8 | **`hf.co/hell0ks/ja-ko-vn-7b-v1-gguf:Q4_K_M`** (4.6GB)<br>[HF 카드](https://huggingface.co/hell0ks/ja-ko-vn-7b-v1-gguf) | Tri-7B-Base 파인튜닝, Q4_K_M **4.63GB**, ctx 4096 | 별도 abliteration 아님, "Safety RL 없음" 명시. 12b-v2로 대체(new_version 표기) | 일→한 VN 짧은 대사 전용 SFT(이전 세대) | 낮음(12b와 동일 이유) | 12b-v2로 대체됨(개선판 존재). 구버전이라 우선순위 낮음 |

### 표에 넣지 않은 후보 / 제외 사유 (확인 근거)

- `huihui_ai/gemma-4-abliterated:e4b`(9.6GB) — **과제 지시로 제외**(코디네이터 평가 중).
- `huihui_ai/gemma-4-abliterated:26b`(18GB), `llmfan46/gemma-4-26B-A4B-it-ultra-uncensored-heretic-GGUF` — MoE 26B-A4B, 18GB로 16GB 선호 상한 초과. 시간·메모리 여유 있으면 2순위 대안.
- `huihui_ai/qwen3.5-abliterated:9b`(6.6GB) / `:35b`(24GB) — 9b는 기존 게이트에서 탈락(배경), 35b는 24GB로 상한 초과.
- `huihui_ai/qwen3-abliterated:30b`(19GB, MoE A3B) / `:32b`(20GB) — 16GB 초과.
- `huihui_ai/Qwen4-abliterated:35b-a3b-UD-Q2_K_XL`(29GB~) — 상한 초과.
- `SakuraLLM/GalTransl-v4-4B-2601`, `Sakura-GalTransl-14B-v3.8` — **일→중 전용**(중국어 출력) 계열. 한국어 번역 대상 아님([카드](https://huggingface.co/SakuraLLM/GalTransl-v4-4B-2601)).
- `kaelri/qwen3.5-mt:2b`(1.9GB) — abliterated+번역 특화지만 기본 출력 언어가 중국어, 2B 소형([페이지](https://ollama.com/kaelri/qwen3.5-mt)).
- `culturerevolt/gemma-4-12b-heretic-abliterated-GGUF` — HF 논의에 "It's not abliterated", "still refuses", "Q8 model refusing to respond" 다수 → **무검열 보장 불가**([discussions](https://huggingface.co/culturerevolt/gemma-4-12b-heretic-abliterated-GGUF/discussions)).
- `huihui_ai/qwen3.8-uncensored` 계열 9b, `hunyuan-mt-abliterated`(v1) — 이미 배경에서 탈락.
- `mradermacher/qwen3.8-27b-korean-uncensored-merged-GGUF`(Q4_K_M 16.5GB) — 한국어 LoRA 병합판이나 카드가 "모든 입력에 무조건 무거절을 인증한 것은 아님"이라고 명시([카드](https://huggingface.co/koreallmdev/qwen3.8-27b-korean-uncensored-merged)) → uncensored 확실성 낮음.
- `huihui_ai/qwen3-abliterated:16b`(9.8GB) — 태그는 존재하나 계보(Qwen3 계열 16b) 불명확, 14b와 중복이라 2순위 대안.

---

## 2. 우선순위 Top 3와 이유

### 1순위 — `huihui_ai/gemma-4-abliterated:12b-qat` (7.6GB)
- 같은 Gemma 계열 `translategemma:4b`가 게이트에서 **번역 자연스러움 최고**로 판정됐고 실패 원인은 JSON 오류 중심이었다(배경). 12B로 키우면 JSON 준수·일→한 문장 완결성이 개선되리라 기대(추정).
- 무검열(Gemma-4 12B it abliterated, thinking/non-thinking 모두 ablation)이고 크기 7.6GB로 16GB/24GB 메모리 가정에 여유가 크다.
- e4b를 이미 평가 중이므로 같은 계열의 상위 크기로 비교 기준이 이어지고, `12b-qat`(QAT)으로 품질 손실을 최소화한다.
- 위험: 초기 배포판 손상 논의 → 최신 pull로 회귀 확인 필요, 일→한 직접 벤치 없음.

### 2순위 — `huihui_ai/qwen3-abliterated:14b` (9.0GB)
- 동일 계열 8b가 게이트 29/36, 실패 대부분 `JapaneseRemains`였다. "8b의 잔존 가나" 실패 모드는 모델 용량 확대(8B→14B)로 가장 직접적으로 완화된다(추정).
- Qwen3 계열은 JSON 스키마/`format` 동작이 이 프로젝트에서 이미 검증됐고, 9.0GB로 메모리 여유가 있다.
- 위험: 8b에서 성인 대사 스모크가 원문 그대로 출력된 사례가 있어 14b에서도 스모크 비거부/비번역 여부를 게이트에서 반드시 확인.

### 3순위 — `huihui_ai/hy-mt1.5-abliterated:7b-q4_K` (4.6GB)
- 후보 중 유일하게 **번역 특화 + abliterated** 조합이며 공식 카드가 ja·ko를 포함한 33개 언어를 명시한다. 크기 4.6GB로 pull·게이트 비용이 가장 낮아 최우선 검증 실험으로 적합하다.
- 직전 `hunyuan-mt-abliterated`(v1)는 `ChineseMix`·`MissingId`로 탈락했지만 v1.5는 WMT25 우승 계열 업그레이드·형식 번역 지원을 표방 — 개선 여부가 곧 판정 포인트.
- 위험: 중국어 혼입 이력, MT 특화 모델의 JSON 스키마 미준수 가능성.

### 별도 확인 가치(4순위) — `hf.co/hell0ks/ja-ko-vn-12b-v2-gguf:Q4_K_M` (7.3GB)
- **도메인 적합도(일→한 VN·성인 대사, Safety RL 없음)는 후보 중 최고**다. 그러나 카드 지침이 "일본어 원문만 입력, Completion 모드, 싱글 턴"이라 이 프로젝트의 system+user JSON 스키마 호출과 형식이 정면 충돌한다.
- 게이트로 JSON 호환 여부만 빠르게 확인하고, `MissingId` 전량 실패 시 **파이프라인 밖 래퍼(예: 번역만 위임 후 별도 JSON 조립)** 또는 프롬프트 변형 실험 후보로 남긴다.

---

## 3. 코디네이터용 pull 명령 목록

```bash
# Top 3 (게이트 우선 투입)
ollama pull huihui_ai/gemma-4-abliterated:12b-qat
ollama pull huihui_ai/qwen3-abliterated:14b
ollama pull huihui_ai/hy-mt1.5-abliterated:7b-q4_K

# 4순위(도메인 특화, JSON 호환성 확인 목적)
ollama pull hf.co/hell0ks/ja-ko-vn-12b-v2-gguf:Q4_K_M

# 2차 후보(한국어 보정 imatrix · 27B, 메모리 여유 시)
ollama pull hf.co/augustine223/Huihui-Qwen3.8-27B-abliterated-KO-i1-GGUF:IQ3_M
ollama pull huihui_ai/Qwen3.8-abliterated:27b-q3_K

# 참조 기준선(uncensored 아님)
ollama pull translategemma:12b-it-q4_K_M
```

게이트 실행 예(코디네이터가 수행):

```bash
scripts/model_gate.sh huihui_ai/gemma-4-abliterated:12b-qat
scripts/model_gate.sh huihui_ai/qwen3-abliterated:14b
scripts/model_gate.sh huihui_ai/hy-mt1.5-abliterated:7b-q4_K
scripts/model_gate.sh hf.co/hell0ks/ja-ko-vn-12b-v2-gguf:Q4_K_M
```

주의:
- `hf.co/...` 태그는 Ollama가 HF GGUF 양자화 이름으로 자동 매핑한다. `hell0ks`는 카드가 **`--jinja`/Completion 모드를 권장**하므로 기본 Ollama 채팅 템플릿에서 출력이 불안정할 수 있다.
- 게이트는 `OLLAMA_MODEL`/파이프라인 단일 호출·`format` JSON 스키마 조건이므로, MT 특화 모델(hy-mt1.5, ja-ko-vn)은 구조화 출력에서 먼저 걸러질 가능성이 높다.
- 모델 파일 크기 합계가 커지므로(7.6+9.0+4.6+7.3GB) 동시 다운로드 후 사용하지 않는 것은 정리한다.

---

## 4. 한계와 근거 없는 항목

1. **일→한 품질의 정량 벤치 없음**: 공개 리더보드/WMT/MTP 점수로 일→한 번역 품질을 비교한 자료를 찾지 못했다. 품질 관련 서술은 모두 **추정**이며 실제 확정은 게이트로만 가능하다.
2. **커뮤니티 평가 열람 실패**: Reddit API 차단, arca.live 본문 Cloudflare 차단(검색 결과 제목만 확인: "처음으로 파인튜닝 해봤습니다 - 12B 번역 모델"). hell0ks 모델의 커뮤니티 호평 여부는 미확인.
3. **`huihui_ai/gemma-4-abliterated:12b`의 `12b` vs `12b-qat` 차이**: 두 태그 모두 7.6GB(확인). `12b-qat`은 Google QAT 가중치 abliteration 계보로 보이나 카드 원문으로 1:1 확인하지 않았다(추정).
4. **`hy-mt1.5-abliterated`의 한국어 출력 품질**: 언어 목록 포함만 확인. v1의 `ChineseMix` 실패가 v1.5에서 해소됐는지 미확인.
5. **모델별 게이트 이력**: 표의 품질 추정은 이 저장소의 게이트 이력(`qwen3-abliterated:8b` 29/36, `translategemma:4b` 33/3 등 배경 정보)에 의존한다. 새 후보의 실제 통과 수는 아직 없다.
6. **웹 검색 도구 상태**: `web_search`는 402로 실패했고, `curl`+HF/Ollama API로 근거 URL을 확보했다. 검색 엔진 스니펫 기반 커뮤니티 인용은 위 2항 외에는 없다.

---

## 5. TDD 준수 검증 (docs/guides/TDD.md 6장 체크리스트)

이 작업은 **조사·문서 전용(탐색 등급)** 이며 소스 코드·테스트를 수정하지 않았다. 각 항목 판정과 근거:

- [ ] CONTRACT 공개 API/에러 경로 대응 테스트 — **해당 없음**. 코드 변경 0, 수정 파일은 `docs/reviews/uncensored-candidates-hf.md` 1개뿐.
- [ ] 경계/실패/취소 경로 테스트 — **해당 없음**. 동일 사유(구현 변경 없음).
- [ ] 구현을 베낀 무의미한 테스트 — **해당 없음**. 추가·수정 테스트 없음.
- [ ] 단위/통합 테스트의 외부 상태 비의존 — **해당 없음**. 테스트 실행 없음. 조사 과정에서 모델 pull·Ollama 호출·서버 기동을 하지 않았고(제약 준수), 외부 조회는 읽기 전용 HF/Ollama 공개 API뿐이다.
- [ ] `cargo test --workspace`·`trunk build --release` 통과 — **해당 없음**. 코드 변경이 없어 빌드/테스트를 실행하지 않았다(명령 미실행을 명시).
- [ ] 실제 모델 E2E 증거 — **해당 없음**. 모델 실행은 코디네이터가 `scripts/model_gate.sh`로 수행한다.

TDD Red→Green 증거: 소스·테스트 변경이 없으므로 없음(해당 없음). 이 리포트는 문서 1건 작성이며, `cargo test`류 실행 결과를 주장하지 않는다.
