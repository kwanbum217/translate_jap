# 구현 계약 (Architecture & Crate Contract)

이 문서는 병렬로 구현되는 크레이트들의 **공개 API, 데이터 규칙, 파일 소유권**을 고정한다.
모든 빌더/리뷰어는 작업 전 이 문서와 [`../planning/PLAN.md`](../planning/PLAN.md), [`../reference/MODELS.md`](../reference/MODELS.md)를 읽는다.

- 기준 Rust: 1.100.1 stable (설치됨: `source "$HOME/.cargo/env"`), edition 2021
- 워크스페이스: `core`, `llm`, `ml`, `render`, `server` / 별도: `crates/ui` (trunk, workspace exclude)
- 최종 산출물: **CLI `translate-jap translate <zip|이미지|폴더> --out <dir>`** 가 페이지별 번역 이미지 + 번역 문서(md/html/json) + CBZ를 출력. 그 위에 **`translate-jap serve`** 웹 API/UI(Leptos).

## 0. 작업 규칙 (모든 워커 공통)

1. **파일 소유권**: 자신에게 배정된 크레이트 디렉터리만 수정한다. 루트 `Cargo.toml`, `crates/core`, `docs/`(자기 리포트 제외), 다른 크레이트는 건드리지 않는다. 계약 변경이 필요하면 `orca orchestration ask`로 코디네이터에게 질문하거나 최종 보고에 명시한다.
2. **git**: 커밋/체크아웃/리셋/브랜치 변경 금지 (코디네이터가 커밋/푸시). 같은 워크스페이스를 공유하므로 `cargo` 는 `target/` 락을 기다릴 수 있다 — 정상이다.
3. **의존성**: 자신의 `crates/<x>/Cargo.toml` 에 필요한 크레이트를 직접 추가해도 된다. 루트 `Cargo.toml` 의 `[workspace.dependencies]` 는 수정 금지. `path` 의존은 아래 표를 사용.
4. **언어/스타일**: Rust 2021, `thiserror` 로 에러 타입 정의, `anyhow` 는 바이너리/테스트에서만. `unsafe` 금지. 공개 항목에 `///` 문서 주석. `unwrap()/expect()` 는 테스트/불변식 외 금지.
5. **테스트 — TDD 필수**: 이 프로젝트는 **테스트 우선(TDD, Red→Green→Refactor)** 으로 구현한다. 상세 규칙은 [`../guides/TDD.md`](../guides/TDD.md), 추적표는 [`../qa/TEST_MATRIX.md`](../qa/TEST_MATRIX.md).
   - 모듈/함수 단위로 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서를 지킨다. 이미 구현된 모듈도 계약 항목별 테스트를 점검·보강한다.
   - 외부 모델/네트워크 없이 도는 단위·통합 테스트를 `src`(`#[cfg(test)] mod tests`) 및 `crates/<x>/tests/` 에 둔다. 임시 디렉터리를 쓰고 실제 `data/`·모델 파일에 의존하지 않는다.
   - 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리하고 실행 방법·결과를 보고한다.
   - 자기 크레이트의 `cargo test -p <pkg>` 가 모두 통과해야 완료다. 정상 경로뿐 아니라 경계/실패/취소/에러 경로를 테스트한다.
6. **완료 보고**: `orca` 워커는 작업 종료 시 `worker_done` 으로 (1) 구현 요약 (2) **테스트 매트릭스(요구사항↔테스트 이름)** 및 Red→Green 증거 (3) 실행한 검증 명령과 결과 (4) 남은 이슈/가정을 보고한다. 추측으로 완료라고 하지 않는다.
7. **TDD 리뷰**: 리뷰어는 기능/품질뿐 아니라 TDD 준수(테스트 커버리지, 무의미한 테스트 여부, 실패 경로 테스트, `cargo test --workspace` 통과)를 `docs/guides/TDD.md` 6장 체크리스트로 검증한다.

### 크레이트 의존 매트릭스

| 위치 | 패키지명 | lib 이름 | 의존 |
|---|---|---|---|
| `crates/core` | `translate-jap-core` | `translate_jap_core` | (기초) |
| `crates/llm` | `translate-jap-llm` | `translate_jap_llm` | core |
| `crates/ml` | `translate-jap-ml` | `translate_jap_ml` | core |
| `crates/render` | `translate-jap-render` | `translate_jap_render` | core |
| `crates/server` | `translate-jap-server` (bin `translate-jap`) | `translate_jap_server` | core, llm, ml, render |
| `crates/ui` | `translate-jap-ui` (cdylib, trunk) | — | (REST + SSE만 사용) |

## 1. 공통 규칙

- **좌표**: `BBox { x1, y1, x2, y2 }` 는 **원본 페이지 이미지의 픽셀 좌표**(f32, 좌상단 원점). API/DB 모두 픽셀 좌표. `idx` 는 페이지/영역 모두 **0-based**. 문서 출력의 페이지 번호는 `idx + 1`.
- **시간**: 유닉스 타임스탬프(초 또는 ms)는 `i64`. ID는 `translate_jap_core::new_id()` (UUID v4 단순 문자열).
- **에러**: 각 크레이트는 `thiserror` 기반 `Error` 열거형 + `pub type Result<T> = std::result::Result<T, Error>`.
- **비동기**: `llm` 은 `reqwest` + `tokio`; `ml`/`render` 은 동기 CPU 함수(서버가 `tokio::task::spawn_blocking` 으로 호출). `ml` 타입은 `Send + Sync` 여야 하며 내부 `Mutex` 로 직렬화/풀링한다.
- **경로**: `AppConfig::from_env()` 기준. 데이터 디렉터리 기본 `./data`:
  - `data/app.db` (SQLite)
  - `data/models/...` (아래 `ModelPaths`)
  - `data/books/{book_id}/pages/{idx:03}.{ext}` (원본, 재인코딩 없이 바이트 그대로)
  - `data/books/{book_id}/translated/{idx:03}.webp` (번역본)
  - `data/books/{book_id}/thumbs/{idx:03}.webp` (긴 변 1280 썸네일)
  - `data/cache/...` (마스크/인페인팅 배경 등 파일 캐시)
  - `data/exports/{book_id}/...` (내보내기 결과)
  - DB `image_path`/`translated_path`/`thumb_path` 는 `data_dir` 기준 **상대 경로**로 저장한다(예: `books/<id>/pages/000.webp`).
- **캐시 키**: `translate_jap_core::hash` 함수 사용. DB `cache(k TEXT PK, v TEXT, created_at INTEGER)` 테이블에 JSON/문자열 저장.
- **로깅**: `tracing` 사용(라이브러리는 매크로만, 바이너리에서 subscriber 초기화).

## 2. `translate-jap-core` (코디네이터가 구현 완료; 수정 금지)

`crates/core/src/{lib,types,config,error,hash}.rs`. 주요 공개 항목:

