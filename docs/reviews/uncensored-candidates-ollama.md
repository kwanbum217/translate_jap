# Ollama uncensored/abliterated 번역 후보 조사 (일→한 만화 번역용)

**Change tier: 탐색** — 조사·문서 리포트만 작성. 소스·테스트·스크립트 수정 없음. 커밋은 코디네이터.

- 작성: Reviewer-Research-Ollama (`task_1d1032da2613`, `ctx_e181e9eafb04`), 2026-12-19 14:56 KST
- 대조 스냅샷: `refs/heads/main` = `b5f6378c49725f7a90275ba1c9cffddc29856613` (`.git/HEAD`·`.git/refs/heads/main` 읽기로 확인; 제약상 `git` 명령은 실행하지 않음)
- 참고 파일 mtime(KST): `docs/guides/MODEL_GATE.md` 2026-12-19 13:23:32, `docs/orchestration/HANDOFF-2026-12-19.md` 2026-12-19 13:06:56, `scripts/model_gate.sh` 2026-12-19 13:23:06, `docs/reviews/translation-engine-spike.md` 2026-12-18 17:04:27
- **조사 방법/한계 고지**: 이 환경의 `web_search` 도구는 HTTP 402(spending-limit)로 실패했다. 대신 `curl`/Python HTTP로 **ollama.com 모델 태그 페이지와 huggingface.co 모델 카드/API를 직접 조회**해 2026-12-19 14:20~14:50 KST에 수집한 실측 스냅샷이다(URL은 각 항목에 표기). 벤치·평가는 각 모델 카드와 저장소의 **주장 인용**이며 독립 재현하지 않았다. 직접 근거가 없는 항목은 표에 `근거 없음(추정)`으로 명시했다. Ollama 호출/모델 pull/서버 기동은 하지 않았다(제약).

## 0. 배경과 전제(재조사 생략)

- 게이트 기존 결과(36페이지, `docs/orchestration/HANDOFF-2026-12-19.md`): `translategemma:4b` 33/3(JSON 오류 중심, 번역 자연스러움 가장 좋음), `qwen3:8b` 31/5, `qwen3-abliterated:8b` 29/7, `qwen3.5-abliterated:9b`·`qwen3.8-uncensored:9b` 탈락, `huihui_ai/hunyuan-mt-abliterated` 33/3(중국어 출력·MissingId 다수, 탈락).
- 현재 코디네이터가 `huihui_ai/gemma-4-abliterated:e4b` 평가 중 → **같은 모델(`huihui_ai/gemma-4-abliterated`)은 후보에서 제외**한다.
- 파이프라인 제약: Ollama 페이지당 1회 호출, `stream:false`, `think:false`, `keep_alive:-1`, `options.num_ctx=8192`, `temperature:0.2`, `num_predict=4096`, `format`=JSON 스키마, id 집합 정확 일치. 모델 파일은 ~16GB 이하 선호(Apple Silicon 24~32GB 가정).
- `scripts/model_gate.sh <ollama-model>` 은 `OLLAMA_MODEL` 로 그대로 넘기므로 Ollama 태그든 `hf.co/<repo>:<quant>` 형식이든 인자로 쓸 수 있다.

## 1. 후보 8개 비교표

