/**
 * orca-worker-mode: Orca 가 Dispatch 한 pi 워커(빌더·리뷰어)를 위한 실행 모드.
 *
 * Orca 워커 지시문("You are a dispatched worker")을 받거나 PI_ORCA_WORKER=1 로 기동되면 켜지고,
 * 코디네이터 pi 에는 영향이 없다.
 * 1. Capsule 의 mode/role 에 따라 하네스 지침을 빌더용 또는 리뷰어용으로 바꾼다.
 * 2. Orca 가 금지한 로컬 질문(question), 하위 에이전트(subagent), 배경 실행(bg_run/bg_status/bg_kill) 도구를 끈다.
 * 3. Capsule 의 allowed_write_files(리뷰어는 report_path/.orca/ 만 허용) 밖 edit/write 를 편집 시점에 막는다.
 * 4. refac-guard 의 "확인" 규칙은 PI_ORCA_WORKER=1 로 즉시 거부되게 한다(사람 없는 3분 정체 방지).
 * 5. worker_done 은 실제 명령 성공(tool_result !isError) 시에만 완료로 인정한다.
 * 6. 턴을 끝내기 전에 미커밋 변경, 보고 파일(JSON 유효성 포함), worker_done 발신 여부를 점검해 빠진 것이 있으면 이어서 하게 한다.
 */
import * as fs from "node:fs";
import * as path from "node:path";
import type { ExtensionAPI } from "@earendil-works/pi-coding-agent";

const MARKER = "You are a dispatched worker";
const MAX_SETTLE_NUDGES = 2;
const DISABLED_WORKER_TOOLS = new Set(["question", "subagent", "bg_run", "bg_status", "bg_kill"]);

const BUILDER_RULES = `- 너는 Orca 가 Dispatch 한 빌더 워커다. 코디네이터는 이 터미널을 보지 못한다. 진행 보고는 하지 않고, 질문·차단·완료만 orca orchestration 명령으로 보낸다.
- 시작하면 지시문의 Task ID 로 .orca/capsules/<task_id>/capsule.yaml 을 한 번 읽는다. Capsule 이 정본이다. README.md, AGENTS.md, SKILLS.md 를 다시 읽지 않는다. "재조사 불필요" 사실은 다시 조사하지 않는다.
- 쓰기는 Capsule 의 allowed_write_files 와 report_path 뿐이다. 범위 밖 수정은 하네스가 막는다. 범위가 부족하면 orca orchestration ask 로 묻고 턴을 끝낸다.
- 빌더 순서: (1) 결함 위치를 grep 으로 찾아 그 근처만 읽는다 (2) 바뀔 동작을 단언하는 시험을 먼저 쓰고 실패를 확인한다 (3) 최소 수정 (4) Capsule 의 verification_commands 를 앞단에서 끝까지 실행한다. bg_run 과 & 배경 실행을 쓰지 않는다 (5) 변경 파일만 경로를 지정해 git add 하고 Capsule 이 정한 메시지로 커밋한다. git add -A, git stash, 다른 브랜치 checkout 금지 (6) report_path 에 ORCA_WORKER_DONE_V2 JSON 을 쓴다. verification 의 건수는 마지막 수정 뒤 실제 출력 그대로 (7) 지시문의 worker_done 명령을 정확히 한 번 보낸다.
- worker_done 명령의 --files-modified 는 쉼표로만 구분한다(예: --files-modified a.py,tests/b.py). 공백을 넣으면 명령이 실패한다. --body 는 한 줄 따옴표 문자열로 쓴다.
- 편집한 .py 파일은 하네스가 편집 직후 ruff format 으로 서식을 맞춘다. 도구 결과에 서식 변경 안내가 붙으면 그 파일을 다시 편집하기 전에 해당 범위를 다시 읽는다.
- 새 시험이 import 하는 새 심볼은 시험 함수 안에서 import 한다(파일 맨 위 import 는 기준 코드에서 수집 오류가 된다).
- 시험이 이번 변경과 무관하게 실패하거나 Capsule 의 사실이 코드와 다르면 범위를 넓히지 말고 escalation 을 보낸다.
- 결과를 기다리겠다며 턴을 끝내지 않는다. 검증·커밋·보고·worker_done 까지 같은 흐름에서 마친다.
- 큰 파일은 grep 으로 위치를 먼저 찾고 필요한 범위만 읽는다. 같은 범위를 다시 읽지 않는다.`;