```rust
// types
pub type Id = String;
pub struct BBox { pub x1: f32, pub y1: f32, pub x2: f32, pub y2: f32 } // new/from_xywh/width/height/center/area/clamp/pad/intersects/union/is_empty
pub enum RegionClass { Speech, Narration, Sfx, Other } // as_str(), FromStr
pub enum PageStatus { Pending, OcrDone, Translated, Rendered, Failed } // as_str(), FromStr
pub enum JobStatus { Queued, Running, Done, Failed, Cancelled } // as_str(), FromStr
pub struct RegionStyle { pub bold: Option<bool>, pub color: Option<String>, pub extra: serde_json::Map<String, Value> }
pub struct Region { pub id, pub page_id, pub idx: i32, pub bbox: BBox, pub class: RegionClass, pub jp: Option<String>, pub ko: Option<String>, pub font_size: Option<f32>, pub style: RegionStyle, pub confidence: Option<f32> }
pub struct Page { pub id, pub book_id, pub idx: i32, pub image_path: String, pub width: u32, pub height: u32, pub status: PageStatus, pub error: Option<String>, pub translated_path: Option<String>, pub thumb_path: Option<String>, pub updated_at: i64 }
pub struct PageDetail { #[serde(flatten)] pub page: Page, pub regions: Vec<Region> }
pub struct Book { pub id, pub title: String, pub source_path: Option<String>, pub created_at: i64, pub page_count: usize, pub translated_count: usize, pub cover_page_id: Option<Id> }
pub struct BookDetail { #[serde(flatten)] pub book: Book, pub pages: Vec<Page> }
pub struct GlossaryEntry { pub id: i64, pub src: String, pub dst: String, pub scope: String, pub note: Option<String> }
pub struct Job { pub id, pub book_id, pub from_idx: i32, pub to_idx: i32, pub status: JobStatus, pub created_at: i64, pub total: usize, pub done: usize, pub failed: usize, pub current_page: Option<i32>, pub error: Option<String>, pub finished_at: Option<i64> }
pub struct Timings { pub decode_ms, detect_ms, ocr_ms, translate_ms, inpaint_ms, typeset_ms, total_ms: u64 }
// SSE 이벤트 (tag = "type")
pub enum JobEvent {
  JobStarted { job_id: String, total: usize },
  PageStarted { page: i32, page_id: String },
  PageOcr { page: i32, page_id: String, regions: usize, ms: u64 },
  PageTranslated { page: i32, page_id: String, regions: usize, cache_hit: bool, ms: u64 },
  PageRendered { page: i32, page_id: String, ms: u64 },
  PageFailed { page: i32, page_id: String, error: String },
  JobDone { job_id: String, done: usize, failed: usize, ms: u64 },
  JobCancelled { job_id: String },
  JobFailed { job_id: String, error: String },
}
// config
pub struct AppConfig { data_dir, models_dir, ollama_base_url, ollama_model, num_ctx, host, port, font_path, ui_dir, detector_conf, detector_nms, pipeline_window, ... }
impl AppConfig {
  pub fn from_env() -> Self;
  pub fn ensure_dirs(&self) -> Result<()>;
  pub fn db_path(&self) -> PathBuf;
  pub fn books_dir(&self) / cache_dir(&self) / exports_dir(&self) / outputs_dir(&self) -> PathBuf;
  pub fn detector_model_path(&self) -> PathBuf; // models_dir/comic-text-detector/comic-text-detector.onnx
  pub fn ocr_dir(&self) -> PathBuf;             // models_dir/manga-ocr
  pub fn lama_model_path(&self) -> PathBuf;     // models_dir/lama/lama-manga.onnx
}
// hash
pub fn sha256_hex(bytes: &[u8]) -> String;
pub fn sha256_hex_str(s: &str) -> String;
pub fn detect_cache_key(image_sha: &str) -> String;
pub fn ocr_cache_key(image_sha: &str, bbox: &BBox) -> String;
pub fn translation_cache_key(model, prompt_version, glossary_hash, context_hash, jp_joined) -> String;
pub fn render_cache_key(page_id, regions_version, style_version) -> String;
pub fn clean_bg_cache_key(image_sha: &str, mask_hash: &str) -> String;
pub fn now_unix() -> i64; pub fn new_id() -> String;
```

## 3. `translate-jap-llm` (Builder-LLM)

`Cargo.toml` 의존: `translate-jap-core`, `reqwest 0.13` (`json`), `tokio` (`sync` 등), `serde`, `serde_json`, `thiserror`, `tracing`, `aho-corasick`(용어집 매칭). dev: `tokio` full.

```rust
pub const PROMPT_VERSION: &str = "v1";

pub struct LlmConfig { pub base_url: String, pub model: String, pub num_ctx: u32 /*8192*/, pub temperature: f32 /*0.2*/, pub num_predict: u32 /*4096; translate_page는 max(cfg,4096)을 num_ctx로 상한*/ , pub timeout_secs: u64 /*180*/ }
impl Default for LlmConfig { ... } // env 미사용: 기본값 하드코딩 (AppConfig 값으로 덮어씀)
pub struct OllamaClient { /* Clone 가능 */ }
impl OllamaClient {
  pub fn new(base_url: impl Into<String>, model: impl Into<String>) -> Self;
  pub fn with_config(cfg: LlmConfig) -> Self;
  pub fn config(&self) -> &LlmConfig;
  pub fn model_name(&self) -> &str;
  /// GET /api/ps + /api/version. 실패해도 Err 대신 ok=false 로 반환(헬스 표시용).
  pub async fn health(&self) -> LlmHealth;
  /// 콜드 로드 방지용 1토큰 요청 (think:false, keep_alive:-1, num_ctx 고정).
  pub async fn warmup(&self) -> Result<(), LlmError>;
  /// 공통 chat 호출. stream:false, think:false, keep_alive:-1, options.num_ctx 고정. format 은 JSON schema Value 또는 None.
  pub async fn chat(&self, messages: &[ChatMessage], format: Option<serde_json::Value>, opts: &ChatOptions) -> Result<ChatResult, LlmError>;
}

pub struct ChatMessage { pub role: String, pub content: String } // system/user/assistant 생성자
pub struct ChatOptions { pub temperature: f32, pub num_predict: u32 } // Default: 0.2 / 4096
pub struct ChatResult { pub content: String, pub prompt_eval_count: Option<u64>, pub eval_count: Option<u64>, pub total_duration_ns: Option<u64>, pub load_duration_ns: Option<u64>, pub prompt_eval_duration_ns: Option<u64>, pub eval_duration_ns: Option<u64> }

pub struct LlmHealth { pub ok: bool, pub error: Option<String>, pub base_url: String, pub model: String, pub ollama_version: Option<String>, pub model_loaded: bool, pub processor: Option<String>, pub size_vram: Option<u64>, pub size_total: Option<u64>, pub context_length: Option<u32> }

pub struct GlossaryItem { pub src: String, pub dst: String }
pub struct RegionInput { pub id: i64 /*= region.idx*/, pub jp: String, pub class: String /*speech|narration|sfx|other*/ }
pub struct PageInput { pub regions: Vec<RegionInput>, pub glossary: Vec<GlossaryItem>, pub previous: Vec<String>, pub memory: Vec<MemoryItem> }
pub struct MemoryItem { pub src: String, pub dst: String }   // 번역 메모리: 이전에 번역된 (원문, 번역) 참고쌍
pub struct Translation { pub id: i64, pub ko: String }
pub struct TranslateOutcome { pub translations: Vec<Translation>, pub attempts: u32, pub raw: String, pub usage: Option<ChatResult> }

/// 텍스트에서 glossary 항목 중 등장하는 것만 중복 없이 src 오름차순으로 반환 (Aho-Corasick 또는 동등).
pub fn match_glossary(glossary: &[GlossaryItem], texts: &[String]) -> Vec<GlossaryItem>;

/// 고정 시스템 프리픽스(역할/규칙/출력형식/few-shot 예시) — 페이지마다 바이트 단위로 동일해야 함.
pub fn system_prompt() -> &'static str;
/// 페이지 입력으로 메시지 구성: [system(고정), user(가변: 용어집/이전맥락/현재 대사 JSON 배열)].
pub fn build_messages(input: &PageInput) -> Vec<ChatMessage>;
pub fn translation_json_schema() -> serde_json::Value;
/// 번역 캐시 키(코어 hash::translation_cache_key 사용). model + PROMPT_VERSION(v2) + 시스템 프롬프트 해시 + 매칭 용어집 + regions(id/jp/class) 로 결정적. **직전 페이지 문맥(previous)과 번역 메모리(memory)는 프롬프트에는 포함되지만 캐시 키에서는 제외**(고정 빈 해시)해 웜 재실행/타이밍 변경에도 캐시가 흔들리지 않는다.

**번역 메모리**(`llm::select_memory`, `OllamaClient::embed`): 사용자 메시지에 `[용어집]` 다음, `[이전 페이지 맥락]` 앞에 `[참고 번역]\n- 원문 => 번역` 줄로 최대 `MEMORY_MAX_ITEMS`(8)쌍을 넣는다(빈 쌍은 생략, 시스템 프롬프트는 불변). 선택 규칙: ① 동일 원문(trim) 후보는 가장 최근 번역을 우선 선택 ② 임베딩 코사인 ≥0.82인 후보를 줄당 최대 2개(3자 미만 줄은 퍼지 제외) ③ 번역이 비었거나 가나가 있는 후보는 제외. `OllamaClient::embed(model, inputs)` 는 `POST /api/embed`, 입력 수와 벡터 수가 다르면 `EmptyContent`, 빈 입력은 요청 없음.
pub fn cache_key(model: &str, input: &PageInput) -> String;

pub enum ValidationIssue { InvalidJson(String), MissingId(i64), UnexpectedId(i64), DuplicateId(i64), EmptyTranslation(i64), JapaneseRemains { id: i64, text: String }, ChineseMix { id: i64, text: String }, TooLong { id: i64, len: usize }, RefusalOrExplanation { id: i64, text: String }, LatinRemains { id: i64, text: String }, NumberMismatch { id: i64, text: String }, GlossaryMismatch { id: i64, term: String } }
/// 응답(content)을 파싱/검증하여 Translation 목록 반환. 실패 시 모든 이슈 Vec.
pub fn validate_response(content: &str, expected_ids: &[i64]) -> Result<Vec<Translation>, Vec<ValidationIssue>>;

/// 페이지 번역: build_messages → chat(format=schema) → validate.
/// 실패 시 최대 2회 재시도(총 3회 시도, temperature 0.2→0.1→0.3): 첫 실패에서 유효한 id는 유지하고 **문제 id만 부분 재번역**(같은 시스템 프롬프트 + 대상 id/이전 문제/규칙, 응답은 요청 id만 병합, 요청 밖 id 무시)해 재검증한다. InvalidJson 등으로 유효 id가 없으면 기존 전체 페이지 교정 재시도로 폴백.
/// 3회 시도 후에도 남은 문제 id가 있으면 **id별 rescue 재번역**: 페이지·이전 문맥·용어집을 뺀 초소형 메시지(같은 고정 시스템 프롬프트 + 해당 id jp/class + 이전 거부 ko + 금지 지시/새 번역 요구)로 id당 최대 3회(temperature 0.5→0.7→0.9), 페이지당 총 12회 상한. 성공한 id는 병합하고, 모든 id가 유효할 때만 Ok 반환(부분 반환 없음). TranslateOutcome/Error의 attempts는 페이지 시도 수(1..=3)를 유지. `PROMPT_VERSION = "v3"`.
/// 페이지 출력 예산 num_predict = max(config, 4096), num_ctx(8192)로 상한.
/// 최종 실패 시 LlmError::Validation { attempts: 3, issues(남은 문제), raw } 반환. 성공 시 attempts(1~3), translations는 입력 id 순서 전체.
pub async fn translate_page(client: &OllamaClient, input: &PageInput) -> Result<TranslateOutcome, LlmError>;
```

