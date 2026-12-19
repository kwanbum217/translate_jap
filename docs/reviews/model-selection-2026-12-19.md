# 번역 모델 선정 (2026-12-19)

기본 번역 모델을 `huihui_ai/Qwen3.8-abliterated:27b-q3_K`로 교체했다(사용자 승인). 이전 기본 `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS`(27GB)는 2026-12-18 삭제됐다.

## 방법
- 모델 게이트(`scripts/model_gate.sh`): `~/Downloads/山姫の実 好美 第3話` 36p 콜드 실행, 판정은 `scripts/model_gate_report.py`(failed==0, 미번역 비율<0.02).
- 성인 대사 직접 호출 스모크(거부·JSON·언어), 모델 3종 대사 단위 비교(473개 대사).

## 게이트 결과 (36p)
| 모델 | 완료/실패 | 비고 |
|---|---|---|
| qwen3-abliterated:8b | 29/7 | JapaneseRemains 지배, 스모크 12/12 미번역 → 탈락 |
| qwen3:8b | 31/5 | JapaneseRemains·ChineseMix → 탈락 |
| translategemma:4b | 33/3 | InvalidJson 위주 → 탈락 |
| hunyuan-mt-abliterated 7B | 33/3 | 중국어 응답, MissingId → 탈락 |
| hy-mt1.5-abliterated 7b-q4_K | 33/3 | MissingId 164, JapaneseRemains 142 → 탈락 |
| gemma3-abliterated 12b-q8_0 | 6/30 | Ollama 로드 실패(`token_embd.weight` shape) → 무효 |
| gemma-4-abliterated 12b-qat | 35/1 | 연결 오류 1건 → 탈락(속도 약 16분) |
| gemma-4-abliterated e4b | 36/0 | 약 4.4분, 바이트 토큰 6줄 결함 |
| Hy-MT3 7B (heresy-ara) | 36/0 | 약 4분, 음차·오역(嫁→며느리) |
| **Qwen3.8-abliterated 27b-q3_K** | **36/0** | 약 8.5분, 가장 자연스럽고 의미 정확 |

## 검증기가 못 잡던 모델별 결함 (이번 변경으로 대응)
- e4b: 토크나이저 바이트 토큰 `<0xED>`가 글자로 출력(6줄). Qwen3.8: `っ`를 `ㅆ`로 출력(4줄). → `GarbledText` 규칙 추가.
- Qwen3.8: 반복 신음 페이지(21p)에서 Ollama `token repeat limit` 중단이 확률적으로 발생 → 온도 상향 재시도.
- 연결 끊김(`error sending request`)은 일시적 → 재시도.
- 최종 36p 실행: 36/0, 바이트 토큰 0·고립 자모 0·가나 0·한자 0.

## 문맥·번역 메모리 실험 (e4b JSON, 30p 입력)
| 조건 | 가나 줄 | 반복 대사 일관성 |
|---|---|---|
| 기본 | 7 | 0.793 |
| 배경+이전 2페이지 | 40 (이전 페이지의 `っ`/`・` 복사) | 0.862 |
| +번역 메모리(bge-m3 검색) | 7 | 0.966 |
- 번역 메모리 효과가 분명하나 반복 대사 그룹이 9개뿐이라 거친 수치다. 도입은 `crates/llm` 변경(핵심 등급)이라 별도 승인 필요.
- Hy-MT 계열은 시스템 프롬프트 없이 공식 템플릿(`Translate the following text into ...`, `[Background Information]`, `Reference the following translations`)을 쓴다. 평문 형식에서는 가나 잔존이 더 많았다.

## 한계
- 정답 번역이 없어 품질 판단은 불일치 대사를 사람이 읽은 평가이며 일본어 화자의 확인이 필요하다.
- Qwen3.8은 `チンポ`를 "성기"로 순화하는 등 원문 수위를 완화하는 경향이 있다(거부는 없음).
- 동시 부하(Docker Desktop 등)로 메모리가 부족하면 27B 모델이 스왑으로 정체한다(이번 세션 1회).

## 번역 메모리 도입 결과 (2026-12-19, 사용자 승인)
- 같은 책의 번역된 줄에서 동일 원문과 `bge-m3` 유사 줄을 `[참고 번역]`으로 프롬프트에 넣는다(`crates/llm` `select_memory`/`embed`, 서버 `build_memory`).
- Qwen3.8 36p 실측(번역 메모리 끔 → 켬): 36/0 → 36/0, 약 8.5분 → 9.4분, 반복 대사 일관성 **0.897 → 1.000**(갈리던 `……っ`, `〜〜っ`, `ママぁっ` 모두 통일), 가나 잔존 0.
- 한계: 반복 대사 그룹 9개(29줄)뿐이라 수치는 거칠다. 유사(퍼지) 매칭이 번역 품질을 올리는지는 측정하지 못했다(정답 번역 없음). 메모리 자체는 검증 대상이 아니라 모델이 무시할 수 있다.