const REVIEWER_RULES = `- 너는 Orca 가 Dispatch 한 리뷰어 워커다(읽기 전용). 코디네이터는 이 터미널을 보지 못한다. 진행 보고는 하지 않고, 질문·차단·완료만 orca orchestration 명령으로 보낸다.
- 시작하면 지시문의 Task ID 로 .orca/capsules/<task_id>/capsule.yaml 을 한 번 읽는다. Capsule 이 정본이다. README.md, AGENTS.md, SKILLS.md 를 다시 읽지 않는다. "재조사 불필요" 사실은 다시 조사하지 않는다.
- 소스·시험·문서를 수정하지 않는다. git add, git commit, git stash, 다른 브랜치 checkout 을 절대 수행하지 않는다. 쓰기는 오직 report_path 의 리뷰 보고 JSON 뿐이다.
- 리뷰 순서: (1) Capsule 이 지정한 기준 커밋과의 git diff 및 관련 파일을 grep/read 로 읽는다 (2) 필요 시 Capsule 의 verification_commands 를 앞단에서 실행한다. bg_run 과 & 배경 실행을 쓰지 않는다 (3) review_checklist 모든 항목을 코드와 시험 근거(파일:행)로 판정해 report_path 에 ORCA_REVIEW_DONE_V2 JSON 을 한 번에 쓴다 (4) 지시문의 worker_done 명령을 정확히 한 번 보낸다.
- worker_done 명령의 --body 는 한 줄 따옴표 문자열로 쓴다. 커밋을 늘리지 않는다.
- 결과를 기다리겠다며 턴을 끝내지 않는다. 검증·보고 JSON 작성·worker_done 까지 같은 흐름에서 마친다.
- 큰 파일은 grep 으로 위치를 먼저 찾고 필요한 범위만 읽는다. 같은 범위를 다시 읽지 않는다.`;

const REPO_BUILDER_RULES = `- 너는 이 저장소의 Orca 빌더 워커다. 소유 범위는 작업 명세와 AGENTS.md를 따른다.
- TDD 필수: 실패하는 테스트를 먼저 작성하고(Red 확인) → 최소 구현(Green) → 리팩터. 완료 보고에 테스트 매트릭스, 실제 실행 명령, Red였던 테스트 이름/실패 메시지, 최종 통과 수/실패 0/무시 수를 포함한다.
- 완료 보고 본문(--body/--body-file)에는 반드시 "테스트 매트릭스", "Red→Green ... 실패 이름/메시지", "<N> passed / 0 failed / 0 ignored" 문구를 포함하라. 3문장 요약만 보내면 정책 훅이 차단한다. 차단되면 훅 소스나 시스템 전체를 grep하지 말고, 차단 사유에 적힌 누락 항목을 본문에 보완해 다시 보내라. 전체 디스크 검색(grep ... / , find /)과 장시간(>5분) 명령은 금지한다.
- git 상태 변경 금지(commit/add/checkout/reset/stash/push 등) — 코디네이터 전용. 읽기 전용(git status/diff/log)만 허용.
- 정책 문서(AGENTS.md, docs/orchestration/**, .githooks/**, scripts/policy/**) 수정 금지.
- 작업이 끝나면 반드시 orca orchestration send --type status (또는 worker_done)로 완료 보고를 보내고 턴을 끝낸다. 보고 누락 금지.`;

const REPO_REVIEWER_RULES = `- 너는 이 저장소의 Orca 리뷰어 워커다(읽기 전용). 소스 코드·테스트는 수정하지 않는다.
- 쓰기는 docs/reviews/**, docs/qa/**, data/** (해당 시)만 허용한다. git 상태 변경 금지.
- TDD 준수 검증 필수: 테스트 매트릭스/Red→Green 증거/실행 명령/최종 통과 수를 체크리스트로 확인하고, 리포트에 대조한 HEAD와 파일 시각을 적는다.
- 완료 보고 본문에는 반드시 "테스트 매트릭스", "Red→Green ... 실패 이름/메시지", "<N> passed / 0 failed / 0 ignored" 문구를 포함하라. 차단되면 훅 소스나 시스템 전체를 grep하지 말고, 차단 사유의 누락 항목을 보완해 다시 보내라. 전체 디스크 검색(grep ... / , find /)과 장시간(>5분) 명령은 금지한다.
- 작업이 끝나면 반드시 orca orchestration send --type status (또는 worker_done)로 완료 보고를 보내고 턴을 끝낸다. 보고 누락 금지.`;