**프롬프트/검증 요구사항**
- 시스템 프롬프트(한국어): 일본 만화 전문 번역가 역할, 자연스러운 한국어(말투/존댓말 유지, 의성어·효과음은 한국어 의성어로), 고유명사는 용어집 우선, **JSON 스키마만 출력(설명/코드펜스/서론 금지)**, id 개수/순서 유지, 번역문만 출력, 한자/중국어/일본어 가나 혼입 금지, 빈 문자열 금지. 고정 few-shot 예시 1개 포함.
- user 메시지: `[용어집]`(매칭된 것만, 없으면 섹션 생략), `[이전 페이지 맥락]`(있으면 마지막 대사 몇 줄), `[현재 페이지]` JSON 배열 `[{"id":0,"class":"speech","jp":"..."}]`. 마지막에 "위 항목을 id 그대로 한국어로 번역해 JSON으로만 응답하라."
- `format` = `{"type":"object","properties":{"translations":{"type":"array","items":{"type":"object","properties":{"id":{"type":"integer"},"ko":{"type":"string"}},"required":["id","ko"],"additionalProperties":false}}},"required":["translations"],"additionalProperties":false}`.
- 검증:
  - JSON 파싱: 앞뒤 공백/코드펜스(```json ... ```) 및 모델이 설명 문장을 섞은 응답에서도 균형 잡힌 JSON 객체를 추출해 파싱한다(문자열/이스케이프 인식; `translations` 배열을 가진 객체 우선). JSON 객체가 전혀 없거나 스키마 불일치면 InvalidJson.
  - id 집합이 expected_ids 와 정확히 일치(누락/중복/추가 금지), 순서는 무관하나 반환은 expected_ids 순으로 정렬.
  - `ko` 비어있지 않고, 앞뒤 공백 제거. 음성 가나(히라가나 U+3041~3096, 가타카나 U+30A1~30FA, U+31F0~31FF, 반각 U+FF66~FF9D) 포함 시 JapaneseRemains. 일본어 블록 기호(`・` U+30FB, `ー` U+30FC, `♪`, `♡`, `…` 등 비음성 기호)는 오탐으로 보지 않는다.
  - 재시도 교정 메시지에는 문제가 된 id/문제 문자·부분과 이슈별 구체 지시(가나→한국어 발음/의성어, 한자→한글만, JSON 객체 하나)를 포함한다.
  - 한자(CJK Unified Ideographs)가 **1자 이상** 포함되면 ChineseMix. (한국어 한자어/중국어 표기 금지; 긴 문장 속 한자 단어도 거부)
  - ASCII 라틴 알파벳 단어(구두점/하이픈으로 분리된 연속 run)가 **4자 이상**이면 LatinRemains. (2~3자 `OK`, `TV`, `A1`(1자), 숫자/기호/한글은 허용; `exposed`, `kadar`, `together` 등 거부)
  - 검증 전 `normalize_ko_text`: 일본식 중점 `・` 2개 이상→`…`, 1개→`·`; 한글 인접 장음 `ー` 제거; 소형 가나(`っ/ッ/ぁぃぅぇぉゃゅょゎ/ァィゥェォャュョヮヵヶ`) 제거 및 연속 공백 정리(일반/반각 가나는 계속 거부); 멱등.
  - `NumberMismatch`: jp의 숫자 시퀀스(ASCII/전각→ASCII)가 ko에 같은 시퀀스 또는 **0~99 값의 한국어 수사**(고유어 하나/한/둘/두/셋/세/열/스물…·한자어 일/이/삼…/십이 등 값 일치)로 보존되면 통과. 값 불일치·숫자 누락·100 이상 수사 치환은 거부.
  - `GarbledText`: 바이트 폴백 토큰(`<0x` + 16진 2자리 + `>`) 또는 한글 호환 자모(U+3131..U+318E) 중 `ㅋ ㅎ ㅠ ㅜ ㅡ`가 아닌 것이 있으면 거부(예: `っ`가 `ㅆ`로 깨진 출력, `암<0xED><0x87><0x98>지`). 교정 메시지는 '깨진 문자'로 안내.
  - 전송 재시도(페이지 시도 수에 포함하지 않음): Ollama HTTP 500 `token repeat limit` → 온도 +0.3씩(상한 1.0) 최대 2회, 연결 거부/끊김(`reqwest` connect/request 오류, 타임아웃 제외) → `retry_delay`(기본 5초) 후 같은 온도로 최대 2회. 그 밖의 오류는 즉시 전달.
  - `GlossaryMismatch`: 매칭된 `PageInput.glossary`의 원문 src가 jp에 있는데 dst가 ko에 없으면 거부. `PROMPT_VERSION = "v4"`.
  - 길이: `ko.chars().count() > max(80, jp_chars * 6)` 이면 TooLong.
  - `번역:`/`Translation:`/`설명:` 등으로 시작하거나 `\n` 포함 설명조 문장이면 RefusalOrExplanation.
