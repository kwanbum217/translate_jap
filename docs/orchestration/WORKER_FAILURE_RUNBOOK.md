# 워커 오류 대응·회수 런북 (코디네이터 전용)

모델 한도/장애로 워커가 `worker_done` 없이 멈추면 **감지 → 판정 → 회수 → 교체 → 기록** 순서로 처리한다. 2026-12-19 사고(opencode 429, coarena 503, Codex usageLimitReached)에서 정리했다.

> 워커는 기본적으로 `--worktree current`를 공유하므로 별도 git 워크트리는 없다. **회수 대상은 Dispatch와 터미널(프로세스)** 이다. 별도 워크트리를 만든 경우에만 `orca worktree rm`을 쓴다.

## 1. 감지
- `orca orchestration check` 의 `Worker stopped without reporting`(escalation) 또는 `worker-done` 없는 종료.
- `orca orchestration worker-list` 에서 `liveness=live` 이지만 진척이 없거나 `attention=failure,interruption`.
- `orca orchestration worker-read --dispatch <id>` 마지막 출력에서 아래 패턴을 찾는다.

| 패턴 | 의미 | 조치 |
|---|---|---|
| `429`, `FreeUsageLimitError`, `usageLimitReached`, `rate limit` | 무료/사용 한도 | 해당 **프로바이더 전체**를 당일 제외 |
| `503`, `maintenance_mode` | 서버 점검 | 해당 프로바이더 제외, 30분 후 재확인 |
| `401/403`, 모델 없음 | 설정/권한 | 모델 ID 확인 후 교체 |
| 같은 오류 3회 반복(`Retry failed after 3 attempts`) | 복구 불가 | 즉시 회수 |

## 2. 회수 (오류 즉시, 교체 전에 먼저)
```bash
orca orchestration worker-stop    --dispatch <ctx_id>   # 아직 live 인 터미널/프로세스 종료 (state=stopped)
orca orchestration worker-release --dispatch <ctx_id>   # 이미 abandoned/settled 인 터미널 해제 (state=released)
orca orchestration worker-list | grep <ctx_id>          # terminalState=released, liveness=exited 확인
```
- 반쯤 쓰인 산출물은 `git status`/`ls` 로 확인한다. 쓸 만하면 교체 워커 명세의 Read first에 경로를 넣어 재사용하고, 아니면 해당 파일만 지운다(다른 워커 파일 금지).
- 워커가 띄운 서버/포트(예: 8799)가 남았으면 `lsof -iTCP:<port> -sTCP:LISTEN` 로 **출처 확인 후** 자기가 띄운 것만 종료한다.
- 영수증/`.err` 는 지우지 않고 `docs/orchestration/receipts/` 에 `<spec>b/c` 접미사로 시도 순서를 남긴다.

## 3. 교체 (폴백 체인, AGENTS.md 9장 규칙 준수)
기본 순서(위가 소진/장애면 다음):
1. Codex `gpt-6-luna` (소진 시 즉시 다음)
2. `openrouter/recursive/flint-v1.1:free` → `openrouter/~recursive/flint-latest:free` (구현)
3. `openrouter/nvidia/nemotron-3.5-super-vl:free` → `nemotron-3-ultra-550b-a55b:free`(심층) (리뷰/분석), `nemotron-3.5-lightning:free`(경량)
4. `opencode/*-free`, `opencode-go/*`, `coarena/*` (한도/점검이 잦으니 3번이 막혔을 때만)
- 딥시크 무료 모델: 기본 금지. **사용자가 해당 기간에 명시 허용한 경우에만** 사용하고, 그 사실을 로그에 남긴다. Claude Haiku 금지.
- 재시작은 반드시 래퍼로: `python3 scripts/policy/worker_start.py <spec> --agent pi --model <다음 모델> --task-title "<원제> (retry N)" --json > receipts/<n>X-....json`. 명세는 그대로 재사용하고 TDD 블록이 본문에 있는지 확인한다(교체 시에도 TDD 지시 필수).
- 같은 프로바이더에서 **한 번 한도/점검 오류가 났으면 교체 시 그 프로바이더를 건너뛴다.**

## 4. 동시성 상한
- 무료 프로바이더는 동시 접속 한도가 낮다. **같은 프로바이더 워커는 최대 6개**까지만 동시에 띄우고, 4개 이상 병렬 시 서로 다른 프로바이더에 분산한다.
- 워커가 Ollama를 쓰지 않는 작업이면 명세에 "Ollama 호출 금지"를 적어 코디네이터 벤치와 충돌하지 않게 한다.

## 5. 기록
- `docs/orchestration/README.md` 진행 로그에 1줄: 시각, 실패 워커/모델, 오류 패턴, 회수 명령 결과, 교체 모델, 영수증 경로.
- `METRICS.md` 에는 교체 횟수를 rework 로 기록한다.
- 한도가 풀리는 시각(예: Codex 2027-01-17 21:56 KST)이 알려지면 로그에 적어 불필요한 재시도를 막는다.

## 6. 체크리스트 (한 장)
- [ ] 오류 패턴 확인(`worker-read`)  - [ ] `worker-stop`/`worker-release` 로 터미널 회수
- [ ] 남은 프로세스/포트 정리  - [ ] 부분 산출물 판정  - [ ] 프로바이더 제외 목록 갱신
- [ ] 다음 모델로 `worker_start.py` 재시작(TDD 블록 포함)  - [ ] README 로그 1줄