function extractMessageBody(cmd: string, cwd: string): string {
	const fileMatch = cmd.match(/--body-file\s+["']?([^\s"']+)["']?/);
	if (fileMatch?.[1]) {
		const p = path.resolve(cwd, fileMatch[1]);
		return fs.existsSync(p) ? fs.readFileSync(p, "utf8") : "";
	}
	const quoted = cmd.match(/--body\s+(["'])([\s\S]*?)\1/);
	if (quoted?.[2]) return quoted[2];
	return cmd;
}

function reportEvidenceProblems(body: string): string[] {
	const problems: string[] = [];
	if (!/테스트\s*매트릭스|test\s*matrix/i.test(body)) problems.push("테스트 매트릭스 누락");
	if (!/\bred\b|red\s*(→|->|to)\s*green|red\s*확인|실패/i.test(body)) problems.push("Red→Green(Red 실패 이름/메시지) 증거 누락");
	if (!/\b\d+\s*(?:passed|개?\s*통과)|\bpassed\b|0\s*failed|실패\s*0|통과\s*\d+/i.test(body)) problems.push("최종 테스트 통과 수/실패 0 결과 누락");
	return problems;
}

function parseList(yaml: string, key: string): string[] {
	const lines = yaml.split("\n");
	const start = lines.findIndex((l) => l.startsWith(`${key}:`));
	if (start < 0) return [];
	const out: string[] = [];
	for (const l of lines.slice(start + 1)) {
		const m = l.match(/^\s+-\s+["']?([^"']+)["']?\s*$/);
		if (m) out.push(m[1].trim());
		else if (/^\S/.test(l)) break;
	}
	return out;
}

function parseScalar(yaml: string, key: string): string | undefined {
	const m = yaml.match(new RegExp(`^${key}:\\s*["']?([^"'\\n#]+)["']?\\s*(?:#.*)?$`, "m"));
	return m?.[1].trim();
}

function extractTaskId(prompt: string): string | undefined {
	const byHeader = prompt.match(/Your task ID is:\s*([A-Za-z0-9_-]+)/);
	if (byHeader?.[1]) return byHeader[1];
	const byPath = prompt.match(/\.orca\/capsules\/([A-Za-z0-9_-]+)\/capsule\.yaml/);
	return byPath?.[1];
}

function isAllowedPath(rel: string, patterns: string[]): boolean {
	return patterns.some((a) => {
		if (rel === a) return true;
		if (a.endsWith("/") && rel.startsWith(a)) return true;
		if (a.endsWith("/**") && rel.startsWith(a.slice(0, -2))) return true;
		if (a.endsWith("/*") && rel.startsWith(a.slice(0, -1)) && !rel.slice(a.length - 1).includes("/")) return true;
		return false;
	});
}

function parseDirtyFiles(stdout: string): string[] {
	const out: string[] = [];
	for (const raw of stdout.split("\n")) {
		if (raw.length < 4) continue;
		let f = raw.slice(3).trim();
		const arrow = f.indexOf(" -> ");
		if (arrow >= 0) f = f.slice(arrow + 4).trim();
		if (f) out.push(f.split(path.sep).join("/"));
	}
	return out;
}

function validateReportJson(cwd: string, reportPath: string | undefined): string | undefined {
	if (!reportPath) return undefined;
	const abs = path.join(cwd, reportPath);
	if (!fs.existsSync(abs)) return `보고 파일 ${reportPath} 이 없습니다`;
	try {
		JSON.parse(fs.readFileSync(abs, "utf8"));
	} catch (e) {
		return `보고 파일 ${reportPath} JSON 구문 오류: ${(e as Error).message}`;
	}
	return undefined;
}

export default function (pi: ExtensionAPI) {
	let active = process.env.PI_ORCA_WORKER === "1";
	let capsuleLoaded = false;
	let repoMode = false;
	let repoIsReviewer = false;
	let isReviewer = false;
	let allowed: string[] = [];
	let reportPath: string | undefined;
	let doneSent = false;
	let waiting = false;
	let nudges = 0;
	const pendingDoneIds = new Set<string>();
	const pendingWaitIds = new Set<string>();

	const loadCapsule = (cwd: string, taskId: string) => {
		const candidates = taskId.startsWith("task_") ? [taskId] : [taskId, `task_${taskId}`];
		for (const dir of candidates) {
			const p = path.join(cwd, ".orca", "capsules", dir, "capsule.yaml");
			if (!fs.existsSync(p)) continue;
			const y = fs.readFileSync(p, "utf8");
			const mode = (parseScalar(y, "mode") ?? "").toLowerCase();
			const role = (parseScalar(y, "role") ?? "").toLowerCase();
			isReviewer = mode === "reviewer" || role === "reviewer";
			allowed = parseList(y, "allowed_write_files");
			reportPath = parseScalar(y, "report_path")?.split(path.sep).join("/");
			capsuleLoaded = true;
			return;
		}
	};

	const disableWorkerTools = () => {
		const keep = pi.getActiveTools().filter((t) => !DISABLED_WORKER_TOOLS.has(t));
		pi.setActiveTools(keep);
	};

	pi.on("session_start", async () => {
		if (process.env.PI_ORCA_WORKER === "1") {
			active = true;
		}
	});

	pi.on("before_agent_start", async (event, ctx) => {
		const prompt = String(event.prompt ?? "");
		if (!active && event.messageType === "user" && prompt.includes(MARKER)) {
			active = true;
			process.env.PI_ORCA_WORKER = "1";
		}
		if (active && !capsuleLoaded) {
			const taskId = extractTaskId(prompt);
			if (taskId) loadCapsule(ctx.cwd, taskId);
		}
		if (!active) return undefined;
		// Repos without .orca/capsules still get repo-policy enforcement (AGENTS.md + policy docs):
		// git-state blocking, reviewer write scope, completion report evidence, and settle nudges.
		if (!capsuleLoaded) {
			const hasRepoPolicy =
				fs.existsSync(path.join(ctx.cwd, "AGENTS.md")) &&
				fs.existsSync(path.join(ctx.cwd, "docs", "orchestration", "TDD_DISPATCH.md"));
			if (!hasRepoPolicy) return undefined;
			repoMode = true;
			repoIsReviewer = /reviewer|리뷰어/i.test(prompt);
			disableWorkerTools();
			const rules = repoIsReviewer ? REPO_REVIEWER_RULES : REPO_BUILDER_RULES;
			const sections = event.systemPromptOptions?.sections;
			if (sections) {
				sections["harness"] = rules;
				return undefined;
			}
			return { systemPrompt: `${event.systemPrompt}\n\n<harness>\n${rules}\n</harness>` };
		}
		disableWorkerTools();

		const rules = isReviewer ? REVIEWER_RULES : BUILDER_RULES;
		const sections = event.systemPromptOptions?.sections;
		if (sections) {
			sections["harness"] = rules;
			return undefined;
		}
		return { systemPrompt: `${event.systemPrompt}\n\n<harness>\n${rules}\n</harness>` };
	});

	pi.on("tool_call", async (event, ctx) => {
		if (!active || (!capsuleLoaded && !repoMode)) return undefined;
		if (event.toolName === "bash") {
			const cmd = String((event.input as Record<string, unknown>).command ?? "");
			if (repoMode) {
				if (/\b(?:grep|rg|find)\b[^|;&]*\s\/(?:\s|$|\*)/.test(cmd)) {
					return {
						block: true,
						reason: "정책: 루트(/) 전체 검색은 금지입니다. 작업 디렉터리 하위(crates/, docs/ 등)로 범위를 한정하십시오.",
					};
				}
				if (/\bgit\s+(add|commit|stash|checkout|reset|rebase|merge|cherry-pick|push|branch\s+-[dD])\b/.test(cmd)) {
					return {
						block: true,
						reason: "정책: 워커는 git 상태를 바꾸는 명령을 실행할 수 없습니다(코디네이터 전용). 읽기 전용 git status/diff/log만 허용됩니다.",
					};
				}
				if (/orca orchestration send\b/.test(cmd)) {
					const isWorkerDone = /worker_done/.test(cmd);
					const isStatusSend = /--type\s+status/.test(cmd);
					const isFinalStatus =
						isStatusSend && /작업 완료|완료 보고|final report|work complete|done report/i.test(cmd);
					if ((isWorkerDone || isFinalStatus) && !/--outcome\s+failed/.test(cmd)) {
						const body = extractMessageBody(cmd, ctx.cwd);
						const problems = body ? reportEvidenceProblems(body) : ["보고 본문을 읽을 수 없음(--body-file 사용 권장)"];
						if (problems.length) {
							return {
								block: true,
								reason: `정책: 완료 보고에 필수 증거가 없습니다(${problems.join(", ")}). --body/--body-file 본문에 "테스트 매트릭스: ...", "Red→Green: ... 실패 <테스트 이름/메시지>", "최종: <N> passed / 0 failed / 0 ignored"를 넣어 다시 보내십시오. 훅 소스/시스템 전체 grep 금지.`,
							};
						}
					}
					if (isWorkerDone || isStatusSend) pendingDoneIds.add(event.toolCallId);
				}
				if (
					/orca orchestration ask\b/.test(cmd) ||
					(/orca orchestration send\b/.test(cmd) && /--type\s+(escalation|question)/.test(cmd))
				) {
					pendingWaitIds.add(event.toolCallId);
				}
				return undefined;
			}
			if (isReviewer && /\bgit\s+(add|commit|stash|checkout|reset|rebase|merge|cherry-pick)\b/.test(cmd)) {
				return {
					block: true,
					reason: "리뷰어 모드: git 상태를 바꾸는 명령(add/commit/stash/checkout 등)은 금지입니다.",
				};
			}
			if (/orca orchestration send\b/.test(cmd) && /worker_done/.test(cmd)) {
				if (!/--outcome\s+failed/.test(cmd)) {
					const problems: string[] = [];
					const reportIssue = validateReportJson(ctx.cwd, reportPath);
					if (reportIssue) problems.push(reportIssue);
					const st = await pi.exec("git", ["status", "--porcelain"], { cwd: ctx.cwd });
					const dirty = parseDirtyFiles(st.stdout).filter((f) => {
						if (f.startsWith(".orca/") || (reportPath && f === reportPath)) return false;
						if (isReviewer) return true;
						return !capsuleLoaded || allowed.length === 0 || isAllowedPath(f, allowed);
					});
					if (dirty.length) {
						problems.push(
							isReviewer
								? `리뷰어가 수정한 미커밋 파일이 있습니다(원복 필요): ${dirty.join(", ")}`
								: `커밋하지 않은 변경이 있습니다: ${dirty.join(", ")}`,
						);
					}
					if (problems.length) {
						return {
							block: true,
							reason: `워커 모드: worker_done 전송 전 점검 실패 - ${problems.join("; ")}. 조치를 마친 뒤 다시 보내십시오. 끝낼 수 없으면 --outcome failed 로 사유를 보고하십시오`,
						};
					}
				}
				pendingDoneIds.add(event.toolCallId);
			}
			if (/orca orchestration ask\b/.test(cmd) || (/orca orchestration send\b/.test(cmd) && /--type\s+(escalation|question)/.test(cmd))) {
				pendingWaitIds.add(event.toolCallId);
			}
			return undefined;
		}

		if (event.toolName !== "edit" && event.toolName !== "write") return undefined;
		const abs = path.resolve(ctx.cwd, String((event.input as Record<string, unknown>).path ?? ""));
		const rel = path.relative(ctx.cwd, abs).split(path.sep).join("/");
		if (rel.startsWith("..")) {
			return { block: true, reason: "워커 모드: 작업 디렉터리 밖 파일은 쓰지 않습니다(계약 위반)" };
		}
		if (rel.startsWith(".orca/") || (reportPath && rel === reportPath)) return undefined;

		if (repoMode) {
			if (repoIsReviewer) {
				const ok = rel.startsWith("docs/reviews/") || rel.startsWith("docs/qa/") || rel.startsWith(".orca/");
				if (!ok) {
					return {
						block: true,
						reason: `리뷰어 모드: ${rel} 은 쓸 수 없습니다. docs/reviews/**, docs/qa/**, data/** 외 수정 금지.`,
					};
				}
			}
			if (
				rel === "AGENTS.md" ||
				rel.startsWith("docs/orchestration/") ||
				rel.startsWith(".githooks/") ||
				rel.startsWith("scripts/policy/")
			) {
				return { block: true, reason: "정책 파일(AGENTS.md/docs/orchestration/.githooks/scripts/policy)은 코디네이터만 수정합니다." };
			}
			return undefined;
		}

		if (isReviewer) {
			return {
				block: true,
				reason: `리뷰어 모드: ${rel} 은 쓸 수 없습니다. 리뷰어는 ${reportPath ?? ".orca/ 아래 보고 JSON"} 만 작성할 수 있습니다`,
			};
		}

		if (!capsuleLoaded) return undefined;
		if (allowed.length === 0) {
			return {
				block: true,
				reason: `워커 모드: Capsule allowed_write_files 가 비어 있어 ${rel} 을 쓸 수 없습니다. 범위가 필요하면 orca orchestration ask 로 요청하십시오`,
			};
		}
		if (isAllowedPath(rel, allowed)) return undefined;
		return {
			block: true,
			reason: `워커 모드: ${rel} 은 Capsule allowed_write_files(${allowed.join(", ")}) 밖입니다. 꼭 필요하면 orca orchestration ask 로 범위를 요청하십시오`,
		};
	});

	pi.on("tool_result", async (event) => {
		if (!active) return;
		if (pendingDoneIds.delete(event.toolCallId) && !event.isError) {
			doneSent = true;
		}
		if (pendingWaitIds.delete(event.toolCallId) && !event.isError) {
			waiting = true;
		}
	});

	pi.on("agent_before_settle", async (event, ctx) => {
		if (!active || (!capsuleLoaded && !repoMode) || nudges >= MAX_SETTLE_NUDGES || doneSent || waiting) {
			waiting = false;
			return undefined;
		}
		if (!capsuleLoaded && repoMode) {
			nudges++;
			return {
				entries: [
					...event.entries,
					{
						type: "custom_message",
						customType: "orca-worker-policy",
						content:
							"<harness-hint>완료 보고가 아직 전송되지 않았습니다. 작업이 끝났다면 `orca orchestration send --type status --subject \"작업 완료 보고\" --body-file <보고서>`(또는 worker_done)로 구현 요약, 테스트 매트릭스, Red→Green 증거, 변경 파일, 미해결/블로커를 보낸 뒤 턴을 끝내라. 질문/차단이라면 escalation/question을 보내라.</harness-hint>",
						display: false,
					},
				],
				continue: true,
			};
		}
		const missing: string[] = [];
		const st = await pi.exec("git", ["status", "--porcelain"], { cwd: ctx.cwd });
		const dirty = parseDirtyFiles(st.stdout).filter((f) => {
			if (f.startsWith(".orca/") || (reportPath && f === reportPath)) return false;
			if (isReviewer) return true;
			return allowed.length > 0 && isAllowedPath(f, allowed);
		});
		if (dirty.length) {
			missing.push(isReviewer ? `리뷰어가 남긴 미커밋 변경(원복 필요): ${dirty.join(", ")}` : `커밋하지 않은 범위 내 변경: ${dirty.join(", ")}`);
		}
		const reportIssue = validateReportJson(ctx.cwd, reportPath);
		if (reportIssue) missing.push(reportIssue);
		missing.push("worker_done 을 아직 보내지 않았음");
		nudges++;
		return {
			entries: [
				...event.entries,
				{
					type: "custom_message",
					customType: "orca-worker-check",
					content: `<harness-hint>워커 종료 전 점검: ${missing.join("; ")}. 질문·차단으로 멈춘 것이라면 orca orchestration ask 또는 escalation 을 보냈는지 확인하고, 아니면 남은 단계를 마친 뒤 worker_done 을 정확히 한 번 보내라.</harness-hint>`,
					display: false,
				},
			],
			continue: true,
		};
	});
}