- 한국어 번역문에 원문 일본어를 그대로 남기지 말 것. SFX class는 자연스러운 한국어 의성어로.
- 단위 테스트(모델 없이): 스키마 유효성, 프롬프트 결정성(system_prompt 바이트 동일, build_messages에 타임스탬프 없음), match_glossary, validate_response 정상/누락/중복/가나/한자/과다길이/코드펜스 케이스, cache_key 결정성.
- `#[ignore]` 라이브 테스트 1개: 실제 Ollama로 짧은 2~3개 대사 번역 (`cargo test -p translate-jap-llm -- --ignored --nocapture`). 실행에 성공하면 결과를 보고에 포함(실패해도 구현 자체 완료는 가능하나 원인 기록).

## 4. `translate-jap-ml` (Builder-ML)

`Cargo.toml` 의존: `translate-jap-core`, `ort = "=2.0.0-rc.15"` (기본 features; `ndarray` feature 포함), `ndarray`, `image 0.25` (webp 디코드 등), `thiserror`, `tracing`. dev: `anyhow`.
참고: `.refs/koharu-models/src/*.rs` (로컬 참고용). 모델 상세는 [`../reference/MODELS.md`](../reference/MODELS.md).

```rust
#[derive(Debug, thiserror::Error)]
pub enum MlError { ... } // Io, Ort(#[from] ort::Error), Image, InvalidModel(String), etc.
pub type Result<T> = std::result::Result<T, MlError>;

pub struct ModelPaths { pub detector: PathBuf, pub ocr_dir: PathBuf, pub lama: PathBuf }
impl ModelPaths {
  pub fn from_models_dir(models_dir: &Path) -> Self;
  /// 없는 파일 목록 반환 (빈 vec = 준비 완료).
  pub fn missing(&self) -> Vec<PathBuf>;
}

#[derive(Debug, Clone)]
pub struct DetectedRegion { pub bbox: BBox, pub confidence: f32, pub class: RegionClass }
#[derive(Debug, Clone)]
pub struct DetectionOutput { pub regions: Vec<DetectedRegion>, pub mask: GrayImage /*원본 크기, 255=텍스트*/ }

pub struct Detector { ... }
impl Detector {
  pub fn load(model_path: &Path) -> Result<Self>;
  /// 원본 RGB 이미지를 1024x1024(CatmullRom)로 리사이즈 후 추론. conf/nms 적용, 클래스별 NMS.
  /// blk: text(class 0) → RegionClass::Speech, title(class 1) → RegionClass::Narration 로 매핑(효과음/제목 포함).
  /// seg → 원본 크기 GrayImage 마스크.
  pub fn detect(&self, image: &RgbImage, conf_threshold: f32, nms_threshold: f32) -> Result<DetectionOutput>;
}

#[derive(Debug, Clone)]
pub struct TextRegion { pub bbox: BBox, pub class: RegionClass, pub confidence: f32 }
/// 같은 말풍선의 여러 줄 병합(근접/정렬된 박스 union) + 일본어 만화 읽기 순서(상→하, 우→좌) 정렬.
/// 너무 작은 노이즈 박스(예: 12px 미만 변)는 제거. 반환 순서가 페이지 읽기 순서.
pub fn group_and_order(regions: Vec<DetectedRegion>, width: u32, height: u32) -> Vec<TextRegion>;
/// Detector가 세로로 적층된 말풍선을 한 tall strip(height > width*2 && height>=200)으로 모은 경우,
/// bbox 내부 마스크의 y-row 투영에서 빈 행 구간(>= max(24, width*0.12))을 분할 경계로 사용해 별도 텍스트 블록으로 나눈다(16px 미만 조각·마스크 없는 tall 박스는 드롭, 결과는 만화 읽기 순서).
/// 분할된 각 밴드의 bbox x는 그 밴드의 마스크가 점유한 x 열(min..max, 최소 폭 1px)로 타이트하게 조정된다.
pub fn split_tall_regions(regions: Vec<TextRegion>, mask: &GrayImage) -> Vec<TextRegion>;

pub struct MangaOcr { ... } // Send + Sync. 내부 decoder 세션 풀(기본 4개, env TRANSLATE_JAP_OCR_POOL 로 조정 가능)로 병렬 recognize 지원.
impl MangaOcr {
  pub fn load(ocr_dir: &Path) -> Result<Self>; // encoder_model.onnx, decoder_model.onnx, vocab.txt
  /// 크롭 RGB → grayscale→RGB→224x224(Lanczos3)→[-1,1] 정규화 → encoder → greedy decoder(최대 200 step) → 문자열.
  pub fn recognize(&self, crop: &RgbImage) -> Result<String>;
}

pub struct Lama { ... } // Send + Sync (Mutex<Session>)
impl Lama {
  pub fn load(model_path: &Path) -> Result<Self>;
  /// 기본 모드 `coarse`: 페이지+마스크를 512x512(비율 유지 letterbox + reflect pad)로 다운스케일해 LaMa 1회 추론 후 원본 크기로 업샘플, 원본 마스크 픽셀만 합성(비마스크 픽셀 완전 보존).
  /// 적응형 보정: 8-connected 마스크 컴포넌트별 3px 경계 링(원본) 대비 coarse 채움 이상 점수를 계산해 **가장 이상한 컴포넌트 1개만** windowed 경로로 재추론·마스크 영역 합성(near-white lum>235 vs dark boundary lum<145 & RGB dist>100 또는 std diff>80 & boundary lum<210; 512px 이하/경계 없는 컴포넌트 생략). `TRANSLATE_JAP_LAMA_MODE=windowed` 유지.
  /// `TRANSLATE_JAP_LAMA_MODE=windowed` 지정 시 기존 512 타일/128 overlap + 마스크 클러스터 타깃 창/raised-cosine 블렌딩 경로를 사용한다.
  /// LaMa 전용 EP 오버라이드 `TRANSLATE_JAP_LAMA_EP`(미설정 시 `TRANSLATE_JAP_ML_EP` 폴백, 기본 CPU). Detector/OCR 기본 CPU 정책 불변.
  pub fn inpaint(&self, image: &RgbImage, mask: &GrayImage) -> Result<RgbImage>;
}

/// 재사용 헬퍼: 마스크 팽창(radius 픽셀, 예: 2~3) — 인페인팅 품질용.
pub fn dilate_mask(mask: &GrayImage, radius: u32) -> GrayImage;
```

**검증 요구사항 (필수)**
- `cargo test -p translate-jap-ml` (단위 테스트: `group_and_order` 합성 박스 병합/정렬 — 세로 텍스트 인접 열은 병합 금지, 가로 텍스트 조각만 가로 병합, 고 IoU cross-class 중복 제거 —, `split_tall_regions` tall strip 마스크 y-공백 분할/짧은 공백·가로·짧은 박스 미분할/읽기 순서, `dilate_mask`, `ModelPaths::missing`, NMS/후처리 순수 함수, LaMa coarse/windowed 창/마스크 매핑, EP 선택).
- 성능: LaMa coarse 1회 추론으로 페이지당 ~1.1초(기준선 40~84초). 품질 비교용 고해상도 경로는 `TRANSLATE_JAP_LAMA_MODE=windowed`로 선택 가능.
- 실제 모델 E2E 예제 `examples/probe.rs`: 인자로 이미지 경로(기본 `$HOME/Downloads/山姫の実 好美 第3話/01.webp`)와 `--models-dir data/models` 를 받아
  1) Detector → 원 박스 수, group_and_order 결과 수/좌표, 마스크 저장(`data/debug/detect-mask.png`),
  2) 각 region 크롭 저장(`data/debug/region-XX.png`) + MangaOcr 결과 JSON(`data/debug/ocr.json`),
  3) LaMa 인페인팅 결과(`data/debug/clean.png`) 저장, 단계별 ms 출력.
  실행: `cargo run -p translate-jap-ml --release --example probe` (릴리스 권장; 디버그도 동작해야 함). 결과를 보고에 요약.
- `Detector`, `MangaOcr`, `Lama` 는 `Send + Sync` 임을 컴파일 타임에 확인(`fn assert_send_sync<T: Send + Sync>() {}` 테스트).
- ort 빌드가 CoreML feature 없이 CPU로 동작하면 충분(계획의 CoreML은 선택 최적화; 시간 남으면 feature로 시도하되 기본 빌드 안정성 우선).

