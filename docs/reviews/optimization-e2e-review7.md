# 신모델 Qwen3.8-9B + 웨이브 8 품질 E2E 검토 (review7)

**Change tier: 탐색.** 리뷰/QA 증빙만 작성했다. 원시 로그와 지표는 [`optimization-e2e-data7.md`](../qa/optimization-e2e-data7.md), 전체 산출물은 gitignored `data/outputs/opt-bench9-20261218-231500/`에 있다. 대상 소스 HEAD `a8db8b6`가 현재 `e373d77` 이력에 포함되어 있다.

## 판정 요약

| 항목 | review6 / 기준 | 신모델 측정 | 판정 |
|---|---:|---:|---|
| 모델 스모크 | — | JSON schema 유효, 성인 대사 1건 거부 없음; 사전 적재 모델에서 26 tokens / 1.80 s (~40.2 tok/s) | 거부 검사는 통과, 단 warm smoke |
| 콜드 36p | 212.92 s; 허용 ≤223.6 s | **745.90 s**, exit 2, 33 성공/3 실패 | **홀드 실패 (3.50x 느림)** |
| 웜1 / 웜2 | 4.88 s 목표 ≤25 s | **163.78 / 134.25 s**, 각 33 성공/3 실패 | 전체 시간 목표 실패; 성공 33p는 cache-hit fast path |
| 자동 품질 | 기준 4건 (숫자3/기호1) | 숫자3, 기호0, 한자/가나/Latin4+ 0, **빈 번역55** | 퇴보; 10x 개선 실패 |
| 성공/실패 | 기준선 26/10, review6 36/0 | 33/3 반복 | 실패 페이지 재발 |
| 출력 | 36p, CBZ39, 문서36 | 세 실행 모두 36p, CBZ39, JSON/MD/HTML36; failed pages source fallback | 형식 완결, 번역 완결성 미달 |

## 속도·안정성

9B 모델은 review6 대비 3.5배 느렸다. cold 번역 단계 합은 1,220,007 ms (33 성공 페이지), P50 13,327 ms, P95 172,102 ms; 한 페이지 translate가 407,873 ms까지 걸렸다. 중국어 혼입, 잘못된 JSON, 일본어 잔존, 숫자 검증 실패가 재시도/rescue를 유발했다. 실패 페이지 p11/p26/p30은 cold와 warm1/warm2에서 모두 반복 실패(exit 2). 각 warm 실행에서 나머지 33페이지는 `cache_hit_translate=true`, translate 0 ms였지만 실패 재시도 때문에 전체 벽시계가 134–164초였다. review6의 4.88초 fast batch를 대체하지 못한다.

## 품질·육안

기준선 자동결함은 숫자 후보 3과 기호 1, 렌더 결함 6이었다. 신규 숫자 후보는 같은 3건이고 기호는 0이지만, 신규로 비어 있는 번역이 55건이며 3페이지가 실패했다. 숫자 후보 감소도 없고 10배 품질 개선과는 거리가 멀다. adult dialogue 표본 12+개에서 모델 거부/정책 문구는 없었지만, 의미 오역·음성 번역 왜곡이 확인됐다. 블라인드 A/B 표본/키는 만들었으나 사람 채점은 수행하지 않아 점수는 미측정이다.

픽셀 표본: p1 0 changed px로 유지, p3 bbox 밖 3 px(1px 확장 이내), p20 bbox 밖 1,605 px(약 1–2px halo) 및 흰 패치/아트 손실 잔존, p26은 번역 실패 후 원본 폴백 0 changed px(22영역 미번역), p33 0 detected/0 changed px로 보존. p17의 `・`/`ー` 잔류는 0이지만 발화 번역이 어색하다. 쌍 이미지: [`p1`](../qa/opt-e2e7-p01.png), [`p3`](../qa/opt-e2e7-p03.png), [`p17`](../qa/opt-e2e7-p17.png), [`p20`](../qa/opt-e2e7-p20.png), [`p26`](../qa/opt-e2e7-p26.png), [`p33`](../qa/opt-e2e7-p33.png).

## TDD / 검증

실제 `cargo test --workspace`: **394 passed, 0 failed, 2 ignored**; 릴리스 CLI 빌드 성공. TDD 검토 항목별 근거 및 wave8 선택적 LaMa의 Red→Green 자료는 QA 데이터 파일 §TDD에 기록했다. 그 문서에서 지적했듯 전체 wave8 변경에 대한 빌더 Red 증거를 이번 리뷰가 전부 확인하지는 못했다. 소스/테스트는 수정하지 않았다.

## 권고

**`eriktonon/qwen3.8-uncensored:9b`를 현재 1순위 대체 모델로 채택하지 말 것을 권고한다.** adult refusal 스모크만 통과했으며, 실제 36p 콜드/웜 속도는 review6 기준을 크게 놓치고, 세 페이지 실패와 대량 빈 번역 및 성인 대사 오역이 재현됐다. 모델 선정 재검토 전에는 반복 실패 페이지의 rescue 정책/JSON 길이 및 실제 출력 품질을 우선 조사하고, 다른 로컬 후보를 같은 36p 데이터와 같은 acceptance criteria로 비교해야 한다.

### 제한

단일 36p 실행 세트이며 모델/샘플 특성에 따른 분산 검증은 아니다. 직접 스모크는 모델이 이미 적재된 상태였다. 블라인드 품질 채점은 미완료이며 픽셀 검사는 지정 6페이지에 한정한다. 이 한계를 감안해도 cold/warm 속도와 page failure 결과는 채택 판정을 내리기에 충분히 불리하다.
