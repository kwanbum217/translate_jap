# 디자인 시스템 — Apple Inspired (translate_jap UI 지침)

> 참고 원문: `/Users/kwanbum/Downloads/awesome-design-md-main/design-md/apple/DESIGN.md` (Apple Inspired Design System Analysis).
> 이 프로젝트의 **모든 사용자 노출 UI**(Leptos 웹앱 `crates/ui`, 그리고 `render::document_to_html` 내보내기 문서)는 이 지침을 따른다.
> 구현 시 토큰은 `crates/ui/style.css` 의 CSS 커스텀 프로퍼티(`--color-primary` 등)로 정의하고 **인라인 hex를 직접 쓰지 않는다** (토큰 참조 원칙).

## 1. 디자인 철학 (요약)

- **콘텐츠(만화 페이지)가 주인공, UI 크롬은 물러난다.** 페이지/표지 이미지가 돋보이도록 장식적 요소를 최소화한다.
- **하나의 액션 컬러**: Action Blue `#0066cc` 만 인터랙션에 사용한다. 두 번째 브랜드 컬러 금지.
- **표면 교대로 구분**: 풀블리드 타일이 white(#fff) ↔ parchment(#f5f5f7) ↔ near-black(#272729/#2a2a2c/#252527)로 교차하며, 색 변화 자체가 구분선이다. 테두리/그림자로 구분하지 않는다.
- **그림자 원칙**: UI(카드·버튼·텍스트)에는 그림자 금지. 오직 **이미지(만화 페이지/표지)가 표면 위에 놓일 때** 단 하나의 그림자 `rgba(0, 0, 0, 0.22) 3px 5px 30px 0` 만 사용.
- **그라디언트 금지** (장식용 CSS 그라디언트 없음).
- **타이포그래피**: SF Pro Display/Text 우선, 없으면 system-ui, 한글은 `Apple SD Gothic Neo`, `Noto Sans KR` 폴백. 헤드라인은 weight 600 + 음수 자간("Apple tight"), 본문은 **17px / 400 / 1.47 / -0.374px**. weight 500은 쓰지 않는다 (300/400/600/700).

## 2. 색상 토큰

| 토큰 | 값 | 용도 |
|---|---|---|
| `--color-primary` | `#0066cc` | 모든 인터랙션(링크, pill CTA, 진행 바 채움, 선택 강조) — 유일한 액센트 |
| `--color-primary-focus` | `#0071e3` | 키보드 포커스 링 (`outline: 2px solid`) |
| `--color-primary-on-dark` | `#2997ff` | 다크 타일 위 인라인 링크/텍스트 강조 **전용** |
| `--color-ink` | `#1d1d1f` | 밝은 표면의 헤드라인/본문 텍스트 |
| `--color-body` | `#1d1d1f` | 본문 |
| `--color-body-on-dark` | `#ffffff` | 다크 타일 텍스트 |
| `--color-body-muted` | `#cccccc` | 다크 타일 보조 텍스트 |
| `--color-ink-muted-80` | `#333333` | Pearl 표면 위 본문 |
| `--color-ink-muted-48` | `#7a7a7a` | 비활성 텍스트, legal fine print |
| `--color-divider-soft` | `#f0f0f0` | 보조 버튼의 소프트 링(테두리 대용) |
| `--color-hairline` | `#e0e0e0` | 유틸리티 카드/칩의 1px 보더 |
| `--color-canvas` | `#ffffff` | 기본 캔버스 |
| `--color-canvas-parchment` | `#f5f5f7` | 교차 섹션, 페이지 기본 배경, 푸터, 서브내비 |
| `--color-surface-pearl` | `#fafafc` | 보조 고스트 버튼 / Pearl 캡슐 |
| `--color-surface-tile-1` | `#272729` | 다크 타일 1 (뷰어 스테이지 배경 등) |
| `--color-surface-tile-2` | `#2a2a2c` | 다크 타일 2 |
| `--color-surface-tile-3` | `#252527` | 다크 타일 3 |
| `--color-surface-black` | `#000000` | 글로벌 내비 바, 비디오/몰입 배경 |
| `--color-chip-translucent` | `rgba(210, 210, 215, 0.64)` | 이미지 위 원형 컨트롤 칩 |
| `--color-on-primary` | `#ffffff` | 파란 버튼 텍스트 |

## 3. 타이포그래피 토큰

```css
--font-display: "SF Pro Display", system-ui, -apple-system, BlinkMacSystemFont, "Apple SD Gothic Neo", "Noto Sans KR", sans-serif;
--font-text: "SF Pro Text", system-ui, -apple-system, BlinkMacSystemFont, "Apple SD Gothic Neo", "Noto Sans KR", sans-serif;

--text-hero: 56px;      /* 600 / 1.07 / -0.28px */
--text-display-lg: 40px;/* 600 / 1.10 / 0 */
--text-display-md: 34px;/* 600 / 1.47 / -0.374px */
--text-lead: 28px;      /* 400 / 1.14 / 0.196px */
--text-tagline: 21px;   /* 600 / 1.19 / 0.231px */
--text-body-strong: 17px;/* 600 / 1.24 / -0.374px */
--text-body: 17px;      /* 400 / 1.47 / -0.374px */
--text-caption: 14px;   /* 400 / 1.43 / -0.224px */
--text-caption-strong: 14px; /* 600 / 1.29 / -0.224px */
--text-button-utility: 14px; /* 400 / 1.29 / -0.224px */
--text-fine-print: 12px;/* 400 / 1.0 / -0.12px */
--text-nav-link: 12px;  /* 400 / 1.0 / -0.12px */
```

- 헤드라인(17px 이상)은 음수 자간 유지. 12px 이하에는 자간 축소 적용 금지.
- 본문은 16px이 아니라 **17px**. 행간 1.47 미만으로 줄이지 말 것.
- weight 500 금지. 강조는 600, 아주 드문 공기감 표현만 300 (`button-large` 18px 등).
- 숫자(페이지 수, 진행률, 시간)에는 `font-variant-numeric: tabular-nums` 권장.
- 한글 폴백(Apple SD Gothic Neo / Noto Sans KR)에서도 크기/굵기/행간 규칙은 동일하게 유지.

## 4. 간격 / 라운드 / 레이아웃

- 간격 토큰: `--space-xxs: 4px; --space-xs: 8px; --space-sm: 12px; --space-md: 17px; --space-lg: 24px; --space-xl: 32px; --space-xxl: 48px; --space-section: 80px;`
- 기본 단위 8px. 섹션 세로 패딩 80px(모바일 48px), 유틸리티 카드 패딩 24px, 버튼 패딩 8~11px × 15~22px.
- 콘텐츠 최대 폭: 텍스트 중심 980px, 그리드 1440px. 카드 그리드 간격 20~24px.
- 라운드: 타일 `0px`(풀블리드, 라운드 금지), 소형 유틸 `8px`, Pearl 캡슐 `11px`, 유틸리티 카드 `18px`, pill `9999px`(주요 CTA·칩·검색 입력), 원형 칩 `50%`.
- 브레이크포인트: ≤480(소형 폰, 1열, hero 28px), ≤640(폰, 1열), ≤834(태블릿, 내비 축소, 그리드 2열), ≤1068(스몰 데스크톱, hero 40px), ≥1440(콘텐츠 1440px 고정).
- 터치 타깃 최소 44×44px.

## 5. 컴포넌트 규칙

### 내비게이션
- **글로벌 내비** (`global-nav`): 높이 44px, 배경 `#000`, 텍스트 `#fff` 12px/400/-0.12px. 좌측 앱명 또는 링크: `서재 · 용어집 · 상태`, 우측은 보조 링크/아이콘. 모바일(≤834px)에서는 간소화.
- **서브 내비** (`sub-nav-frosted`): 높이 52px, 배경 `rgba(245,245,247,0.8)` + `backdrop-filter: saturate(180%) blur(20px)`, 하단 1px `rgba(0,0,0,0.08)`. 좌측: 현재 책 제목/카테고리 21px/600. 우측: 인라인 유틸 링크 + 주요 파란 pill CTA(예: "번역 시작"). 스티키.

### 버튼
- **Primary pill** (`button-primary`): 배경 `#0066cc`, 텍스트 `#fff` 17px/400, `border-radius: 9999px`, 패딩 `11px 22px`, 테두리 없음. active: `transform: scale(0.95)`. focus: `outline: 2px solid #0071e3; outline-offset: 2px`. (hover 전용 스타일 문서화 금지 — default/active/focus만)
- **Secondary ghost pill**: 배경 transparent, 텍스트/1px 보더 `#0066cc`, pill, `11px 22px`.
- **Dark utility**: 배경 `#1d1d1f`, 텍스트 `#fff` 14px, radius 8px, 패딩 `8px 15px`.
- **Pearl capsule**: 배경 `#fafafc`, 텍스트 `#333`, 보더 `3px solid #f0f0f0`, radius 11px, 패딩 `8px 14px`.
- **Icon circular**: 44×44px, 배경 `rgba(210,210,215,0.64)`, 아이콘 `#1d1d1f`, 50% 원형 — 이미지 위 오버레이 컨트롤(이전/다음 페이지, 닫기 등).
- **Text link**: `#0066cc`, 밑줄 없음 기본. 다크 타일 위에서는 `#2997ff`.
- 작은 유틸 버튼(페이지 재렌더, 내보내기 등)은 dark utility 또는 pearl capsule, 주요 행동(번역 시작/저장)은 primary pill.

### 카드 & 컨테이너
- **유틸리티 카드** (`store-utility-card`): 배경 `#fff`, 1px solid `#e0e0e0`, radius 18px, 패딩 24px, **그림자 없음**. 책 카드(표지 이미지 radius 8px + 제목 17px/600 + 메타 14px + 텍스트 링크), 편집 패널, 용어집 항목, 진행 패널에 사용.
- **풀블리드 타일**: 라운드 0, 세로 패딩 80px, 섹션 구분은 배경색 교대(white ↔ parchment ↔ dark)로만. 라이브러리 상단 hero(디스플레이 헤드라인 + lead tagline + pill CTA)는 light/parchment 타일에.
- **다크 타일**: 배경 `#272729`(또는 `#2a2a2c`, `#252527`), 텍스트 `#fff`, 보조 `#ccc`, 인라인 링크 `#2997ff`. 뷰어의 만화 페이지 스테이지는 다크 타일 위에 페이지 이미지를 띄우고 **이미지에만** `box-shadow: rgba(0,0,0,0.22) 3px 5px 30px 0` 적용.
- **이미지**: 히어로성 이미지는 풀블리드 사각형(라운드 없음). 카드 내부 썸네일/표지는 radius 8px. 이미지 처리 로직을 WASM에 넣지 않고 서버 URL만 사용.
- **푸터**: 배경 `#f5f5f7`, 텍스트 `#333`, 링크 12~14px, legal `#7a7a7a` 12px, 세로 패딩 64px. 각 화면 하단에 간단한 푸터(앱명·모델 상태·버전) 배치.

### 입력 & 폼
- 텍스트 입력/검색: 배경 `#fff`, 텍스트 17px/400 `#1d1d1f`, 1px solid `rgba(0,0,0,0.08)`, radius pill(9999px) 또는 멀티라인 textarea는 radius 11px, 패딩 `12px 20px`(검색/단일 입력 높이 44px). 포커스 시 `outline: 2px solid #0071e3`.
- 체크박스/라디오/셀렉트: 라벨 14px `#333`, 터치 타깃 44px, 선택 강조 `#0066cc`.
- 파일 업로드(드롭존): 배경 `#f5f5f7`, 점선 보더 1px `#d2d2d7`, radius 18px, 텍스트 17px `#1d1d1f`; 드래그 오버/파일 선택 시 보더 `#0066cc`.
- 오류/검증 상태는 원문에 정의되지 않았으므로 최소한으로: 텍스트 `#d70015`(경고 전용, 브랜드 컬러 아님), 배경 tint 없이 카드 내 텍스트/얇은 보더로만 표시.

### 진행 표시
- 진행 바: 트랙 `#f0f0f0`, 채움 `#0066cc`, 높이 6~8px, pill 라운드. 다크 타일 위에서는 트랙 `#3a3a3c`, 채움 `#2997ff`.
- SSE 진행 로그/이벤트 목록: 14px caption, `#333`/`#7a7a7a`, 유틸리티 카드 내부.

## 6. 이 앱 화면별 매핑

| 화면 | 레이아웃 | 주요 컴포넌트 |
|---|---|---|
| **서재 (Library)** `/` | 상단 다크/라이트 hero 타일 → 도구 섹션(parchment)에 업로드 카드 + 책 그리드(4→3→2→1열) → 푸터 | Hero: display-lg 헤드라인 "만화를, 한국어로." + lead tagline + primary pill "새 책 등록". 책 카드: utility card(표지 8px 라운드 + 제목 17/600 + 페이지/진행률 caption + "열기" text-link + "번역 시작" primary pill 또는 재번역 시 ghost pill). 업로드: parchment 드롭존/경로 입력 pill + primary pill. |
| **뷰어/편집** `/books/:id` | 글로벌 내비 + frosted 서브내비(책 제목 + 페이지 이동/번역/내보내기 CTA) → 본문: 다크 타일 스테이지(중앙 만화 페이지 + 좌우 circular 아이콘 컨트롤 + 원본/번역 토글 pill 칩) + 우측/하단 유틸리티 카드(편집 패널, 진행 패널) → 푸터 | 만화 페이지: 이미지 전용 그림자, 라운드 없음(또는 최소), `max-width`로 뷰포트에 맞춤. 편집 오버레이 박스: 기본 2px `#0066cc`, 선택 시 `#0071e3` + 반투명 fill. 편집 패널: white utility card에 textarea(11px), font size 입력(pill/number), primary pill "저장", ghost pill "이 영역만 재번역", dark utility "재렌더". 썸네일 스트립: 다크 타일 위 8px 라운드 썸네일, 선택 시 2px `#0071e3` 보더. |
| **진행 패널** | 뷰어 내 우측 카드 또는 하단 스티키 바(parchment 80% + blur, 높이 64px) | 진행 바(pill), `완료/전체`, `실패 n`, 현재 페이지 caption, job 상태 배지, "취소" dark utility/ghost 버튼. 완료 시 "번역본 보기" text-link, 실패 페이지는 "재시도" 링크. |
| **용어집** `/glossary` | parchment 배경 위 980px 컨테이너, 상단 태그라인 + 유틸리티 카드 목록 | 각 항목: white utility card(18px 라운드, hairline), `src → dst` body-strong, scope/note caption, 삭제 text-link 또는 Pearl 캡슐. 추가 폼: pill 입력 + primary pill "추가". |

## 7. Do / Don't 체크리스트 (UI 리뷰어 필수 확인)

**Do**
- 모든 인터랙션(버튼, 링크, 포커스, 진행 바, 선택 상태)에 `#0066cc`(다크 표면은 `#2997ff`) 계열만 사용.
- 헤드라인 600 + 음수 자간, 본문 17px/1.47, 캡션 14px, fine print 12px.
- 표면 교대(white/parchment/dark)로 섹션 구분. 카드 radius 18px + 1px hairline.
- 주요 CTA는 pill(9999px). active `scale(0.95)`, focus `2px solid #0071e3`.
- 만화/표지 이미지에만 `rgba(0,0,0,0.22) 3px 5px 30px 0` 그림자.
- 최소 터치 타깃 44px, 반응형(1440/1068/834/640/480) 대응.

**Don't**
- 두 번째 액센트 컬러(초록/빨강/보라 등) 금지 — 오류 텍스트 `#d70015` 외.
- 카드/버튼/텍스트에 box-shadow 금지.
- 장식용 CSS 그라디언트 금지.
- 본문 weight 500 금지, 본문 16px 금지, 행간 1.47 미만 금지.
- 풀블리드 타일에 라운드 금지.
- 라운드 문법 혼용 금지(8px 유틸, 11px Pearl, 18px 카드, 9999px pill 외 중간값 남발 금지).
- 다크 표면에 `#0066cc` 링크 텍스트 금지(`#2997ff` 사용). 라이트 표면에 `#2997ff` 금지.
- `hover` 전용 스타일을 문서화/의존하지 말 것 — default/active/focus만.

## 8. CSS 토큰 스타터 (`crates/ui/style.css` 상단에 그대로 사용)

```css
:root {
  --color-primary: #0066cc;
  --color-primary-focus: #0071e3;
  --color-primary-on-dark: #2997ff;
  --color-ink: #1d1d1f;
  --color-body: #1d1d1f;
  --color-body-on-dark: #ffffff;
  --color-body-muted: #cccccc;
  --color-ink-muted-80: #333333;
  --color-ink-muted-48: #7a7a7a;
  --color-divider-soft: #f0f0f0;
  --color-hairline: #e0e0e0;
  --color-canvas: #ffffff;
  --color-canvas-parchment: #f5f5f7;
  --color-surface-pearl: #fafafc;
  --color-surface-tile-1: #272729;
  --color-surface-tile-2: #2a2a2c;
  --color-surface-tile-3: #252527;
  --color-surface-black: #000000;
  --color-chip-translucent: rgba(210, 210, 215, 0.64);
  --color-on-primary: #ffffff;
  --color-error: #d70015;

  --font-display: "SF Pro Display", system-ui, -apple-system, BlinkMacSystemFont, "Apple SD Gothic Neo", "Noto Sans KR", sans-serif;
  --font-text: "SF Pro Text", system-ui, -apple-system, BlinkMacSystemFont, "Apple SD Gothic Neo", "Noto Sans KR", sans-serif;

  --radius-xs: 5px;
  --radius-sm: 8px;
  --radius-md: 11px;
  --radius-lg: 18px;
  --radius-pill: 9999px;

  --space-xxs: 4px;
  --space-xs: 8px;
  --space-sm: 12px;
  --space-md: 17px;
  --space-lg: 24px;
  --space-xl: 32px;
  --space-xxl: 48px;
  --space-section: 80px;

  --shadow-product: rgba(0, 0, 0, 0.22) 3px 5px 30px 0;
}
```

> 참고: SF Pro는 Apple 시스템 폰트이므로 macOS/Safari에서는 자동으로 실제 SF Pro가 적용된다. 한글은 시스템 폰트 폴백(`Apple SD Gothic Neo`, `Noto Sans KR`)으로 자연스럽게 이어진다. 별도 웹폰트 다운로드는 하지 않는다.