## 5. `translate-jap-render` (Builder-Render)

`Cargo.toml` 의존: `translate-jap-core`, `image 0.25` (webp lossless encode/decode), `cosmic-text = "0.19.0"` (`swash` feature는 default), `thiserror`, `tracing`, `zip = "9.9.0"`, `serde`, `serde_json`.
참고: `.refs/cosmic-text/src/buffer.rs` (`Buffer::draw(&mut font_system, &mut swash_cache, color, callback)` 또는 `SwashCache::get_image`+`LayoutGlyph::physical`), `.refs/image/src/codecs/webp/encoder.rs` (lossless 전용).

```rust
#[derive(Debug, thiserror::Error)]
pub enum RenderError { ... }
pub type Result<T> = std::result::Result<T, RenderError>;

#[derive(Debug, Clone)]
pub struct RenderRegion { pub bbox: BBox, pub ko: String, pub class: RegionClass, pub font_size: Option<f32>, pub bold: Option<bool> }
#[derive(Debug, Clone)]
pub struct RenderOptions { pub font_path: PathBuf, pub font_family: String /*"Noto Sans KR"*/, pub default_font_size: f32 /*40.0*/, pub min_font_size: f32 /*10.0; hard floor*/, pub readable_min_font_size: f32 /*13.0; 선호 가독성 하한*/, pub small_readable_min_font_size: f32 /*18.0*/, pub small_readable_page_height_ratio: f32 /*0.008*/, pub small_readable_min_bound: f32 /*20.0*/, pub small_readable_max_bound: f32 /*32.0*/, pub small_expand_max_px: f32 /*32.0*/, pub max_font_size: f32 /*72.0*/, pub line_height_scale: f32 /*1.15*/, pub padding: f32 /*4.0*/, pub color: [u8; 3] /*[20,20,20]*/, pub background_override: Option<[u8; 3]> /*None*/ }
impl Default for RenderOptions { ... font_path: "assets/fonts/NotoSansKR-Variable.ttf" ... }

/// background(인페인팅된 배경) 위에 regions 의 ko 를 bbox 안에 자동 맞춤 조판하여 합성한 새 이미지 반환.
/// - 가로쓰기, 단어/글리프 단위 줄바꿈(공백 우선, 긴 단어는 글리프 분할), 가운데 정렬, 세로 가운데 정렬.
/// - font_size 지정 시 그 크기(그래도 bbox 넘치면 줄여서 맞춤), 없으면 bbox 에 맞는 최대 크기를 이진탐색(default_font_size 상한, min_font_size 하한; 최소 크기에서도 넘치면 min 으로 두고 잘라 그리기).
/// - 레이아웃(`layout.rs`): bbox를 페이지 안으로 클램프하고, 작은 영역은 `clean_bg`의 밝은(각 채널 ≥240) 연속 영역만 이웃/페이지/성장 cap 안에서 확장한다. 소형 말풍선 하한은 `clamp(max(18, page_h×0.008), 20, 32)` 우선, 불가피하면 `min_font_size`(10)까지 축소. 측정 높이/폭은 실제 드로잉 잉크와 일치하며 결과는 페이지/허용 영역 밖으로 나가지 않는다. class==Sfx 동일. `bold=None`은 auto(짧은 숫자/기호 전용 라벨 bold).
/// - 폰트 파일 로드 실패 시 RenderError::Font.
pub fn render_page(background: &RgbImage, regions: &[RenderRegion], opts: &RenderOptions) -> Result<RgbImage>;

/// 긴 변 max_edge 로 비율 유지 축소(확대 안 함).
pub fn thumbnail(image: &RgbImage, max_edge: u32) -> RgbImage;
/// image 0.25 WebPEncoder::new_lossless 기반.
pub fn encode_webp(image: &RgbImage) -> Result<Vec<u8>>;
pub fn encode_png(image: &RgbImage) -> Result<Vec<u8>>;
/// zip(Stored 또는 Deflated) CBZ 생성. entries: (파일명, 바이트).
pub fn export_cbz(entries: &[(String, Vec<u8>)], out_path: &Path) -> Result<()>;

// 번역 문서(텍스트 산출물)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionDocument { pub idx: i32, pub class: String, pub jp: String, pub ko: String }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageDocument { pub page_idx: i32, pub page_number: i32 /*idx+1*/, pub original_file: Option<String>, pub translated_file: Option<String>, pub regions: Vec<RegionDocument> }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslationDocument { pub title: String, pub generated_at: i64, pub source: Option<String>, pub pages: Vec<PageDocument> }
/// 페이지별 원문/번역 대사 마크다운 문서.
pub fn document_to_markdown(doc: &TranslationDocument) -> String;
/// 자체 완결 HTML(인라인 CSS, 번역 이미지가 있으면 <img src="{translated_file}"> 상대경로, 페이지별 원문/번역 표). HTML escape 필수.
pub fn document_to_html(doc: &TranslationDocument) -> String;
```

- 단위 테스트: `render_page` 로 빈 흰 배경 + 긴 한국어 문장 영역을 그려 저장(`target/test-render.png` 또는 temp) 후 결과 크기/비어있지 않음 확인, `thumbnail` 비율, `encode_webp` 매직 바이트, `export_cbz` zip 재열기, 문서 md/html escape 및 페이지 번호(1-based) 확인.
- 실제 렌더 품질: `examples/render_sample.rs` 로 폰트가 실제 글리프를 그리는지(검은 픽셀 존재) 확인하고 결과 PNG를 `data/debug/render-sample.png` 에 저장.

## 6. `translate-jap-server` (Builder-Server) — bin `translate-jap`

`Cargo.toml` 의존: core/llm/ml/render(path), `axum 0.8` (`multipart`, `macros`, `tokio`, `http1`, `ws` 불필요), `tower-http 0.7` (`fs`, `cors`, `trace`, `compression-full`), `tokio` (`full`), `tokio-util` (`CancellationToken`), `futures`, `reqwest` (multipart/stream, ingest용 zip 다운로드 없음), `serde`, `serde_json`, `rusqlite 0.44` (`bundled`), `image 0.25`, `zip 9.9.0`, `uuid`, `clap 4` (`derive`), `tracing`, `tracing-subscriber` (`env-filter`), `thiserror`, `anyhow`, `mime_guess` or 수동 content-type, `chrono` 불필요.
모듈 구성(권장): `lib.rs`(pub mod), `store.rs`, `ingest.rs`, `pipeline.rs`, `jobs.rs`, `api.rs`, `main.rs`.

### 6.1 SQLite 스키마 (`store.rs`, 시작 시 `PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;` + CREATE IF NOT EXISTS)

```sql
books(id TEXT PRIMARY KEY, title TEXT NOT NULL, source_path TEXT, created_at INTEGER NOT NULL);
pages(id TEXT PRIMARY KEY, book_id TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE, idx INTEGER NOT NULL, image_path TEXT NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL, status TEXT NOT NULL DEFAULT 'pending', error TEXT, translated_path TEXT, thumb_path TEXT, updated_at INTEGER NOT NULL, UNIQUE(book_id, idx));
regions(id TEXT PRIMARY KEY, page_id TEXT NOT NULL REFERENCES pages(id) ON DELETE CASCADE, idx INTEGER NOT NULL, x1 REAL NOT NULL, y1 REAL NOT NULL, x2 REAL NOT NULL, y2 REAL NOT NULL, class TEXT NOT NULL DEFAULT 'speech', jp TEXT, ko TEXT, font_size REAL, style_json TEXT, confidence REAL, UNIQUE(page_id, idx));
glossary(id INTEGER PRIMARY KEY AUTOINCREMENT, src TEXT NOT NULL, dst TEXT NOT NULL, scope TEXT NOT NULL DEFAULT 'global', note TEXT);
jobs(id TEXT PRIMARY KEY, book_id TEXT NOT NULL, from_idx INTEGER NOT NULL, to_idx INTEGER NOT NULL, status TEXT NOT NULL, created_at INTEGER NOT NULL, total INTEGER NOT NULL DEFAULT 0, done INTEGER NOT NULL DEFAULT 0, failed INTEGER NOT NULL DEFAULT 0, current_page INTEGER, error TEXT, finished_at INTEGER);
cache(k TEXT PRIMARY KEY, v TEXT NOT NULL, created_at INTEGER NOT NULL);
```