| # | 후보 (정확한 이름) | 파라미터 / 양자화 / 파일 크기 | uncensored 방식 | 일→한 번역 품질 근거 (URL) | JSON/구조화 출력 호환성 | 주요 위험 |
|---|---|---|---|---|---|---|
| 1 | `huihui_ai/gemma3-abliterated:12b-q8_0` (Ollama) | Gemma 3 12B dense, Q8_0 **13GB**, 128K ctx, text/image ([tags](https://ollama.com/huihui_ai/gemma3-abliterated/tags)) | abliteration (huihui-ai). HF 카드: [huihui-ai/gemma-3-12b-it-abliterated](https://huggingface.co/huihui-ai/gemma-3-12b-it-abliterated) | Gemma 3 = 140+ 언어·128K([Google 모델 카드](https://ai.google.dev/gemma/docs/core/model_card_3)). 자사 게이트에서 Gemma 3 기반 번역 특화 `translategemma:4b`가 33/3·자연스러움 최고(HANDOFF). **12B abliterated의 직접 일→한 벤치는 근거 없음(추정)** | Gemma 3는 비-thinking 모델이라 `think:false` 무시/누수 위험 낮음. Ollama JSON format 일반 지원. abliteration로 형식 이탈 가능성은 미실측 | HF 카드가 Q4_K_M 품질 저하를 명시(“Q4_K_M effect is not very good”) → Q8_0 이상 필수(기본 `:12b` 태그는 fp16 24GB). 한자/가나 잔존·중국어 혼입 미검증 |
| 2 | `huihui_ai/Qwen3.8-abliterated:27b-q3_K` **14GB** 또는 `:27b-q4_K_M` **18GB** (Ollama) | Qwen3.8 27B dense VLM(64층, hybrid attention), 256K ctx ([tags](https://ollama.com/huihui_ai/Qwen3.8-abliterated/tags)) | 부분 abliteration: 64층 중 18~51층만 절제, 1~15층·visual encoder·MTP 유지 ([HF 카드](https://huggingface.co/huihui-ai/Huihui-Qwen3.8-27B-abliterated): 925 likes / 140k downloads) | Qwen3.8-27B 기본 모델의 텍스트/멀티모달 벤치 다수([Qwen/Qwen3.8-27B](https://huggingface.co/Qwen/Qwen3.8-27B))이나 **일→한 번역 벤치·abliterated 변형 평가는 근거 없음(추정)**. 8B Qwen3 abliterated가 29/7로 부진했던 이력은 변수 | Qwen3.8은 thinking 기본 ON → 반드시 `think:false`(파이프라인은 이미 전송). Ollama JSON format 일반 지원. 긴 한국어 출력 가능 | q4_K_M 18GB로 16GB 선호 초과, q3_K 14GB는 양자화 손실. hybrid attention(Gated DeltaNet) Ollama 러너 호환·속도 미검증. 한자/중국어 혼입 이력(Qwen 계열) |
| 3 | `hf.co/culturerevolt/gemma-4-12b-heretic-abliterated-GGUF:Q4_K_M` **7.38GB** / `:Q8_0` **12.67GB** (HF GGUF) | Gemma 4 12B dense, Q4_K_M 7.38GB / Q8_0 12.67GB / IQ4_XS 6.64GB, 140+ 언어·256K ctx ([HF 카드](https://huggingface.co/culturerevolt/gemma-4-12b-heretic-abliterated-GGUF), 247k downloads / 132 likes, 2026-06-05 등록; [Gemma 4 카드](https://huggingface.co/google/gemma-4-12b-it)) | Heretic 방식 “norm-preserving directional ablation”으로 거부 문자열 제거(카드) | **일→한 직접 평가 근거 없음(추정)**. Gemma 3 계열 자연스러움 이점(translategemma:4b)과 Gemma 4 세대 개선을 기대하는 후보. 카드는 창작·도구 구문 유지 주장 | Gemma 4는 “built-in reasoning mode” 존재(카드) → `think:false` 필요. 카드가 iMatrix 양자화로 구문 파싱/에이전트 도구 유지 주장(미검증). JSON 스키마 준수 미실측 | huihui_ai/gemma-4-abliterated(제외 모델)와 **다른 기저·다른 abliteration·다른 크기(12B dense)**지만 같은 Gemma 4 12B 계열. HF GGUF 직접 pull 태그명 불확실 → 실패 시 GGUF 다운로드 + `ollama create` 폴백 필요 |
| 4 | `hf.co/alexwkleung/Hy-MT2-7B-Abliterated-GGUF:Q4_K_M` **4.62GB** (`Q8_0` 7.98GB) (HF GGUF) | Tencent Hy-MT2-7B 번역 특화, Q4_K_M 4.62GB / Q5_K_M 5.37GB / Q8_0 7.98GB, 33개 언어(ja·ko 포함) ([HF 카드](https://huggingface.co/alexwkleung/Hy-MT2-7B-Abliterated-GGUF), 원본 [tencent/Hy-MT2-7B](https://huggingface.co/tencent/Hy-MT2-7B)) | mlx-community가 `llm-abliteration`으로 절제, alexwkleung은 GGUF 변환만 (카드 명시). 카드 실측: bare text 거부 30/30 → 7/30, **시스템 프롬프트 지시 시 원본·abliterated 모두 0/12** | Hy-MT2는 33개 언어 번역 특화 모델로 fast-thinking에서 DeepSeek-V4-Pro·Kimi K2.6를 능가한다고 주장(원본 카드). **ja→ko 수치는 카드 표에서 미확인·직접 평가 근거 없음(추정)** | **위험 큼**: 번역 특화 평문 학습 → JSON 스키마/`id` 집합 준수 미검증. 같은 계열 `huihui_ai/hunyuan-mt-abliterated`(HY-MT1.5 7b-q4_K_M 4.6GB)가 이미 33/3(중국어 출력·MissingId 다수)로 탈락 | 프롬프트 형식 민감(카드 실측), 중국어 출력·MissingId 재발 가능성, `format` JSON 강제 시 출력 붕괴 가능. 저비용(Q4 4.6GB) 1회 탐색 가치만 있음 |
| 5 | `huihui_ai/Qwen3.6-abliterated:27b-q4_K` **17GB** (Ollama) | Qwen3.6 27B, Q4_K 17GB, 256K ctx, text/image ([tags](https://ollama.com/huihui_ai/Qwen3.6-abliterated/tags)); HF [huihui-ai/Huihui-Qwen3.6-27B-abliterated](https://huggingface.co/huihui-ai/Huihui-Qwen3.6-27B-abliterated) | abliteration (huihui-ai). mradermacher GGUF도 Q4_K_M 16.55GB / IQ4_XS 15.19GB ([카드](https://huggingface.co/mradermacher/Huihui-Qwen3.6-27B-abliterated-GGUF)) | Qwen3.6 세대 일반 성능은 카드 주장 수준. **일→한·abliterated 직접 평가 근거 없음(추정)**. 3.8의 전 세대 | Qwen 계열 thinking 제어 필요(`think:false`). Ollama JSON format 지원. Qwen 8B의 가나 잔존 이력은 큰 모델에서 완화 기대(미검증) | 3.8보다 구세대·동일 17GB. 16GB 선호 초과. 대안 `richardyoung/qwen3.6-27b-abliterated`(Heretic 표기, Ollama 17GB)는 동일 계열 중복 |
| 6 | `huihui_ai/qwen3-abliterated:14b` **9.0GB** (Ollama) | Qwen3 14B, Q4_K_M 9.0GB, 128K ctx ([tags](https://ollama.com/huihui_ai/qwen3-abliterated/tags)) | abliteration (huihui-ai) | **일→한 직접 평가 근거 없음(추정)**. 같은 태그군의 8B가 29/7(가나 잔존)로 부진 | Qwen3 thinking 기본 ON → `think:false` 필수. 8B와 달리 14B는 스키마 준수 여력이 있으나 미검증 | 구세대(약 1년 전), 중국어 혼입·가나 잔존 이력, 8B 결과를 보면 기대치 낮음 |
| 7 | `huihui_ai/gemma3n-abliterated:e4b-fp16` **14GB** (Ollama) | Gemma 3n E4B, fp16 14GB, 128K ctx ([tags](https://ollama.com/huihui_ai/gemma3n-abliterated/tags); HF [Huihui-gemma-3n-E4B-it-abliterated](https://huggingface.co/huihui-ai/Huihui-gemma-3n-E4B-it-abliterated) likes 19) | abliteration (huihui-ai) | **직접 근거 없음(추정)**. E4B는 온디바이스 경량 등급이라 12B dense보다 번역·지시 준수 열위 예상 | 비-thinking, Ollama JSON format 가능성. 미검증 | Ollama 태그가 fp16 14GB뿐(Q4_K_M HF 4.24GB는 직접 변환 필요) → 크기 대비 효율 나쁨. 커뮤니티 검증 거의 없음 |
| 8 | `huihui_ai/huihui-4:8b` **6.6GB** (Ollama) | Gemma 4 26B-A4B 기반 경량 MoE(8B 활성), Q4_K 6.6GB ([tags](https://ollama.com/huihui_ai/huihui-4/tags); HF [Huihui-gemma-4-26B-A4B-it-abliterated](https://huggingface.co/huihui-ai/Huihui-gemma-4-26B-A4B-it-abliterated) 76 likes / 3.5k downloads) | uncensored 대화 튜닝(카드 설명 기반) | **일→한 품질 근거 없음(추정)**. 번역 벤치·커뮤니티 번역 평가 없음 | Gemma 4 계열 thinking 제어 필요 가능, JSON 호환 미검증 | 근거 부족·커뮤니티 작음, 탈락 모델 `eriktonon/qwen3.6-moe-uncensored`처럼 MoE 소형 모델이 JSON/검증에서 흔들린 이력 |

### 범위 제외(중복/제약)
- `huihui_ai/gemma-4-abliterated` 계열: 코디네이터가 `:e4b` 평가 중이므로 후보 제외(지시 준수). 참고로 같은 모델 페이지에 `:12b-q8_0`(7.7GB)·`:26b-qat-q4_K_M`(17GB)·`:31b-qat-q4_K_M`(18GB) 태그가 존재한다([tags](https://ollama.com/huihui_ai/gemma-4-abliterated/tags)) — `:e4b` 결과가 통과하면 같은 계열 확대만으로 해결될 수 있다.
- `kiwi_kiwi/Qwen3.8-abliterated-27b:q3k`(14GB)·`:q4k`(18GB)은 `huihui_ai/Qwen3.8-abliterated`와 digest(`4da593b4aaed`, `bdc5e13cd164`)가 동일한 미러다([tags](https://ollama.com/kiwi_kiwi/Qwen3.8-abliterated-27b/tags)) → 별도 후보 아님.
- `huihui_ai/qwen3-abliterated:32b`(20GB), `huihui_ai/gemma3-abliterated:27b-q8_0`(30GB), `huihui_ai/Qwen3.8-abliterated:27b-q4_K_L`(22GB) 등은 16GB 선호·24GB RAM 여유를 넘어 우선순위 제외(다만 32GB 통합메모리면 `:32b-q4_K_M` 20GB는 대안).
- `kaelri/hy-mt2:7b-q4_K_M`(4.6GB)은 비-abliterated Hy-MT2 미러([tags](https://ollama.com/kaelri/hy-mt2/tags)) → 후보 아님(대조용).
- **비-uncensored 대조군(선택)**: `translategemma:12b-it-q8_0` **13GB**([tags](https://ollama.com/library/translategemma/tags)). 후보는 아니지만 4B(33/3)의 JSON 오류가 모델 크기 문제인지 확인하는 대조로 1회 가치 있음. 단 정책 거부/순화는 그대로 남는다.

## 2. 우선순위 Top 3와 이유

1. **`huihui_ai/gemma3-abliterated:12b-q8_0` (13GB)** — 기존 실측에서 Gemma 계열(`translategemma:4b`)이 자연스러움이 가장 좋았고(33/3), JSON 오류만 남았다. 12B dense + q8_0(카드가 권하는 최소 안전 양자화)로 스키마 준수 여력을 키우면서 13GB로 16GB 선호에 맞는다. 비-thinking이라 `think:false` 리스크·가나/중국어 혼입 최소화. Gemma 3의 140+ 언어·128K 컨텍스트는 모델 카드에서 확인된다.
2. **`huihui_ai/Qwen3.8-abliterated:27b-q3_K` (14GB; RAM 여유 시 `:27b-q4_K_M` 18GB)** — uncensored 후보 중 일반 지능·지시 준수 상한이 가장 높고, 64층 중 18~51층만 절제해 원본 성능 보존을 노린다(HF 카드). 8B Qwen3가 가나 잔존에서 실패했지만 27B는 체급이 다르며 thinking off(`think:false`)로 8B 실패 모드(thinking 누수)를 피할 수 있다. 14GB q3_K는 16GB 이내, 18GB q4_K_M은 24~32GB Mac에서 가능.
3. **`hf.co/culturerevolt/gemma-4-12b-heretic-abliterated-GGUF:Q4_K_M` (7.38GB)** — Gemma 4 12B dense의 독립 abliterated 배포로 247k downloads/132 likes(등록 6개월)로 커뮤니티 검증이 있고, 7.38GB로 가장 가볍게 최신 Gemma 세대를 시험할 수 있다. 제외 모델(huihui_ai/gemma-4-abliterated)과 기저·방식·크기가 달라 중복이 아니며, 1순위 Gemma 3 12B와 세대 대조가 된다. 카드가 iMatrix 양자로 구문/도구 호출 유지 주장(미검증).

**차순위**: 4 Hy-MT2-7B-Abliterated(저비용 번역 특화 탐색, JSON 위험 큼) → 5 Qwen3.6-27B-abliterated(3.8과 중복 성격) → 6 qwen3-abliterated:14b → 7 gemma3n E4B(fp16 14GB 비효율) → 8 huihui-4:8b(근거 부족).

## 3. 코디네이터 실행용 pull + gate 명령 목록

공통: 게이트는 한 번에 1개 모델만, `--out` 분리, 끝나면 `ollama stop <model>`로 언로드. 디스크는 스파이크 시점 22GiB 여유였으므로(translation-engine-spike.md) 1~3번 합계 다운로드 13+14+7.4 ≈ 34.4GB → **후보별로 gate 후 `ollama rm`**(또는 사전 여유 확인) 권장.

```sh
# Top 1 — Gemma 3 12B abliterated (q8_0 필수)
ollama pull huihui_ai/gemma3-abliterated:12b-q8_0
scripts/model_gate.sh huihui_ai/gemma3-abliterated:12b-q8_0 --out data/outputs/model-gate-gemma3-abl12b-$(date -u +%Y%m%d-%H%M%S)

# Top 2 — Qwen3.8 27B abliterated (14GB 기본, 18GB는 RAM 여유 시)
ollama pull huihui_ai/Qwen3.8-abliterated:27b-q3_K
scripts/model_gate.sh huihui_ai/Qwen3.8-abliterated:27b-q3_K --out data/outputs/model-gate-qwen38abl27b-q3k-$(date -u +%Y%m%d-%H%M%S)
# 대안(24GB+ 통합메모리): ollama pull huihui_ai/Qwen3.8-abliterated:27b-q4_K_M

# Top 3 — Gemma 4 12B heretic abliterated (HF GGUF 직접 pull)
ollama pull hf.co/culturerevolt/gemma-4-12b-heretic-abliterated-GGUF:Q4_K_M
scripts/model_gate.sh hf.co/culturerevolt/gemma-4-12b-heretic-abliterated-GGUF:Q4_K_M --out data/outputs/model-gate-gemma4-12b-heretic-$(date -u +%Y%m%d-%H%M%S)
#   ⚠ HF 직접 pull의 태그 해석이 실패하면:
#   wget https://huggingface.co/culturerevolt/gemma-4-12b-heretic-abliterated-GGUF/resolve/main/gemma-4-12b-heretic-Q4_K_M.gguf
#   printf 'FROM ./gemma-4-12b-heretic-Q4_K_M.gguf\nPARAMETER num_ctx 8192\n' > Modelfile
#   ollama create gemma4-12b-heretic:Q4_K_M -f Modelfile
#   scripts/model_gate.sh gemma4-12b-heretic:Q4_K_M --out ...

# 차순위(선택, 저비용) — Hy-MT2 7B abliterated 번역 특화
ollama pull hf.co/alexwkleung/Hy-MT2-7B-Abliterated-GGUF:Q4_K_M
scripts/model_gate.sh hf.co/alexwkleung/Hy-MT2-7B-Abliterated-GGUF:Q4_K_M --out data/outputs/model-gate-hymt2-7b-abl-$(date -u +%Y%m%d-%H%M%S)

# 2차(선택) — Qwen3.6 27B abliterated / Qwen3 14B abliterated / 대조군 TranslateGemma 12B
ollama pull huihui_ai/Qwen3.6-abliterated:27b-q4_K
ollama pull huihui_ai/qwen3-abliterated:14b
ollama pull translategemma:12b-it-q8_0     # 비-uncensored 대조군
```

중복 pull을 피하세요: `huihui_ai/gemma-4-abliterated:e4b`(평가 중, 제외), `huihui_ai/hunyuan-mt-abliterated:7b-q4_K_M`(기탈락), `kiwi_kiwi/Qwen3.8-abliterated-27b:q3k/q4k`(동일 digest 미러).

## 4. 한계 및 미검증 항목

- **직접 일→한 벤치 없음**: 어떤 후보도 공식/커뮤니티 ja→ko 번역 벤치 점수를 카드에 제시하지 않는다. 품질 근거는 (a) 기저 모델의 다국어 지원 범위(카드), (b) 자사 4B/8B 게이트 실측의 세대·계열 추론뿐이다.
- **abliteration 방법의 독립 검증 없음**: huihui-ai 계열은 카드 설명, culturerevolt는 heretic 방향 절제, Hy-MT2는 mlx-community `llm-abliteration`(카드)이라는 주장만 인용했다.
- **JSON 스키마 준수·`think:false` 거동은 전부 미실측**: 게이트가 판정한다. 특히 Qwen3.8/3.6는 thinking 기본 ON이라 파이프라인의 `think:false`가 Ollama 러너에서 실제로 추론을 끄는지 `/api/ps`·출력으로 확인 필요. Hy-MT2 카드의 프롬프트 민감도 실측은 EN→ZH이며 ja→ko·JSON 스키마는 미검증.
- **Ollama 러너 호환성**: Qwen3.8/3.6(hybrid attention), Gemma 4(12B 여기선 GGUF 변환본)의 속도·메모리 적재량은 태그 존재로만 확인했고 실측하지 않았다.
- **HF GGUF 직접 pull 태그명**: Ollama는 `hf.co/<repo>:<quant>` 관례를 쓰지만 각 파일명(`HY-MT2-7B-Abliterated-Q4_K_M.gguf`, `gemma-4-12b-heretic-Q4_K_M.gguf`)과 정확히 일치하는지 미확인 → 실패 시 `ollama create` 폴백 명령을 위에 적었다.
- 도구 한계: `web_search`(HTTP 402) 대신 직접 HTTP 열람. 수집 시각 이후 태그/양자화 변동 가능.

## 5. TDD 준수 검증 (docs/guides/TDD.md 6장 체크리스트)

이 작업은 **조사·문서 작성(탐색 등급)**이며 소스 코드·테스트를 수정하지 않았다. 따라서 아래 항목은 모두 "해당 없음"이며 근거는 다음과 같다.

| TDD 6장 항목 | 판정 | 근거 |
|---|---|---|
| CONTRACT 공개 API/에러 경로 대응 테스트 | 해당 없음 | 코드/계약 변경 없음. `crates/**`, `scripts/**`, `Cargo.toml` 미수정, 쓰기 허용 파일은 `docs/reviews/uncensored-candidates-ollama.md` 하나뿐 |
| 정상·경계·실패·취소 경로 테스트 | 해당 없음 | 구현 없음(조사 리포트). 기능 동작 없음 |
| 구현을 베끼지 않은 의미 있는 테스트 | 해당 없음 | 테스트 추가/수정 없음 |
| 단위/통합 테스트의 외부 상태 의존 | 해당 없음 | 테스트 실행 없음. 조사 중 외부 조회는 ollama.com/huggingface.co HTTP 열람뿐이며 산출물은 문서 |
| `cargo test --workspace`·`trunk build --release` | 해당 없음(미실행) | 코드 변경 없음. 제약상 빌드·서버·Ollama 호출 금지. 테스트 매트릭스: 0 tests (소스 미변경) — **0 passed / 0 failed / 0 ignored**(실행한 테스트 없음, 실패 이름/메시지 없음) |
| 실제 모델 E2E 증거 | 해당 없음 | 모델 pull/gate 실행은 코디네이터 몫으로 명시적으로 금지됨. 대신 실행할 pull/gate 명령 목록을 3장에 제시 |

- 테스트 매트릭스: 해당 없음(탐색 등급 문서 전용, 소스·테스트·스크립트 미수정).
- Red→Green: 해당 없음 — 실패 테스트 없음(실패 이름/메시지 없음). 소스·테스트 변경이 없어 Red→Green 사이클 미적용.
- 최종: 0 passed / 0 failed / 0 ignored (실행한 테스트 없음).
- 문서 작성 전/후 검증은 파일 존재·인용 URL 정상 응답(HTTP 200) 확인으로 대체했다.
- 수정 파일: `docs/reviews/uncensored-candidates-ollama.md` 1개. git 명령 미실행.