`Store` 는 `Arc<Mutex<rusqlite::Connection>>` 또는 `spawn_blocking` 래퍼. `Store::open(db_path) -> Result<Store>`, Clone 가능. 주요 메서드: `create_book`, `list_books`, `get_book`, `get_book_detail`, `insert_page`, `get_page`, `get_page_detail`, `list_pages`, `update_page_status`, `upsert_regions(page_id, &[NewRegion]) -> Vec<Region>` (idx 기준 upsert, 기존 id/ko 유지 가능), `update_region(id, patch)`, `get_region`, `list_glossary(scope)` / `add_glossary` / `delete_glossary`, `cache_get` / `cache_put` / `cache_delete_prefix`, `create_job` / `update_job` / `get_job`. (정확한 시그니처는 구현자 재량이나 HTTP/CLI 동작을 모두 지원해야 함.)

### 6.2 Ingest (`ingest.rs`)

- 입력: (a) 로컬 경로(이미지 파일 1개 / 이미지 폴더 / zip·cbz) (b) HTTP multipart 업로드(파일 1개 zip 또는 여러 이미지) — 업로드 파일은 temp 저장 후 동일 로직.
- 지원 이미지 확장자: `jpg jpeg png webp avif bmp gif tif tiff` (대소문자 무시). zip 내부는 디렉터리 구조 평탄화, 확장자 필터, 파일명 자연 정렬(numeric-aware: 2 < 10), `__MACOSX/`, `.` 숨김 제외.
- 각 이미지를 `data/books/{book_id}/pages/{idx:03}.{ext}` 로 **원본 바이트 그대로** 복사. `image::load_from_memory` 로 width/height 만 읽음(실패 페이지는 스킵하고 경고).
- 책 제목: 인자 우선, 없으면 zip/폴더 이름. `books.source_path` 에 원본 경로.
- 반환: 생성된 `Book` (페이지 0개면 에러).

### 6.3 페이지 파이프라인 (`pipeline.rs`)

`PageEngine` (Clone, `Arc` 내부): `load(config) -> Result<Self>` 에서 Detector/MangaOcr/Lama/OllamaClient/Store 준비. `process_page(&self, page_id: &str, opts: &PageOptions, cancel: &CancellationToken) -> Result<PageOutcome, PipelineError>`.

`PageOptions { force: bool /*번역/렌더 캐시 무시*/, skip_inpaint: bool }`.
`PageOutcome { page_id, regions, timings, cache_hit_translate: bool, failed_regions?: }`.

단계(실패 시 해당 페이지 `status='failed'`, `error=...` 저장 후 Err 반환; 배치 루프는 계속):
1. **Decode**: DB page + book 로드, 원본 파일 읽기/디코드(RGB). `decode_ms`.
2. **Detect**: `detect_cache_key(image_sha)` 로 cache 테이블 확인 → 있으면 regions JSON + 마스크 파일(`data/cache/masks/{sha}.png`) 재사용. 없으면 `Detector::detect(conf=config.detector_conf, nms=config.detector_nms)` → `group_and_order` → 캐시 저장. 마스크는 `dilate_mask(mask, 2)` 결과를 `data/cache/masks/{image_sha}.png` 로 저장. 캐시 로드/신규 검출 공통으로 `split_tall_regions(regions, &mask)` → `filter_regions_by_mask` 후 OCR/upsert에 사용한다. detect 캐시 키/포맷 유지. 인페인트 스코프 패딩 2px, render cache revision `render-fit-v3-original-preserve`. `detect_ms`.
3. **Regions upsert**: `NewRegion { idx, bbox, class, confidence }` 로 DB upsert. 기존 region id 유지 필요(편집 보존). `idx` 재할당(0..n-1).
4. **OCR**: 각 region bbox 를 `bbox.pad(4.0, w, h)` 후 정수 크롭(경계 clamp). 캐시 키 `ocr_cache_key(image_sha, &bbox)` → 있으면 jp 재사용, 없으면 `MangaOcr::recognize` → 캐시(캐시에는 원문 저장). 모든 OCR 텍스트는 사용 전에 `normalize_ocr_text`로 정규화한다: 제로폭 문자 제거/트림, `ー` 연속 5개 이상→2개, `.` 연속 7개 이상→6개, `・`/`…` 연속 4개 이상→3개(그 외는 보존). 정규화 후 `needs_translation`(가나·한자·라틴 문자 1자 이상)이 false인 영역(숫자/기호만: `33`, `♪`, `…` 등)은 `jp=None`(기존 stale `ko`도 제거)으로 두어 번역·렌더·마스크 스코프에서 제외하고 원본 픽셀을 유지한다. OCR은 region 병렬 처리(`spawn_blocking` + `rayon`/thread pool, `MangaOcr` 내부 풀 활용). `ocr_ms`. 페이지 status `ocr_done`, `page.ocr` 이벤트(배치 실행 중이면).
5. **Translate**: 번역 대상 regions (jp 비어있지 않은 것) → `PageInput { regions: [{id: region.idx, jp, class}], glossary: match_glossary(global+book scope, texts), previous: 이전 페이지(idx-1) regions 의 ko 마지막 최대 4줄(렌더된 텍스트만), memory: 번역 캐시 미스일 때만 `build_memory`(같은 책의 다른 페이지에서 jp/ko가 모두 있는 regions를 후보로, 임베딩은 KV 캐시 `embed:{model}:{sha256(jp)}` 에 저장, 임베딩 실패 시 정확 일치만, `TRANSLATE_JAP_TM=0` 이면 비움) }`. `llm::cache_key(model, &input)`(previous 제외) → cache hit && !force 이면 사용. 아니면 `translate_page(&ollama, &input)` → cache 저장. 결과 ko 를 region.idx 로 매핑해 DB 저장(저장 ko는 `normalize_ko_text` 적용). **`ko`가 정규화 비교로 `jp`와 동일하면 렌더 제외하고 clean_bg에 원본 bbox 픽셀을 복원**한다. `translate_ms`. `cache_hit` bool. `page.translated` 이벤트.
6. **Inpaint (번역과 중첩 실행)**: 검출 영역 중 detector 마스크 픽셀이 bbox 안에 0개인 영역은 OCR/번역 전에 제거한다. 인페인트 마스크는 번역 대상(jp 비공백) 영역 bbox를 6px pad로 확장한 부분만 보존하도록 스코프하며(원본 detect 마스크 파일은 유지), `clean_bg_cache_key(image_sha, scoped_mask_sha)` 로 `data/cache/clean/{key}.png` 확인. 스코프 결과가 빈 마스크면 LaMa/흰색 폴백과 캐시 저장을 생략하고 원본 유지. 없으면 `Lama::inpaint(&img, &scoped_mask)` (spawn_blocking) → 저장. PNG 인코딩/파일 쓰기 등 블로킹 I/O는 spawn_blocking으로 오프로드한다. 실패 시 fallback: 원본의 마스크 영역을 흰색(255)으로 채운 이미지로 계속 진행(경고 로그). `inpaint_ms`. 5(Translate)와 6(Inpaint)은 OCR/영역 upsert 이후 **동시에 실행**하며 페이지 상태 전이(`translated`→`rendered`)와 이벤트 순서는 유지한다. `timings.translate_ms`/`inpaint_ms`는 각 단계의 개별 실제 작업 시간, `total_ms`는 벽시계 총합.
7. **Typeset**: `RenderRegion` 목록 (ko 비어있지 않은 regions) → `render_page(&clean_bg, &regions, &RenderOptions{font_path: config.font_path, ..Default})`. 결과를 `encode_webp` → `books/{book_id}/translated/{idx:03}.webp`, `thumbnail(…,1280)` → `thumbs/{idx:03}.webp` 저장. DB page `status=rendered`, translated_path, thumb_path, error=NULL. render cache key 를 cache 테이블에 저장. `page.rendered` 이벤트. `typeset_ms`(렌더+저장). 총 `total_ms` 로그(info!).
- **완료 페이지 fast path**: `!force`이고 page status=Rendered, 원본·translated·thumb 파일이 실제 존재하며 `render_cache_key_for(page.id, regions, font_path)`의 캐시 값이 `translated_path`와 일치하면 `process_page_work`는 decode/detect/OCR/translate/inpaint/typeset을 수행하지 않고 DB regions와 `cache_hit_translate=true`로 즉시 성공한다(이벤트: PageOcr/PageTranslated(cache_hit=true)/PageRendered를 ms~0로 방출). `force=true`, 편집으로 캐시 키 불일치, 파일 누락, status가 Rendered가 아닌 실패/미완료 페이지는 기존 정상 경로로 처리한다.
- **CLI 단일 페이지/배치와 API 작업은 동일한 `PageEngine`/`process_page` 를 사용**한다.
- **실패 페이지 출력 폴백**: CLI 산출물은 `translated_path`가 없거나 파일이 없는 실패 페이지에 대해 원본 이미지를 WebP로 인코딩해 `{out}/pages/{idx+1:03}.webp`로 포함하고 CBZ/번역 문서에도 포함한다(페이지 수/순서 보존). DB `status='failed'`/`error`, `summary.failed`, exit code 2 계약은 변경하지 않는다.
- **배치 함수** `translate_book(engine, book_id, from_idx, to_idx, opts, cancel, events: Option<EventSink>) -> Result<BatchSummary>`:
  - 대상 페이지를 idx 범위로 필터. `futures::stream::iter(...).map(...).buffered(config.pipeline_window /*2*/)` 로 페이지 N+1 준비(Detect/OCR)가 N의 LLM 대기와 겹치게 한다. LLM 호출은 별도 `Arc<tokio::sync::Semaphore>` (permits=1)로 감싸 **동시 in-flight 1** 보장(별도 함수 `translate_with_semaphore` 또는 PageEngine 내부 semaphore). `CancellationToken` 취소 시 남은 페이지 중단(현재 페이지 포함 가능).
  - 각 페이지 성공/실패마다 `JobEvent` emit(EventSink = `tokio::sync::broadcast::Sender<JobEvent>` 등), DB job 진행률(done/failed/current_page) 갱신.
  - `BatchSummary { total, done, failed, cancelled, timings: Vec<PageTimings> }`.

### 6.4 Jobs (`jobs.rs`)

- `JobManager`: `start_translate(book_id, from_idx, to_idx, force) -> Job`, `subscribe(job_id) -> impl Stream<Item = JobEvent>` (broadcast 채널; 이미 종료된 job 이면 terminal 이벤트 1개 후 종료), `cancel(job_id)`, `get(job_id)`(DB+메모리), `shutdown` 등. job 실행은 `tokio::spawn` + `CancellationToken`, 종료 시 DB Job 갱신(`Done`/`Failed`/`Cancelled`), `JobDone`/`JobFailed`/`JobCancelled` 이벤트 발행.
- `POST /api/books/:id/translate` body `{ "from"?: i32, "to"?: i32, "force"?: bool }` — 생략 시 전체(0..page_count-1). 범위 보정. 응답 `{ "job_id": "..." }`. 동시에 여러 job 요청 가능하지만 LLM semaphore(1) 는 공유(전역 `Arc<Semaphore>`).

### 6.5 REST API (`api.rs`) — Axum 0.8

| 메서드 | 경로 | 동작 |
|---|---|---|
| GET | `/api/health` | `{ status:"ok", ollama: LlmHealth, models: { detector: bool, ocr: bool, lama: bool }, data_dir, version }` |
| POST | `/api/books` | JSON `{ "path": "...", "title"?: "..." }` 또는 multipart(`file` 1개=zip/이미지, `files` 다수 이미지, `title`) → `Book` JSON (201) |
| GET | `/api/books` | `[Book]` (page_count, translated_count, cover_page_id 포함) |
| GET | `/api/books/:id` | `BookDetail` (`Book` + `pages: [Page]`) |
| POST | `/api/books/:id/translate` | 위 6.4 → `{ "job_id" }` |
| GET | `/api/jobs/:id` | `Job` |
| GET | `/api/jobs/:id/events` | SSE (`text/event-stream`): 각 이벤트를 `event: <type>` + `data: <JobEvent JSON>` 로 전송. 종료 이벤트 후 스트림 종료. keep-alive 15s. 이미 종료된 job 이면 즉시 terminal 이벤트. |
| POST | `/api/jobs/:id/cancel` | `{ "ok": true }` |
| GET | `/api/pages/:id` | `PageDetail` (Page + regions) |
| PATCH | `/api/regions/:id` | body `{ "ko"?: string, "font_size"?: number|null, "bbox"?: [x1,y1,x2,y2], "style"?: RegionStyle }` → 수정된 `Region`. 해당 페이지 번역본/썸네일 파일 삭제, `translated_path=NULL`, `thumb_path=NULL`, `status='translated'`, render cache 삭제. |
| POST | `/api/pages/:id/rerender` | LLM 없이 인페인팅 캐시/배경 + 현재 ko 로 재조판 → `PageDetail` (status rendered) |
| POST | `/api/pages/:id/retranslate` | body `{ "region_id"?: string, "force"?: bool }` — region_id 있으면 그 영역만, 없으면 페이지 전체를 번역(LLM 캐시 무시 여부 force) 후 재렌더 → `PageDetail` |
| GET | `/api/pages/:id/image/:kind` | kind=`original`(원본 바이트, content-type 확장자 기준) / `translated`(webp) / `thumb`(webp). 없으면 404. |
| GET | `/api/glossary` | `?scope=`(선택) → `[GlossaryEntry]` (scope 생략 시 전체) |
| POST | `/api/glossary` | body `{ "src", "dst", "scope"?: "global", "note"?: string }` → `GlossaryEntry` |
| DELETE | `/api/glossary/:id` | `{ "ok": true }` |
| POST | `/api/books/:id/export` | body `{ "format": "cbz" \| "markdown" \| "html" \| "json" }` → `{ "url": "/api/exports/<file>", "path": "<절대경로>" }` |
| GET | `/api/exports/*path` | `data/exports/` 하위 파일 서빙 |

- JSON 에러 응답: `{ "error": "..." }` + 적절한 상태코드(400/404/409/500). CORS 허용(개발 편의).
- 정적 UI: `config.ui_dir`(기본 `target/site`, 없으면 `crates/ui/dist`)을 `tower-http::services::ServeDir` + SPA fallback(`index.html`)으로 서빙. `/api/*` 는 별도 라우터. `ServeDir::not_found_service(ServeFile::new(index.html))`.
- 서버 시작 시 `AppConfig::from_env()`, `ensure_dirs`, `Store::open`, `PageEngine::load`, 모델 누락이면 명확한 에러 메시지와 함께 종료(단, `/api/health`용으로 model missing 표시는 가능해야 함). `--no-warmup` 이 아니면 백그라운드로 `ollama.warmup()` 실행(부팅 블로킹 금지).
- CLI `serve`: `--host`, `--port`, `--data-dir`, `--ui-dir`, `--no-warmup`, `--open`(macOS `open http://...`).

### 6.6 CLI (`main.rs`, clap derive)

```
translate-jap serve [--host 127.0.0.1] [--port 8787] [--data-dir ./data] [--ui-dir target/site] [--no-warmup] [--open]
translate-jap translate <INPUT> [--out <DIR>] [--title <TITLE>] [--from <N>] [--to <N>] [--force] [--json]
translate-jap health [--json]
translate-jap models [--json]      # 모델 경로/누락 여부/크기 출력
```

`translate` 동작:
1. `AppConfig::from_env()` (+ `--data-dir` 없음; env/기본값 사용). `ensure_dirs`.
2. `ingest_path(input, title)` 로 책 등록. **멱등 재사용**: `source_path`가 같고 저장된 페이지(bytes 해시·확장자·수)가 입력과 모두 일치하는 기존 book이 있으면 새 book을 만들지 않고 그 book을 반환한다(`store::list_books_by_source_path`). 내용/구성/경로가 다르면 새 book. `ingest_upload`는 기존처럼 새 book. `--force` 는 번역/렌더 캐시를 무시하고 같은 book에서 재계산한다.
3. `--from`/`--to` 는 **1-based 페이지 번호(포함)**, 생략 시 전체. 내부 idx = n-1 로 변환/클램프.
4. `PageEngine::load` → `translate_book` (진행 상황 stderr 로그/출력, `--json` 이면 마지막에 BatchSummary JSON 한 줄 stdout).
5. 결과 문서 생성: 번역된 페이지들의 `PageDocument`(regions: jp/ko/idx/class) + `TranslationDocument` → `translation.json`, `translation.md`, `translation.html`; 번역 이미지들을 `<out>/pages/{idx+1:03}.webp` 로 복사; `<out>/translated.cbz` (`document_to_*` + `export_cbz`). `--out` 생략 시 `data/outputs/{book_id}`.
6. stdout 요약(성공 페이지 수/실패/캐시 히트/총 소요/출력 경로). 실패 페이지 있으면 exit code 2, 치명적 에러는 1.
- `health`: `curl` 없이 클라이언트로 Ollama health + 모델 파일 존재 확인 출력. `models`: `ModelPaths::missing()` + 존재 시 크기.

### 6.7 Axum 0.8 주의사항 (Builder-Server)

- 경로 파라미터 문법은 `/:id` (axum 0.8은 `{id}` 문법! **`/api/books/{id}`** 형태 사용). `tower-http` 0.7 `ServeDir`.
- `axum::extract::Multipart` 는 `multipart` feature 필요. 상태는 `State<AppState>` (`#[derive(Clone)]`).
- SSE: `axum::response::sse::{Sse, Event, KeepAlive}` + `futures::stream::StreamExt` (`BroadcastStream` 또는 `async_stream` 없이 `futures::stream::unfold`/`filter_map`).
- `rusqlite::Connection` 은 `!Sync` → `Arc<Mutex<Connection>>` + `spawn_blocking` 또는 std Mutex 를 짧게 잡기. API 핸들러에서 lock 을 await 넘어 잡지 말 것.

## 7. `crates/ui` (Builder-UI) — Leptos 0.8.23 CSR + Trunk 0.22.2

> **디자인 룰 필수 준수**: [`../design/DESIGN_SYSTEM.md`](../design/DESIGN_SYSTEM.md) (Apple Inspired: Action Blue `#0066cc` 단일 액센트, 표면 교대, 그림자는 이미지에만, no gradients, 17px 본문, pill CTA, active scale(0.95)). `style.css` 는 반드시 DESIGN_SYSTEM 8장의 CSS 토큰 스타터로 시작하고 컴포넌트/화면별 매핑을 따른다. UI 리뷰어는 DESIGN_SYSTEM 7장 Do/Don't 체크리스트로 검증한다.
> `render::document_to_html` 내보내기 문서도 같은 토큰/타이포그래피를 간단히 적용한다(white/parchment 캔버스, 17px 본문, Action Blue 링크, utility card 18px radius + hairline, 그림자/그라디언트 없음).

- 별도 워크스페이스 크레이트(루트 `exclude = ["crates/ui"]`). `Cargo.toml`: `leptos = { version = "0.8.23", features = ["csr"] }`, `leptos_router = "0.8"`, `gloo-net = "0.6"` (`http`, `json`), `wasm-bindgen`, `js-sys`, `web-sys` (필요 features), `serde`, `serde_json`, `console_error_panic_hook`. `[lib] crate-type=["cdylib","rlib"]`. `Trunk.toml` 으로 `dist = "dist"`(또는 루트 `target/site`), `index.html`.
- 빌드: `trunk build --release` (cwd `crates/ui`) → `crates/ui/dist/index.html`, `.js`, `.wasm` 생성. 서버는 `--ui-dir crates/ui/dist` 또는 기본 `target/site`(없으면 `crates/ui/dist` fallback)을 서빙. **빌드 결과를 `target/site` 로도 복사**하거나 `Trunk.toml` 에서 `dist = "../../target/site"` 로 설정(권장: `dist = "../../target/site"`). `.gitignore` 에 `target/` 이미 포함.
- 화면(PLAN 7.1): 
  1. **라이브러리** `/`: 책 카드(제목, 표지=`/api/pages/{cover}/image/thumb`, 페이지 수, 진행률), 새 책 등록(경로 입력 + zip/이미지 파일 업로드 multipart, 제목), "전체 번역" 버튼(범위 from/to 입력, force 체크) → POST translate 후 진행 패널로 이동.
  2. **뷰어/편집** `/books/:id`: 좌측 페이지 썸네일 스트립, 중앙 큰 이미지(원본↔번역 토글 버튼 또는 비교 슬라이더), 편집 모드에서 원본 위에 영역 박스 절대 오버레이(클릭 시 우측 편집 패널에 선택 영역의 jp/ko/폰트크기, 저장→PATCH `/api/regions/:id`→POST `/api/pages/:id/rerender`, "이 영역만 재번역"→POST retranslate `{region_id}`), 페이지 "재렌더" 버튼, 책 "내보내기" 버튼(CBZ/HTML/Markdown/JSON → 다운로드 링크).
  3. **진행 패널**: 작업 상태(대기/진행/완료/실패 페이지 수, 현재 페이지, 취소 버튼), SSE `/api/jobs/{id}/events` 구독(`web_sys::EventSource` 또는 `gloo_net::http::Request`+`web_sys::EventSource`; 이벤트 타입별 리스너 등록; `page.rendered`/`page.failed`/`job.done` 수신 시 페이지 목록/이미지 URL 갱신, 완료 시 SSE 닫기), 실패 페이지 재시도(해당 페이지 재번역/재렌더).
  4. **용어집** `/glossary`: 목록/검색/추가(src,dst,scope,note)/삭제.
- API 타입은 `translate-jap-core` 타입과 JSON 형태 동일하게 로컬 `struct` 로 정의(서버와 JSON 필드명 일치: `snake_case`, PageStatus 문자열 "pending"|"ocr_done"|"translated"|"rendered"|"failed", JobEvent `type` 태그 값 "page.started" 등). 와펜 의존은 피한다(별도 크레이트에 core path 의존은 wasm에서 문제 없으나 단순화 위해 로컬 정의 허용).
- 스타일: 손으로 쓴 `style.css` (다크/라이트 무관, 깔끔한 카드+그리드). WASM에 무거운 이미지 처리 금지.
- 검증: `trunk build --release` 성공, `cargo check --target wasm32-unknown-unknown` 성공. 가능하면 `trunk serve` 로 렌더 확인(스크린샷은 선택). 브라우저 E2E는 리뷰어가 서버와 함께 확인.

## 8. 완료 기준 (전체)

1. `cargo build --workspace` (+ `cargo test --workspace`) 성공, `trunk build --release` 성공.
2. `cargo run -p translate-jap-server --bin translate-jap -- health` 로 Ollama/모델 상태 확인.
3. 실제 샘플 `~/Downloads/山姫の実 好美 第3話` 의 1~3페이지로 `translate-jap translate` 실행 → 번역 이미지 + `translation.md/html/json` + `translated.cbz` 생성, 페이지당 소요시간/캐시 동작 확인.
4. 시간 허용 시 36페이지 배치 실행 + P50/P95 기록(`docs/qa/`), UI(serve) 동작 확인.
5. 리뷰어 리포트(`docs/reviews/`)에서 치명적 이슈 0.
