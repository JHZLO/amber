// AI 프로바이더 브리지 (claude/codex) — headless CLI 로 노트 생성/보강/질문.
// 붙여넣은 AI Q&A 원문 → 로컬 CLI (claude 는 `claude -p --output-format json`) → 요약+상세 노트(JSON).
// 봉투(envelope) 안의 .result 문자열에 우리 계약 JSON 이 또 들어있어 "이중 파싱"이 필요하다 (PRD §6).
// stdin 으로 원문을 넘기고 EOF 를 확실히 닫기 위해 tokio::process 를 직접 사용한다.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use crate::Channel;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::time::timeout;

/// 살아 있는 CLI 자식 프로세스: cancel_key → pid.
///
/// 두 가지를 위해 필요하다.
/// 1) **취소** — 5분짜리 리포트/노트 생성을 시작한 뒤 마음이 바뀌면 앱을 끄는 것 말고 탈출구가 없었다.
/// 2) **종료 시 정리** — 트레이 "종료"는 `std::process::exit` 라 Drop 이 안 돌고, 따라서
///    `kill_on_drop(true)` 가 발화하지 않는다. 앱은 사라졌는데 `claude -p` 와 그것이 띄운 MCP
///    서버들이 남아 토큰을 태우고 Slack/Notion 세션을 쥔 채로 돈다.
static LIVE: OnceLock<Mutex<HashMap<String, Vec<u32>>>> = OnceLock::new();

fn live() -> &'static Mutex<HashMap<String, Vec<u32>>> {
    LIVE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn register(key: &str, pid: u32) {
    if let Ok(mut m) = live().lock() {
        m.entry(key.to_string()).or_default().push(pid);
    }
}

fn unregister(key: &str, pid: u32) {
    if let Ok(mut m) = live().lock() {
        if let Some(v) = m.get_mut(key) {
            v.retain(|&p| p != pid);
            if v.is_empty() {
                m.remove(key);
            }
        }
    }
}

/// SIGKILL 로 즉시 끝낸다 — SIGTERM 을 무시하는 CLI 가 있고, 사용자는 이미 그만두기로 했다.
pub(crate) fn kill_pid(pid: u32) {
    // Safety: kill(2) 는 pid 만 받는다. 이미 죽은 pid 면 ESRCH 로 무해하게 실패한다.
    unsafe {
        libc::kill(pid as libc::pid_t, libc::SIGKILL);
    }
}

/// 진행 중인 실행 하나를 취소한다. 없는 키는 조용히 무시(이미 끝났다는 뜻).
pub fn cancel(key: &str) {
    let pids = live().lock().ok().and_then(|mut m| m.remove(key)).unwrap_or_default();
    for pid in pids {
        kill_pid(pid);
    }
}

/// 앱 종료 직전 남은 자식을 전부 정리한다. 손자(MCP 서버)까지는 못 잡지만,
/// 부모가 죽으면 stdio 파이프가 닫혀 대부분 스스로 종료한다.
pub fn kill_all() {
    let all: Vec<u32> = live()
        .lock()
        .map(|mut m| m.drain().flat_map(|(_, v)| v).collect())
        .unwrap_or_default();
    for pid in all {
        kill_pid(pid);
    }
}

/// 등록/해제를 스코프에 묶는다 — 정상 종료·에러·타임아웃 어느 경로로 빠져나가도 목록이 샌다.
pub(crate) struct LiveGuard {
    key: String,
    pid: u32,
}

impl Drop for LiveGuard {
    fn drop(&mut self) {
        unregister(&self.key, self.pid);
    }
}

impl LiveGuard {
    pub(crate) fn new(key: Option<&str>, pid: Option<u32>) -> Option<Self> {
        let (key, pid) = (key?, pid?);
        register(key, pid);
        Some(Self { key: key.to_string(), pid })
    }
}

// 참고 폴더를 훑고 긴 노트를 쓰면 5분을 넘긴다 — 폴더 유무로 갈라 두었다가 15분(v0.20.13), 다시 60분으로 올렸다(v0.20.20).
// 전문 작성이 백그라운드로 돌고 중단 버튼이 있으니 타임아웃은 진행 제한이 아니라 죽은 프로세스를 거두는 마지막 안전망이다.
// 타임아웃은 멈춘 실행을 끊는 안전장치라, 길어도 정상 실행에는 비용이 없다.
const DEFAULT_TIMEOUT_SECS: u64 = 3600;
const MIN_INPUT_CHARS: usize = 20;
// `--version` 헬스체크 상한 — detect.rs 의 probe_version 과 같은 값(설정 모달 스피너가 멈추지 않게).
const HEALTH_TIMEOUT_SECS: u64 = 8;
// 스트림이 끝난 뒤 프로세스 종료를 기다리는 상한. stdio MCP 서버 teardown 이 늦어질 수 있는데,
// 출력은 이미 다 받은 뒤라 더 기다릴 이유가 없다.
const POST_STREAM_WAIT_SECS: u64 = 10;

// 시스템 프롬프트는 core/context/*.md 에 영어로 두고 컴파일 시 그대로 임베드한다
// (include_str!). 파일 = 모델에 전달되는 프롬프트 본문 그 자체이며, 고치면 재빌드가 필요하다.
// 상세는 context/README.md 참고. 결과물 언어는 프롬프트에 박지 않고 lang_directive 로 주입한다.

// 개념 카드 생성 + 선택 영역 승격 공용. 출력: raw JSON(Contract).
const SYSTEM_PROMPT: &str = include_str!("../context/concept-generate.md");

// 기존 개념 노트 보강. 출력: raw JSON(Contract).
const AUGMENT_SYSTEM_PROMPT: &str = include_str!("../context/concept-augment.md");

// 노트는 detail_markdown 만 쓰므로 JSON 계약을 강요하지 않는다.
// 큰 마크다운을 JSON 문자열에 담게 하면(특히 sonnet) 이스케이프/전체 코드펜스 래핑으로 이중 파싱이
// 간헐적으로 깨진다 → "raw 마크다운 그 자체"만 받고 봉투 .result 를 그대로 본문으로 쓴다(CLI 가 이스케이프 담당).
const NOTE_SYSTEM_PROMPT: &str = include_str!("../context/note-compose.md");
const NOTE_EDIT_SYSTEM_PROMPT: &str = include_str!("../context/note-edit.md");
// SVG 그래픽 스타일 가이드 — 있으면 노트 작성·부분 수정 프롬프트 끝에 덧붙인다(note_prompt). 차트가 앱의
// 모노톤 판과 한 벌로 보이게: 요청마다 스타일이 달라지면 같은 노트 안 그림들이 다른 제품에서 붙여 온 듯 보인다.
// 본문은 저장소가 아니라 빌드 시점에 build.rs 가 굽는다 — 없으면 빈 문자열이고, 그때는 아무것도 붙지 않는다.
const SVG_STYLE_PROMPT: &str = include_str!(concat!(env!("OUT_DIR"), "/svg-style.md"));
// 아키텍처 그림 스킬 — 있으면 스타일 가이드 뒤에 덧붙인다. 노트 AI 는 읽기 도구만 열린 dontAsk 실행이라 Skill 도구를
// 부를 수 없다 — 그래서 스킬을 부르는 대신 본문을 build.rs 가 굽는다. 없으면 빈 문자열이고, 그때는 다리 문단도 붙지 않는다.
const ARCHITECTURE_PROMPT: &str = include_str!(concat!(env!("OUT_DIR"), "/architecture-svg.md"));
// 스킬은 코딩 에이전트용으로 쓰였다(웹, 명령, 저장소의 생성기). 노트 안에서 그걸 어떻게 읽을지만 앞에 한 문단 붙인다.
const ARCHITECTURE_BRIDGE: &str = "# System architecture figures

When the figure is a system architecture (services, data stores, brokers, external integrations and the flows between them), also follow the architecture guide below. It was written for a coding agent, so read it this way inside a note:
- Deliver the figure as an svg block in the note, styled by this prompt's figure rules. A visual guide it points to on disk is already part of this prompt; do not try to open it.
- Evidence comes only from the note and the reference folders you were given. You cannot browse or run commands, so skip the steps that need them: fetching logos, linters, generators, rebuilds and commits.
- Use an official logo only when its asset is in a reference folder. Otherwise draw a neutral labeled node; never redraw a brand mark from memory.
- You cannot ask back. Leave out a connection you cannot verify and say so in one short line under the figure.";
// 전문 작성(ai_note_compose_stream)만: 노트를 stdout 이 아니라 초안 폴더의 절 파일들로 받는다 — 한 응답의 출력
// 상한(32k 토큰)에 긴 노트가 잘리던 문제의 구조적 해법. 부분 수정은 조각이 짧아 스트리밍을 그대로 쓴다.
const NOTE_DRAFT_FILES_PROMPT: &str = include_str!("../context/note-draft-files.md");

/// 노트 프롬프트 + (있으면) SVG 스타일 가이드 + (있으면) 아키텍처 그림 스킬. 언어 지시(sys)는 이 뒤에 붙는다.
fn note_prompt(base: &str) -> String {
    let mut p = base.to_string();
    let guide = SVG_STYLE_PROMPT.trim();
    if !guide.is_empty() {
        p.push_str("\n\n");
        p.push_str(guide);
    }
    let arch = ARCHITECTURE_PROMPT.trim();
    if !arch.is_empty() {
        p.push_str("\n\n");
        p.push_str(ARCHITECTURE_BRIDGE);
        p.push_str("\n\n");
        p.push_str(arch);
    }
    p
}

// 필기노트 인라인 질문(노션 댓글식): 드래그한 문장 + 질문 → 짧은 답변.
// 노트 본문을 불리지 않는 별도 Q&A 라 "간결함"을 프롬프트로 강제한다.
const ASK_SYSTEM_PROMPT: &str = include_str!("../context/note-ask.md");

// 다이어그램 탭: 스키마 DDL → ERD mermaid 소스. 노트와 같은 이유로 JSON 계약 없이 raw 텍스트.
const ERD_SYSTEM_PROMPT: &str = include_str!("../context/diagram-erd.md");

// 할 일 탭의 '오늘 후보' — 내 기록만 보고 오늘 챙길 것을 골라 준다.
// 바깥(Slack·메일 등)은 CLI 에 MCP 서버가 붙어 있을 때만 닿는다. 없으면 아래 로컬 신호만 본다.
const TODO_SUGGEST_PROMPT: &str = include_str!("../context/todo-suggest.md");

/// 출력 언어 지시 — 정본은 **설정 › AI 의 '응답 언어'**(auto 면 UI 언어). 프롬프트 본문에
/// 언어를 박아 두면 기능마다 파일을 언어별로 복제해야 하므로, 이 블록 하나만 갈아끼운다.
///
/// **입력 언어를 따라가는 예외를 두지 않는다.** 예전엔 "입력이 명확히 다른 언어면 그쪽을 따르라"
/// 는 탈출구가 있었는데, 기술 노트는 본문이 영어 식별자(PreparingRebalance, eager…)로 가득해서
/// 모델이 '입력은 영어'로 판단하고 한국어 설정에서도 영어로 답했다. 언어는 사용자가 고른 것이고
/// 입력에서 추론할 값이 아니다.
pub(crate) fn lang_directive(lang: Option<&str>) -> &'static str {
    if lang == Some("en") {
        "\n\n[Output language — absolute requirement]\nWrite EVERY sentence the user will read in \
English. This is fixed by the user's setting and is NOT negotiable: do not switch languages \
because the note, the selected text, the question or the collected activity is written in \
another language. Even if the entire input is in Korean, answer in English.\n\
The only things kept verbatim are code, commands, identifiers, error strings and proper nouns.\n\
Never mix two languages in one output, and never translate or restate your answer in a second \
language."
    } else {
        "\n\n[Output language — absolute requirement]\nWrite EVERY sentence the user will read in \
Korean (한국어). This is fixed by the user's setting and is NOT negotiable: do not switch \
languages because the note, the selected text, the question or the collected activity is \
written in another language. Even if the entire input is in English, answer in Korean.\n\
The only things kept verbatim are code, commands, identifiers, error strings and proper nouns \
(e.g. PreparingRebalance, session.timeout.ms) — surrounding prose stays Korean.\n\
Never mix two languages in one output, and never translate or restate your answer in a second \
language."
    }
}

/// 시스템 프롬프트 + 출력 언어 지시
fn sys(prompt: &str, lang: Option<&str>) -> String {
    format!("{prompt}{}", lang_directive(lang))
}

// ---- 프로바이더 추상화 ----
// AI 를 특정 벤더에 묶지 않는다. claude 는 풍부한 경로(JSON 봉투 + 스트리밍)를 쓰고,
// codex 는 "stdin 프롬프트 → 최종 텍스트" 경로(`exec -`: stdin 이 프롬프트, 최종 메시지만 stdout,
// 진행 로그는 stderr)를 쓴다. gemini 는 v0.20.10 에서 지원을 끝냈다 — 대화형 TUI 뿐이라 앱 안 로그인이
// 없고 비스트리밍 경로만 남아 새 기능(참고 폴더·진행 표시)마다 반쪽이 됐다.

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProviderKind {
    Claude,
    Codex,
}

pub(crate) fn provider_kind(p: Option<&str>) -> ProviderKind {
    match p {
        Some("codex") => ProviderKind::Codex,
        // 알 수 없는 값(예전 "gemini" 포함)은 claude 로 본다 — 프론트(config.ts)가 미연결로 걸러 여기까지 오지 않는다
        _ => ProviderKind::Claude,
    }
}

pub(crate) fn default_binary(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Claude => "claude",
        ProviderKind::Codex => "codex",
    }
}

/// 모델 결정: 빈 값 = CLI 기본 모델(`--model`/`-m` 미전달). 앱이 모델 id 를 하드코딩해 강제하지 않는다 —
/// 최신 모델은 CLI 가 알고, 목록은 설정(큐레이션 + 카탈로그 + 직접 입력)이 맡는다. 예전엔 claude 만 opus-4-8 로
/// 고정 폴백했는데, 그러면 CLI 를 올려도 앱은 옛 모델을 부른다.
pub(crate) fn resolve_model(_kind: ProviderKind, model: Option<String>) -> String {
    model.filter(|m| !m.is_empty()).unwrap_or_default()
}

/// 프로바이더 공용 실행: 시스템 프롬프트 + 입력 → 최종 텍스트(.result 상당) + 메타
pub(crate) async fn run_provider_text(
    kind: ProviderKind,
    program: String,
    model: String,
    dur: Duration,
    system_prompt: &str,
    input: String,
) -> Result<(String, MetaOut), AiError> {
    run_provider_text_with(kind, program, model, dur, system_prompt, input, &[]).await
}

/// 도구 인자를 실은 갈래. codex 는 MCP 경로가 없어 인자를 무시한다 —
/// 조용히 무시하는 게 맞다: 후보 기능은 claude 가 아니어도 로컬 재료만으로 돌아간다.
pub(crate) async fn run_provider_text_with(
    kind: ProviderKind,
    program: String,
    model: String,
    dur: Duration,
    system_prompt: &str,
    input: String,
    extra_args: &[String],
) -> Result<(String, MetaOut), AiError> {
    match kind {
        ProviderKind::Claude => {
            spawn_claude_result(program, model, dur, system_prompt, input, extra_args).await
        }
        ProviderKind::Codex => {
            spawn_simple_cli_result(program, model, dur, system_prompt, input, None).await
        }
    }
}

/// CLI 가 남긴 실패 텍스트(stderr 또는 결과 봉투의 `.result`)를 앱 에러 코드로 분류한다.
///
/// 분류가 중요한 이유: 인증 만료·한도 초과는 사용자가 **직접 할 일이 있는** 실패다
/// (터미널에서 로그인 / 잠시 후 재시도). 뭉뚱그려 AI_ERROR 로 보내면 화면엔
/// "AI CLI 가 오류를 반환했어요" 만 남아 무엇을 해야 하는지 알 수 없다.
fn classify_failure(text: &str) -> (&'static str, &'static str) {
    let low = text.to_lowercase();
    if low.contains("auth")
        || low.contains("login")
        || low.contains("unauthorized")
        || low.contains("credential")
    {
        (
            "AI_AUTH",
            "AI CLI 인증이 필요합니다. 터미널에서 로그인 후 다시 시도하세요.",
        )
    } else if low.contains("rate") || low.contains("quota") || low.contains("limit") {
        (
            "AI_RATE_LIMIT",
            "사용량 한도에 도달했습니다. 잠시 후 다시 시도하세요.",
        )
    } else {
        ("AI_ERROR", "AI CLI 실행이 실패했습니다.")
    }
}

/// codex(비스트리밍): 시스템 프롬프트를 프롬프트 상단에 합쳐(전용 플래그 없음) stdin 으로 전달.
async fn spawn_simple_cli_result(
    program: String,
    model: String,
    dur: Duration,
    system_prompt: &str,
    input: String,
    cancel_key: Option<&str>,
) -> Result<(String, MetaOut), AiError> {
    let combined = format!("[지시사항 — 반드시 그대로 따를 것]\n{system_prompt}\n\n{input}");
    let started = std::time::Instant::now();

    let mut cmd = crate::shellenv::command(&program).await;
    // `-` = stdin 프롬프트. --ephemeral: 세션 파일 미저장, --skip-git-repo-check: repo 밖 실행 허용.
    // exec 기본 샌드박스는 read-only 라 순수 텍스트 변환에 안전.
    cmd.args(["exec", "-", "--ephemeral", "--skip-git-repo-check"]);
    if !model.is_empty() {
        cmd.args(["-m", &model]);
    }

    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AiError::detailed(
                    "AI_NOT_FOUND",
                    format!("AI CLI 를 찾을 수 없습니다: {program}"),
                    program.clone(),
                )
            } else {
                AiError::detailed("SPAWN_ERROR", e.to_string(), e.to_string())
            }
        })?;

    let _live = LiveGuard::new(cancel_key, child.id());
    {
        let mut stdin = child.stdin.take().expect("stdin piped");
        stdin
            .write_all(combined.as_bytes())
            .await
            .map_err(|e| AiError::detailed("STDIN_ERROR", e.to_string(), e.to_string()))?;
        let _ = stdin.shutdown().await;
    }

    let output = match timeout(dur, child.wait_with_output()).await {
        Err(_) => {
            return Err(AiError::detailed(
                "AI_TIMEOUT",
                format!("{}초 안에 응답이 없습니다.", dur.as_secs()),
                dur.as_secs().to_string(),
            ))
        }
        Ok(r) => r.map_err(|e| AiError::detailed("WAIT_ERROR", e.to_string(), e.to_string()))?,
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let (code, msg) = classify_failure(&stderr);
        // stderr 는 detail 로 — message 에 섞으면 errors.ts 가 매핑된 코드에서 문구를 갈아끼우며
        // 통째로 버린다(AI_ERROR/AI_AUTH/AI_RATE_LIMIT 는 전부 매핑돼 있다).
        return Err(AiError::detailed(code, msg, stderr.trim()));
    }

    // codex: 최종 메시지만 stdout 에 나온다
    let stdout = String::from_utf8_lossy(&output.stdout);
    let text = stdout.trim().to_string();
    if text.is_empty() {
        return Err(AiError::new("AI_ERROR", "빈 응답입니다."));
    }

    let meta = MetaOut {
        model,
        session_id: None,
        cost_usd: None,
        input_tokens: None,
        output_tokens: None,
        duration_ms: Some(started.elapsed().as_millis() as i64),
        truncated: false,
        continued: false,
    };
    Ok((text, meta))
}

/// 프론트에 돌려줄 결과 = 노트 + 호출 메타(로깅용)
#[derive(Debug, Serialize)]
pub struct GenerateResult {
    pub note: NoteOut,
    pub meta: MetaOut,
}

#[derive(Debug, Serialize)]
pub struct NoteOut {
    pub title: String,
    pub summary: String,
    pub detail_markdown: String,
    pub tags: Vec<String>,
    pub confidence_suggestion: u8,
    pub source_excerpt: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MetaOut {
    pub model: String,
    pub session_id: Option<String>,
    pub cost_usd: Option<f64>,
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub duration_ms: Option<i64>,
    /// 출력 토큰 상한에 닿아 문장 중간에서 끊겼는가(claude `stop_reason == max_tokens`). 조용히 완료로 두면
    /// 잘린 노트가 정상처럼 diff 에 올라온다.
    pub truncated: bool,
    /// 출력이 상한에 닿아 CLI 가 새 턴으로 이어 썼고, 앱이 끊긴 턴들을 앞에 붙여 복원했는가 — 이음새 확인용
    pub continued: bool,
}

/// 필기노트 작성 결과 = 마크다운 본문 + 메타 (JSON 계약 없이 raw 마크다운)
#[derive(Debug, Serialize)]
pub struct NoteComposeResult {
    pub markdown: String,
    pub meta: MetaOut,
}

/// 조각 고쳐쓰기 결과 = **그 조각을 대신할 텍스트만** + 메타 (노트 전문이 아니다)
#[derive(Debug, Serialize)]
pub struct NoteEditResult {
    pub text: String,
    pub meta: MetaOut,
}

/// 인라인 질문 답변 결과 = 짧은 답변 텍스트 + 메타
#[derive(Debug, Serialize)]
pub struct NoteAskResult {
    pub answer: String,
    pub meta: MetaOut,
}

/// DDL → ERD 변환 결과 = mermaid 소스 + 메타
#[derive(Debug, Serialize)]
pub struct ErdResult {
    pub mermaid: String,
    pub meta: MetaOut,
}

/// 앱 공용 에러 봉투 (AI 뿐 아니라 백업·휴지통 등 Rust 커맨드 전반이 쓴다).
///
/// **문구는 프론트가 만든다.** `code` 로 분기해 `lib/errors.ts` 가 UI 언어로 번역하므로,
/// 여기 `message` 는 번역이 없는 코드용 폴백 + 로그용이다. 새 에러를 추가하면 반드시
/// `lib/errors.ts` 와 `messages/common.ts` 에 같은 code 를 넣어야 한다 —
/// 안 넣으면 영어 UI 에서 이 한국어 message 가 그대로 노출된다.
///
/// `detail` 은 문구에 끼울 가변부만 담는다(프로그램 경로·초 수·OS 에러 텍스트).
/// message 에 섞어 쓰면 프론트가 다시 파싱해야 하므로 분리한다.
#[derive(Debug, Serialize)]
pub struct AiError {
    pub code: String,
    pub message: String,
    pub detail: Option<String>,
}

impl AiError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            detail: None,
        }
    }

    /// 번역 문구에 끼울 가변부를 함께 담는다 (`{detail}` 자리표시자로 들어간다)
    pub fn detailed(
        code: &str,
        message: impl Into<String>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            detail: Some(detail.into()),
        }
    }
}

// ---- 봉투 / 계약 파싱 타입 ----

#[derive(Deserialize)]
struct Envelope {
    #[serde(default)]
    is_error: bool,
    subtype: Option<String>,
    /// `max_tokens` 면 출력이 상한에서 잘린 것 — 프론트가 경고와 '이어서 쓰기'를 띄운다
    stop_reason: Option<String>,
    result: Option<String>,
    session_id: Option<String>,
    total_cost_usd: Option<f64>,
    duration_ms: Option<i64>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Usage {
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
}

#[derive(Deserialize)]
struct Contract {
    title: String,
    summary: String,
    detail_markdown: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default = "default_conf")]
    confidence_suggestion: u8,
    #[serde(default)]
    source_excerpt: Option<String>,
}

fn default_conf() -> u8 {
    1
}

/// 최외곽 코드펜스만 제거(detail_markdown 안의 예시 코드블록은 건드리지 않도록 전체 문자열 기준).
pub(crate) fn strip_outer_fence(s: &str) -> &str {
    let t = s.trim();
    if let Some(rest) = t.strip_prefix("```") {
        // 첫 줄(언어 태그 가능)을 버리고, 끝의 ``` 제거
        if let Some(nl) = rest.find('\n') {
            let body = &rest[nl + 1..];
            if let Some(end) = body.rfind("```") {
                return body[..end].trim();
            }
        }
    }
    t
}

#[cfg_attr(feature = "tauri", tauri::command)]
pub async fn ai_generate(
    transcript: String,
    instruction: Option<String>,
    model: Option<String>,
    cli_path: Option<String>,
    provider: Option<String>,
    timeout_secs: Option<u64>,
    lang: Option<String>,
) -> Result<GenerateResult, AiError> {
    if transcript.trim().chars().count() < MIN_INPUT_CHARS {
        return Err(AiError::new(
            "EMPTY_TRANSCRIPT",
            "입력이 너무 짧습니다. 대화 원문을 붙여넣어 주세요.",
        ));
    }

    let kind = provider_kind(provider.as_deref());
    let program =
        cli_path.filter(|p| !p.is_empty()).unwrap_or_else(|| default_binary(kind).to_string());
    let model = resolve_model(kind, model);
    let dur = Duration::from_secs(timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS));

    // 사용자 지시문이 있으면 원문 앞에 섹션으로 덧붙인다 (시스템 프롬프트가 이를 최우선 반영).
    let input = match instruction.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(instr) => format!("[사용자 추가 지시]\n{instr}\n\n[대화 원문]\n{transcript}"),
        None => transcript,
    };

    run_concept_note(kind, program, model, dur, &sys(SYSTEM_PROMPT, lang.as_deref()), input).await
}

/// 이미 정리된 노트 + 사용자 프롬프트 → 보강된 노트(JSON).
/// 원문 요약(ai_generate)과 파이프라인은 같지만, 입력 구성과 시스템 프롬프트만 다르다.
#[cfg_attr(feature = "tauri", tauri::command)]
pub async fn ai_augment(
    title: String,
    summary: String,
    tags: Vec<String>,
    markdown: String,
    instruction: String,
    model: Option<String>,
    cli_path: Option<String>,
    provider: Option<String>,
    timeout_secs: Option<u64>,
    lang: Option<String>,
) -> Result<GenerateResult, AiError> {
    let instr = instruction.trim();
    if instr.is_empty() {
        return Err(AiError::new(
            "EMPTY_INSTRUCTION",
            "보강 지시를 입력해 주세요.",
        ));
    }
    if markdown.trim().is_empty() {
        return Err(AiError::new(
            "EMPTY_NOTE_BODY",
            "보강할 노트 본문이 비어 있습니다.",
        ));
    }

    let kind = provider_kind(provider.as_deref());
    let program =
        cli_path.filter(|p| !p.is_empty()).unwrap_or_else(|| default_binary(kind).to_string());
    let model = resolve_model(kind, model);
    let dur = Duration::from_secs(timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS));

    let tags_line = tags.join(", ");
    let input = format!(
        "[보강 요청]\n{instr}\n\n[현재 노트]\n제목: {title}\n요약: {summary}\n태그: {tags_line}\n\n[현재 상세 노트 (Markdown)]\n{markdown}"
    );

    run_concept_note(kind, program, model, dur, &sys(AUGMENT_SYSTEM_PROMPT, lang.as_deref()), input).await
}

/// 필기노트 작성/보강: 자유 형식 마크다운 + 지시 → 완성본(raw 마크다운).
/// 개념 정리(ai_generate)와 달리 JSON 계약을 파싱하지 않는다 — 봉투 .result 를 그대로 본문으로.
/// 빈 본문 허용(그 경우 요청 주제로 처음부터 작성).
#[cfg_attr(feature = "tauri", tauri::command)]
pub async fn ai_note_compose(
    title: String,
    markdown: String,
    instruction: String,
    model: Option<String>,
    cli_path: Option<String>,
    provider: Option<String>,
    timeout_secs: Option<u64>,
    lang: Option<String>,
) -> Result<NoteComposeResult, AiError> {
    let instr = instruction.trim();
    if instr.is_empty() {
        return Err(AiError::new("EMPTY_INSTRUCTION", "작성 지시를 입력해 주세요."));
    }

    let kind = provider_kind(provider.as_deref());
    let program =
        cli_path.filter(|p| !p.is_empty()).unwrap_or_else(|| default_binary(kind).to_string());
    let model = resolve_model(kind, model);
    let dur = Duration::from_secs(timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS));

    let body = markdown.trim();
    let body = if body.is_empty() { "(비어 있음)" } else { body };
    let input = format!(
        "[작성 요청]\n{instr}\n\n[현재 노트]\n제목: {title}\n\n[현재 본문 (Markdown)]\n{body}"
    );

    let (result_str, meta) =
        run_provider_text(kind, program, model, dur, &sys(&note_prompt(NOTE_SYSTEM_PROMPT), lang.as_deref()), input)
            .await?;

    // 전체를 감싼 코드펜스만 벗기고(본문 내부 코드블록은 보존) 그대로 마크다운 본문으로 사용
    let md = strip_outer_fence(&result_str).trim().to_string();
    if md.is_empty() {
        return Err(AiError::new(
            "AI_BAD_CONTRACT",
            "생성된 노트 내용이 비어 있습니다. 다시 시도해 주세요.",
        ));
    }

    Ok(NoteComposeResult { markdown: md, meta })
}

/// 필기노트 작성/보강 (스트리밍). 생성 텍스트 델타를 on_delta 채널로 실시간 전송하고,
/// 최종 결과는 stream-json 의 마지막 `result` 봉투(.result)에서 확정한다(신뢰 소스).
#[cfg_attr(feature = "tauri", tauri::command)]
pub async fn ai_note_compose_stream(
    title: String,
    markdown: String,
    instruction: String,
    model: Option<String>,
    cli_path: Option<String>,
    provider: Option<String>,
    timeout_secs: Option<u64>,
    lang: Option<String>,
    // 참고 폴더 — AI 가 읽기 전용으로 살펴보고 쓴다. 프론트는 폴더가 있으면 timeout_secs 도 늘려 보낸다.
    ref_dirs: Option<Vec<String>>,
    on_delta: Channel<String>,
    // 도구 호출(파일 읽기·검색) 진행 — 긴 실행이 멈춘 것처럼 보이지 않게 프론트가 한 줄로 보인다
    on_activity: Channel<Activity>,
    // 초안 폴더의 현재 내용(절 파일들을 이어 붙인 전문) — 파일이 늘어날 때마다 통째로 보낸다(교체 의미)
    on_draft: Channel<String>,
    cancel_key: Option<String>,
) -> Result<NoteComposeResult, AiError> {
    let instr = instruction.trim();
    if instr.is_empty() {
        return Err(AiError::new("EMPTY_INSTRUCTION", "작성 지시를 입력해 주세요."));
    }

    let kind = provider_kind(provider.as_deref());
    let program =
        cli_path.filter(|p| !p.is_empty()).unwrap_or_else(|| default_binary(kind).to_string());
    let model = resolve_model(kind, model);
    let dur = Duration::from_secs(timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS));

    let body = markdown.trim();
    let body = if body.is_empty() { "(비어 있음)" } else { body };
    let dirs = clean_ref_dirs(ref_dirs);

    // 전문은 파일로 받는다 — 절마다 한 파일. 한 응답의 출력 상한에 긴 노트가 잘리던 문제의 구조적 해법
    // (context/note-draft-files.md). 폴더는 이 실행에서만 쓰고 결과를 읽은 뒤 바로 지운다.
    let draft = make_draft_dir()?;
    let draft_str = draft.to_string_lossy().to_string();
    let input = format!(
        "[작성 요청]\n{instr}\n\n[현재 노트]\n제목: {title}\n\n[현재 본문 (Markdown)]\n{body}{}\n\n[초안 폴더]\n{draft_str}",
        ref_dirs_section(&dirs)
    );
    let system = format!("{}\n\n{NOTE_DRAFT_FILES_PROMPT}", note_prompt(NOTE_SYSTEM_PROMPT));

    // 파일이 늘어나는 동안 전문 스냅샷을 흘린다 — 스트림 텍스트 대신 이것이 실시간 미리보기다
    let poll_dir = draft.clone();
    let poll_ch = on_draft.clone();
    let poller = tokio::spawn(async move {
        let mut last = String::new();
        loop {
            tokio::time::sleep(Duration::from_millis(800)).await;
            if let Some(t) = read_draft_files(&poll_dir).await {
                if t != last {
                    let _ = poll_ch.send(t.clone());
                    last = t;
                }
            }
        }
    });

    let run = run_note_provider(
        kind,
        program,
        model,
        dur,
        &sys(&system, lang.as_deref()),
        input,
        &dirs,
        Some(&draft_str),
        &on_delta,
        &on_activity,
        cancel_key.as_deref(),
    )
    .await;
    poller.abort();

    let files = read_draft_files(&draft).await;
    let _ = tokio::fs::remove_dir_all(&draft).await;
    let (reply, mut meta) = run?;

    let md = match files {
        Some(text) => {
            let _ = on_draft.send(text.clone());
            // 파일은 응답 상한과 무관하다. 대신 마무리 신호(DONE)가 없으면 다 쓰지 못한 것으로 보고 경고를 띄운다
            meta.truncated = !reply.contains("DONE");
            meta.continued = false;
            text
        }
        // 모델이 파일 지시를 따르지 않고 본문을 그대로 출력한 경우 — 예전 경로로 받아 준다
        None => strip_outer_fence(&reply).trim().to_string(),
    };
    if md.is_empty() {
        return Err(AiError::new(
            "AI_BAD_CONTRACT",
            "생성된 노트 내용이 비어 있습니다. 다시 시도해 주세요.",
        ));
    }

    Ok(NoteComposeResult { markdown: md, meta })
}

/// 노트의 **한 조각만** 고쳐 쓴다 (스트리밍). 노트 전문은 참고 입력으로만 들어가고,
/// 출력은 그 조각을 대신할 텍스트뿐이다 — 프론트가 원래 자리에 끼운다.
///
/// 전문 재작성(`ai_note_compose_stream`)과 나뉘어 있는 이유는 비용이다: 출력은 순차 생성이라
/// 길이가 곧 대기 시간인데, 오타 하나를 고칠 때도 41KB 노트를 다시 타이핑하면 수 분이 걸린다.
/// 조각만 받으면 같은 수정이 초 단위로 끝난다.
#[cfg_attr(feature = "tauri", tauri::command)]
#[allow(clippy::too_many_arguments)]
pub async fn ai_note_edit_span(
    title: String,
    markdown: String,
    span: String,
    instruction: String,
    // span_kind: "section" | 그 외(선택 영역) — 프롬프트가 조각의 성격을 알아야 제목 줄을 지킨다
    span_kind: Option<String>,
    model: Option<String>,
    cli_path: Option<String>,
    provider: Option<String>,
    timeout_secs: Option<u64>,
    lang: Option<String>,
    ref_dirs: Option<Vec<String>>,
    on_delta: Channel<String>,
    on_activity: Channel<Activity>,
    cancel_key: Option<String>,
) -> Result<NoteEditResult, AiError> {
    let instr = instruction.trim();
    if instr.is_empty() {
        return Err(AiError::new("EMPTY_INSTRUCTION", "수정 지시를 입력해 주세요."));
    }
    let span = span.trim();
    if span.is_empty() {
        return Err(AiError::new("EMPTY_SELECTION", "고쳐 쓸 부분이 비어 있습니다."));
    }

    let kind = provider_kind(provider.as_deref());
    let program =
        cli_path.filter(|p| !p.is_empty()).unwrap_or_else(|| default_binary(kind).to_string());
    let model = resolve_model(kind, model);
    let dur = Duration::from_secs(timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS));

    // 알 수 없는 값이 와도 조각 그대로 고치는 쪽(선택 영역)이 안전하다 — 제목 규칙만 안 붙는다
    let span_kind = match span_kind.as_deref() {
        Some("section") => "절 전체",
        _ => "선택 영역",
    };
    let body = markdown.trim();
    let body = if body.is_empty() { "(비어 있음)" } else { body };
    let dirs = clean_ref_dirs(ref_dirs);
    let input = format!(
        "[수정 지시]\n{instr}\n\n[대상 종류]\n{span_kind}\n\n[선택한 부분]\n{span}\n\n\
         [노트 전체]\n제목: {title}\n\n{body}{}",
        ref_dirs_section(&dirs)
    );

    let (result_str, meta) = run_note_provider(
        kind,
        program,
        model,
        dur,
        &sys(&note_prompt(NOTE_EDIT_SYSTEM_PROMPT), lang.as_deref()),
        input,
        &dirs,
        None,
        &on_delta,
        &on_activity,
        cancel_key.as_deref(),
    )
    .await?;

    let text = strip_outer_fence(&result_str).trim().to_string();
    if text.is_empty() {
        return Err(AiError::new(
            "AI_BAD_CONTRACT",
            "고쳐 쓴 내용이 비어 있습니다. 다시 시도해 주세요.",
        ));
    }

    Ok(NoteEditResult { text, meta })
}

/// 후속 질문에 실어 보내는 이전 문답 한 쌍 (프론트 사이드카의 스레드에서 옴)
#[derive(Debug, Deserialize)]
pub struct AskExchange {
    pub question: String,
    pub answer: String,
}

/// 필기노트 인라인 질문: 선택 문장 + 질문 (+ 이전 문답) + 노트 문맥 → 짧은 답변(raw 텍스트).
#[cfg_attr(feature = "tauri", tauri::command)]
pub async fn ai_note_ask(
    selection: String,
    question: String,
    note_markdown: String,
    history: Option<Vec<AskExchange>>,
    // 있으면 '새 질문'이 아니라 **이 답변을 고쳐 쓰는' 요청이다 — question 이 지시문이 된다
    revise: Option<String>,
    model: Option<String>,
    cli_path: Option<String>,
    provider: Option<String>,
    timeout_secs: Option<u64>,
    lang: Option<String>,
) -> Result<NoteAskResult, AiError> {
    let q = question.trim();
    if q.is_empty() {
        return Err(AiError::new("EMPTY_QUESTION", "질문을 입력해 주세요."));
    }
    let sel = selection.trim();
    if sel.is_empty() {
        return Err(AiError::new("EMPTY_SELECTION", "선택한 문장이 비어 있습니다."));
    }

    let kind = provider_kind(provider.as_deref());
    let program =
        cli_path.filter(|p| !p.is_empty()).unwrap_or_else(|| default_binary(kind).to_string());
    let model = resolve_model(kind, model);
    let dur = Duration::from_secs(timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS));

    let note = note_markdown.trim();
    let note = if note.is_empty() { "(비어 있음)" } else { note };
    let mut input = format!("[질문]\n{q}\n\n[선택한 부분]\n{sel}\n\n");
    if let Some(hist) = history.as_deref().filter(|h| !h.is_empty()) {
        input.push_str("[이전 문답]\n");
        for turn in hist {
            input.push_str(&format!(
                "Q: {}\nA: {}\n\n",
                turn.question.trim(),
                turn.answer.trim()
            ));
        }
    }
    if let Some(prev) = revise.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        input.push_str(&format!("[고쳐 쓸 답변]\n{prev}\n\n"));
    }
    input.push_str(&format!("[노트 전체 (Markdown)]\n{note}"));

    let (result_str, meta) =
        run_provider_text(kind, program, model, dur, &sys(ASK_SYSTEM_PROMPT, lang.as_deref()), input).await?;

    let answer = strip_outer_fence(&result_str).trim().to_string();
    if answer.is_empty() {
        return Err(AiError::new(
            "AI_BAD_CONTRACT",
            "답변이 비어 있습니다. 다시 시도해 주세요.",
        ));
    }

    Ok(NoteAskResult { answer, meta })
}

/// '오늘 후보' 한 건 — 아직 할 일이 아니다. 받아들이면 그때 todos 행이 된다.
#[derive(Debug, Serialize, Deserialize)]
pub struct TodoSuggestion {
    pub text: String,
    /// 어디서 봤나 (overdue | anytime | note)
    pub source: String,
    /// **왜 오늘인가** — 할 일을 되풀이한 말이면 쓸모가 없다
    pub why: String,
}

#[derive(Debug, Deserialize)]
struct SuggestContract {
    items: Vec<TodoSuggestion>,
}

#[derive(Debug, Serialize)]
pub struct TodoSuggestResult {
    pub items: Vec<TodoSuggestion>,
    pub meta: MetaOut,
}

/// 오늘 챙길 것 고르기 — **오늘 해야 하는데 목록에 없는 것**을 찾는다.
/// 재료는 리포트가 쓰는 수집기와 같다(report_collect): 저장소 이벤트와 AI 세션.
/// 둘 다 `gh` CLI 와 로컬 세션 파일을 읽는 Rust 쪽이라 MCP 커넥터 없이 동작한다.
/// 여기서 도구는 열지 않는다 — 재료는 이미 앱이 모아서 넘긴다.
#[cfg_attr(feature = "tauri", tauri::command)]
pub async fn ai_todo_suggest(
    // 오늘 날짜('YYYY-MM-DD') — MCP 수집 지시가 '어느 날의 활동'인지 말하는 데 쓴다
    date: String,
    today: String,
    overdue: String,
    anytime: String,
    // 오늘 실제로 움직인 것 — 저장소 이벤트, 리뷰 요청, AI 세션. 후보는 여기서 나온다
    activity: String,
    // 설정에서 켜 둔 MCP 소스(Slack·Notion 등). 있으면 claude 가 그 서버 도구를 직접 불러
    // 오늘의 움직임을 더 긁는다. 없으면 위 activity 만으로 고른다.
    mcp_sources: Option<Vec<crate::report::McpSource>>,
    model: Option<String>,
    cli_path: Option<String>,
    provider: Option<String>,
    timeout_secs: Option<u64>,
    lang: Option<String>,
) -> Result<TodoSuggestResult, AiError> {
    // 볼 게 없으면 CLI 를 깨우지 않는다 — 빈 목록을 받으려고 몇십 초를 쓸 이유가 없다
    if overdue.trim().is_empty() && anytime.trim().is_empty() && activity.trim().is_empty() {
        return Err(AiError::new(
            "NOTHING_TO_SUGGEST",
            "고를 거리가 없습니다. 밀린 일도, 내려놓은 일도, 최근 기록도 비어 있어요.",
        ));
    }

    let kind = provider_kind(provider.as_deref());
    let program =
        cli_path.filter(|p| !p.is_empty()).unwrap_or_else(|| default_binary(kind).to_string());
    let model = resolve_model(kind, model);
    let dur = Duration::from_secs(timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS));

    let section = |name: &str, body: &str| {
        let b = body.trim();
        format!("[{name}]\n{}\n\n", if b.is_empty() { "(없음)" } else { b })
    };
    let mut input = format!(
        "{}{}{}{}",
        section("Today", &today),
        section("Overdue", &overdue),
        section("Anytime", &anytime),
        section("Activity", &activity),
    );

    // MCP 는 claude 에서만. 서버 통째로 allow 하고 **쓰기 도구는 deny 로 실제로 막는다** —
    // 리포트와 같은 정책이다(report::mcp_deny_tools). 여기 입력에도 남이 쓴 텍스트가 섞이므로
    // 프롬프트 지시만으로는 부족하다는 판단이 그대로 적용된다.
    let mut extra_args: Vec<String> = Vec::new();
    let mut mcp = mcp_sources.unwrap_or_default();
    if kind == ProviderKind::Claude && !mcp.is_empty() {
        input.push_str(&crate::report::mcp_instructions(&date, &mut mcp));
        let prefixes: Vec<String> =
            mcp.iter().map(|m| crate::report::mcp_tool_prefix(&m.server)).collect();
        extra_args.push("--allowedTools".into());
        extra_args.push(prefixes.join(","));
        extra_args.push("--disallowedTools".into());
        extra_args.push(crate::report::mcp_deny_tools(&prefixes).join(","));
        extra_args.push("--permission-mode".into());
        extra_args.push("dontAsk".into());
    }

    let (result_str, meta) = run_provider_text_with(
        kind,
        program,
        model,
        dur,
        &sys(TODO_SUGGEST_PROMPT, lang.as_deref()),
        input,
        &extra_args,
    )
    .await?;

    let contract: SuggestContract = serde_json::from_str(strip_outer_fence(&result_str))
        .map_err(|e| AiError::new("AI_BAD_CONTRACT", format!("후보(JSON) 파싱 실패: {e}")))?;

    // 빈 목록은 정상이다 — 조용한 날의 정직한 답이라 에러로 올리지 않는다.
    // 다만 글자가 빠진 항목은 화면에 빈 줄로 남으므로 여기서 걷는다.
    let items: Vec<TodoSuggestion> = contract
        .items
        .into_iter()
        .map(|i| TodoSuggestion {
            text: i.text.trim().to_string(),
            source: i.source.trim().to_string(),
            why: i.why.trim().to_string(),
        })
        .filter(|i| !i.text.is_empty())
        .take(5)
        .collect();

    Ok(TodoSuggestResult { items, meta })
}

/// 다이어그램 탭: 스키마 DDL → ERD mermaid 소스 (스트리밍).
/// 노트 작성과 같은 raw 텍스트 경로 — 큰 mermaid 소스를 JSON 문자열에 담는 이중 파싱을 피한다.
/// current(에디터에 열려 있는 기존 소스)를 주면 그 문법·구성을 이어받아 확장한다.
#[cfg_attr(feature = "tauri", tauri::command)]
pub async fn ai_erd_generate_stream(
    ddl: String,
    instruction: Option<String>,
    current: Option<String>,
    model: Option<String>,
    cli_path: Option<String>,
    provider: Option<String>,
    timeout_secs: Option<u64>,
    lang: Option<String>,
    on_delta: Channel<String>,
    cancel_key: Option<String>,
) -> Result<ErdResult, AiError> {
    if ddl.trim().chars().count() < MIN_INPUT_CHARS {
        return Err(AiError::new(
            "EMPTY_DDL",
            "스키마 DDL 을 붙여넣어 주세요.",
        ));
    }

    let kind = provider_kind(provider.as_deref());
    let program =
        cli_path.filter(|p| !p.is_empty()).unwrap_or_else(|| default_binary(kind).to_string());
    let model = resolve_model(kind, model);
    let dur = Duration::from_secs(timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS));

    let mut input = String::new();
    if let Some(instr) = instruction.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        input.push_str(&format!("[추가 지시]\n{instr}\n\n"));
    }
    if let Some(cur) = current.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        input.push_str(&format!("[현재 다이어그램 (Mermaid)]\n{cur}\n\n"));
    }
    input.push_str(&format!("[스키마 DDL]\n{}", ddl.trim()));

    let (result_str, meta) = stream_provider_result(
        kind, program, model, dur, &sys(ERD_SYSTEM_PROMPT, lang.as_deref()), input,
        &[], &on_delta, cancel_key.as_deref(),
    ).await?;

    // 전체를 감싼 ```mermaid 펜스만 벗긴다 (mermaid 소스 안에는 코드펜스가 없다)
    let mermaid = strip_outer_fence(&result_str).trim().to_string();
    if mermaid.is_empty() {
        return Err(AiError::new(
            "AI_BAD_CONTRACT",
            "생성된 다이어그램이 비어 있습니다. 다시 시도해 주세요.",
        ));
    }

    Ok(ErdResult { mermaid, meta })
}

// ---- 참고 폴더 · 진행(활동) ----

/// 진행 중 도구 호출 한 건 — 프론트가 "무엇을 읽고 있나"로 바꿔 보여 준다. 참고 폴더를 훑는 실행은
/// 몇 분씩 걸리는데, 텍스트 델타가 오기 전까지는 화면이 멈춘 것처럼 보였다.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Activity {
    /// 도구 이름 — claude: Read/Glob/Grep…, codex: "command"(셸 실행)·"search"(웹 검색)·MCP 도구명
    pub tool: String,
    /// 대상 — 파일 경로·검색 패턴·명령 등. 도구마다 입력 키가 달라 있는 것을 고른다
    pub target: Option<String>,
}

/// 참고 폴더 목록 정리 — 공백 제거, 빈 값·중복 제거(순서 유지)
fn clean_ref_dirs(dirs: Option<Vec<String>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for d in dirs.unwrap_or_default() {
        let t = d.trim();
        if !t.is_empty() && !out.iter().any(|x| x == t) {
            out.push(t.to_string());
        }
    }
    out
}

/// stdin 입력 끝에 붙는 참고 폴더 절 — 접근 권한은 CLI 인자가 주고, 여기는 모델에게 "어디를 보라"를 말한다
fn ref_dirs_section(dirs: &[String]) -> String {
    if dirs.is_empty() {
        return String::new();
    }
    let list: Vec<String> = dirs.iter().map(|d| format!("- {d}")).collect();
    format!("\n\n[참고 폴더]\n{}", list.join("\n"))
}

/// 참고 폴더·초안 폴더가 붙은 claude 실행의 인자. 읽기 도구(Read/Glob/Grep)는 열고, 쓰기는 **초안 폴더 한 곳**에만
/// `Edit(//경로/**)`·`Write(//경로/**)` 규칙으로 연다 — 규칙의 `//` 는 파일시스템 루트 기준 절대경로다(실측: 폴더 안은
/// 써지고 밖은 permission_denials 로 막힌다). Bash·웹·노트북은 묻지 않고 거부(dontAsk); 초안 폴더가 없으면 Edit/Write 도
/// 거부한다. 폴더가 하나도 없으면 빈 벡터 — 기존 실행과 한 글자도 다르지 않게.
fn claude_tool_args(ref_dirs: &[String], write_dir: Option<&str>) -> Vec<String> {
    if ref_dirs.is_empty() && write_dir.is_none() {
        return Vec::new();
    }
    let mut v: Vec<String> = Vec::new();
    for d in ref_dirs.iter().map(String::as_str).chain(write_dir) {
        v.push("--add-dir".into());
        v.push(d.to_string());
    }
    let mut allowed: Vec<String> = vec!["Read".into(), "Glob".into(), "Grep".into()];
    let mut denied: Vec<&str> = vec!["Bash", "WebFetch", "WebSearch", "NotebookEdit"];
    match write_dir {
        Some(dir) => {
            let pat = format!("/{}/**", dir.trim_end_matches('/'));
            allowed.push(format!("Edit({pat})"));
            allowed.push(format!("Write({pat})"));
        }
        None => {
            denied.push("Edit");
            denied.push("Write");
        }
    }
    v.push("--allowedTools".into());
    v.push(allowed.join(","));
    v.push("--disallowedTools".into());
    v.push(denied.join(","));
    v.push("--permission-mode".into());
    v.push("dontAsk".into());
    v
}

/// 참고 폴더만 붙은 실행(부분 수정 등) — 읽기 전용
fn claude_ref_dir_args(dirs: &[String]) -> Vec<String> {
    claude_tool_args(dirs, None)
}

/// 초안 폴더: `$TMPDIR/amber-ai/draft-<pid>-<nanos>`. realpath 로 확정한다 — 권한 규칙은 CLI 가 정규화한 경로와
/// 비교하므로 macOS 의 /var → /private/var 링크를 풀어 둬야 맞는다. 하루 지난 초안(비정상 종료 잔재)은 이때 치운다.
fn make_draft_dir() -> Result<PathBuf, AiError> {
    let base = std::env::temp_dir().join("amber-ai");
    sweep_old_drafts(&base);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = base.join(format!("draft-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir)
        .map_err(|e| AiError::detailed("DRAFT_DIR", "초안 폴더를 만들 수 없습니다.", e.to_string()))?;
    std::fs::canonicalize(&dir)
        .map_err(|e| AiError::detailed("DRAFT_DIR", "초안 폴더 경로를 확정할 수 없습니다.", e.to_string()))
}

fn sweep_old_drafts(base: &Path) {
    let Ok(entries) = std::fs::read_dir(base) else { return };
    let day = Duration::from_secs(24 * 3600);
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .map(|age| age > day)
            .unwrap_or(false);
        if old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// 초안 폴더의 `*.md` 를 이름순으로 이어 붙인다(00.md, 01.md, 03a.md, 03b.md …). 없거나 전부 비었으면 None
async fn read_draft_files(dir: &Path) -> Option<String> {
    let mut rd = tokio::fs::read_dir(dir).await.ok()?;
    let mut parts: Vec<(String, String)> = Vec::new();
    while let Ok(Some(e)) = rd.next_entry().await {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.ends_with(".md") {
            continue;
        }
        if let Ok(text) = tokio::fs::read_to_string(e.path()).await {
            parts.push((name, text));
        }
    }
    let joined = join_drafts(parts);
    if joined.is_empty() { None } else { Some(joined) }
}

/// 이름순 정렬 + 빈 파일 제외 + 빈 줄로 연결 (순수 — 정렬 규칙이 곧 문서 순서라 테스트한다)
fn join_drafts(mut parts: Vec<(String, String)>) -> String {
    parts.sort_by(|a, b| a.0.cmp(&b.0));
    parts
        .into_iter()
        .map(|(_, c)| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// claude `assistant` 메시지의 tool_use 블록 → Activity. 대상은 도구마다 다른 입력 키에서 고른다
/// (Read=file_path · Glob/Grep=pattern · Bash=command · WebFetch=url · LS=path).
fn activity_from_tool_use(block: &serde_json::Value) -> Option<Activity> {
    if block.get("type").and_then(|t| t.as_str()) != Some("tool_use") {
        return None;
    }
    let tool = block.get("name").and_then(|n| n.as_str())?.to_string();
    let input = block.get("input");
    let target = ["file_path", "pattern", "command", "query", "url", "path", "notebook_path"]
        .iter()
        .find_map(|k| {
            input
                .and_then(|i| i.get(*k))
                .and_then(|v| v.as_str())
                .map(String::from)
        });
    Some(Activity { tool, target })
}

/// codex `exec --json` 의 한 줄을 앱이 알아야 할 것으로만 줄인다
#[derive(Debug, PartialEq)]
enum CodexEv {
    Activity(Activity),
    /// 최종 답변(agent_message). 여러 개면 마지막 것이 답이다
    Message(String),
    Error(String),
    Usage { input: Option<i64>, output: Option<i64> },
    Other,
}

fn codex_event(v: &serde_json::Value) -> CodexEv {
    let ty = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
    match ty {
        "error" => CodexEv::Error(
            v.get("message").and_then(|m| m.as_str()).unwrap_or("").to_string(),
        ),
        "turn.failed" => CodexEv::Error(
            v.pointer("/error/message")
                .and_then(|m| m.as_str())
                .unwrap_or("turn failed")
                .to_string(),
        ),
        "turn.completed" => CodexEv::Usage {
            input: v.pointer("/usage/input_tokens").and_then(|n| n.as_i64()),
            output: v.pointer("/usage/output_tokens").and_then(|n| n.as_i64()),
        },
        "item.started" | "item.completed" => {
            let Some(item) = v.get("item") else {
                return CodexEv::Other;
            };
            let kind = item.get("type").and_then(|t| t.as_str()).unwrap_or("");
            let s = |k: &str| item.get(k).and_then(|x| x.as_str()).map(String::from);
            match (ty, kind) {
                // 명령·검색은 시작 시점에 보이는 게 목적이지만, 버전에 따라 completed 만 올 수 있어 둘 다 받는다
                (_, "command_execution") => CodexEv::Activity(Activity {
                    tool: "command".into(),
                    target: s("command"),
                }),
                (_, "web_search") => CodexEv::Activity(Activity {
                    tool: "search".into(),
                    target: s("query"),
                }),
                // 추론 블록의 시작/끝 = 생각 중 / 생각 끝 (claude 의 thinking 블록과 같은 뜻)
                ("item.started", "reasoning") => CodexEv::Activity(Activity {
                    tool: "thinking".into(),
                    target: None,
                }),
                ("item.completed", "reasoning") => CodexEv::Activity(Activity {
                    tool: "thought".into(),
                    target: None,
                }),
                ("item.started", "mcp_tool_call") => CodexEv::Activity(Activity {
                    tool: s("tool").unwrap_or_else(|| "mcp".into()),
                    target: s("server"),
                }),
                ("item.completed", "agent_message") => {
                    s("text").map(CodexEv::Message).unwrap_or(CodexEv::Other)
                }
                ("item.completed", "error") => CodexEv::Error(s("message").unwrap_or_default()),
                _ => CodexEv::Other,
            }
        }
        _ => CodexEv::Other,
    }
}

/// codex `exec --json`: 이벤트 JSONL 을 줄 단위로 읽어 셸 실행 등은 on_activity 로, 최종 agent_message 는
/// 끝나고 한 번에 on_delta 로 보낸다(codex 는 본문 토큰 스트리밍이 없다). 샌드박스는 read-only 로 고정 —
/// 참고 폴더는 읽기만 한다. 첫 폴더가 작업 루트(-C)가 되고 나머지는 프롬프트의 [참고 폴더] 로만 알린다
/// (`--add-dir` 는 codex 에선 쓰기 허용이라 쓰지 않는다).
async fn stream_codex_result(
    program: String,
    model: String,
    dur: Duration,
    system_prompt: &str,
    input: String,
    ref_dirs: &[String],
    // 초안 폴더(전문 작성) — 있으면 그곳이 작업 루트가 되고 샌드박스는 workspace-write(그 폴더만 쓰기)
    write_dir: Option<&str>,
    on_delta: &Channel<String>,
    on_activity: &Channel<Activity>,
    cancel_key: Option<&str>,
) -> Result<(String, MetaOut), AiError> {
    let combined = format!("[지시사항 — 반드시 그대로 따를 것]\n{system_prompt}\n\n{input}");
    let started = std::time::Instant::now();

    let mut cmd = crate::shellenv::command(&program).await;
    cmd.args(["exec", "-", "--json", "--ephemeral", "--skip-git-repo-check", "--sandbox"]);
    match write_dir {
        // 초안 폴더가 작업 루트: 그 안만 쓸 수 있고 읽기는 어디든(참고 폴더는 프롬프트의 [참고 폴더] 로 알린다)
        Some(dir) => {
            cmd.arg("workspace-write");
            cmd.args(["-C", dir]);
        }
        None => {
            cmd.arg("read-only");
            if let Some(root) = ref_dirs.first() {
                cmd.args(["-C", root]);
            }
        }
    }
    if !model.is_empty() {
        cmd.args(["-m", &model]);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AiError::detailed(
                    "AI_NOT_FOUND",
                    format!("AI CLI 를 찾을 수 없습니다: {program}"),
                    program.clone(),
                )
            } else {
                AiError::detailed("SPAWN_ERROR", e.to_string(), e.to_string())
            }
        })?;
    let _live = LiveGuard::new(cancel_key, child.id());

    {
        let mut stdin = child.stdin.take().expect("stdin piped");
        stdin
            .write_all(combined.as_bytes())
            .await
            .map_err(|e| AiError::detailed("STDIN_ERROR", e.to_string(), e.to_string()))?;
        let _ = stdin.shutdown().await;
    }
    let stderr = child.stderr.take().expect("stderr piped");
    let mut stderr_task = tokio::spawn(async move {
        let mut buf = String::new();
        let _ = BufReader::new(stderr).read_to_string(&mut buf).await;
        buf
    });

    let stdout = child.stdout.take().expect("stdout piped");
    let mut lines = BufReader::new(stdout).lines();
    let mut message: Option<String> = None;
    let mut failure: Option<String> = None;
    let mut usage: (Option<i64>, Option<i64>) = (None, None);

    let read_loop = async {
        while let Some(line) = lines
            .next_line()
            .await
            .map_err(|e| AiError::detailed("WAIT_ERROR", e.to_string(), e.to_string()))?
        {
            let v: serde_json::Value = match serde_json::from_str(line.trim()) {
                Ok(v) => v,
                Err(_) => continue,
            };
            match codex_event(&v) {
                CodexEv::Activity(a) => {
                    let _ = on_activity.send(a);
                }
                CodexEv::Message(t) => message = Some(t),
                CodexEv::Error(m) => failure = Some(m),
                CodexEv::Usage { input, output } => usage = (input, output),
                CodexEv::Other => {}
            }
        }
        Ok::<(), AiError>(())
    };
    match timeout(dur, read_loop).await {
        Err(_) => {
            let _ = child.start_kill();
            return Err(AiError::detailed(
                "AI_TIMEOUT",
                format!("{}초 안에 응답이 없습니다.", dur.as_secs()),
                dur.as_secs().to_string(),
            ));
        }
        Ok(r) => r?,
    }
    let post = Duration::from_secs(POST_STREAM_WAIT_SECS);
    if timeout(post, child.wait()).await.is_err() {
        let _ = child.start_kill();
    }
    let errbuf = match timeout(post, &mut stderr_task).await {
        Ok(r) => r.unwrap_or_default(),
        Err(_) => {
            stderr_task.abort();
            String::new()
        }
    };

    let text = match (message, failure) {
        (Some(t), _) if !t.trim().is_empty() => t,
        (_, Some(reason)) => {
            let (code, msg) = classify_failure(&reason);
            return Err(AiError::detailed(code, msg, reason));
        }
        _ => {
            let (code, msg) = match classify_failure(&errbuf) {
                ("AI_ERROR", _) => ("AI_BAD_ENVELOPE", "스트림에서 결과를 받지 못했습니다."),
                hit => hit,
            };
            return Err(AiError::detailed(code, msg, errbuf.trim()));
        }
    };
    let _ = on_delta.send(text.clone());
    Ok((
        text,
        MetaOut {
            model,
            session_id: None,
            cost_usd: None,
            input_tokens: usage.0,
            output_tokens: usage.1,
            duration_ms: Some(started.elapsed().as_millis() as i64),
        truncated: false,
        continued: false,
        },
    ))
}

/// 노트 작성·부분 수정 공용 실행 — 참고 폴더가 있으면 읽기 도구만 열어 주고, 진행(도구 호출)을 on_activity 로
/// 흘린다. claude 는 stream-json, codex 는 `exec --json`(활동만 실시간, 본문은 끝나고 한 번에).
async fn run_note_provider(
    kind: ProviderKind,
    program: String,
    model: String,
    dur: Duration,
    system_prompt: &str,
    input: String,
    ref_dirs: &[String],
    // 초안 폴더(전문 작성만) — 쓰기 권한을 이 폴더 한 곳에만 연다
    write_dir: Option<&str>,
    on_delta: &Channel<String>,
    on_activity: &Channel<Activity>,
    cancel_key: Option<&str>,
) -> Result<(String, MetaOut), AiError> {
    match kind {
        ProviderKind::Claude => {
            let extra = claude_tool_args(ref_dirs, write_dir);
            stream_claude_result_ext(
                program,
                model,
                dur,
                system_prompt,
                input,
                &extra,
                on_delta,
                Some(on_activity),
                cancel_key,
            )
            .await
        }
        ProviderKind::Codex => {
            stream_codex_result(
                program,
                model,
                dur,
                system_prompt,
                input,
                ref_dirs,
                write_dir,
                on_delta,
                on_activity,
                cancel_key,
            )
            .await
        }
    }
}

/// 리포트와 다이어그램 생성은 두 제공자 모두 같은 취소 키로 실행을 등록한다.
pub(crate) async fn stream_provider_result(
    kind: ProviderKind,
    program: String,
    model: String,
    dur: Duration,
    system_prompt: &str,
    input: String,
    // 추가 CLI 인자(예: MCP --allowedTools/--mcp-config). 노트 경로는 빈 슬라이스를 넘긴다.
    extra_args: &[String],
    on_delta: &Channel<String>,
    // 취소 키 — 프론트가 실행마다 새로 만들어 넘기고, 중단 버튼이 같은 키로 ai_cancel 을 부른다.
    cancel_key: Option<&str>,
) -> Result<(String, MetaOut), AiError> {
    if kind == ProviderKind::Codex {
        let r = spawn_simple_cli_result(program, model, dur, system_prompt, input, cancel_key).await?;
        let _ = on_delta.send(r.0.clone());
        return Ok(r);
    }
    stream_claude_result_ext(
        program,
        model,
        dur,
        system_prompt,
        input,
        extra_args,
        on_delta,
        None,
        cancel_key,
    )
    .await
}

/// 위와 같되 도구 호출(`assistant` 메시지의 tool_use)을 `on_activity` 로도 흘린다 —
/// 참고 폴더를 읽는 긴 실행에서 "지금 무엇을 하고 있나"를 보이기 위해.
pub(crate) async fn stream_claude_result_ext(
    program: String,
    model: String,
    dur: Duration,
    system_prompt: &str,
    input: String,
    extra_args: &[String],
    on_delta: &Channel<String>,
    on_activity: Option<&Channel<Activity>>,
    cancel_key: Option<&str>,
) -> Result<(String, MetaOut), AiError> {
    let mut cmd = crate::shellenv::command(&program).await;
    cmd.arg("-p")
        .args(["--output-format", "stream-json"])
        .arg("--include-partial-messages")
        .arg("--verbose");
    if !model.is_empty() {
        cmd.args(["--model", &model]);
    }
    let mut child = cmd
        .args(["--append-system-prompt", system_prompt])
        .args(extra_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AiError::detailed(
                    "AI_NOT_FOUND",
                    format!("claude CLI 를 찾을 수 없습니다: {program}"),
                    program.clone(),
                )
            } else {
                AiError::detailed("SPAWN_ERROR", e.to_string(), e.to_string())
            }
        })?;

    // 이 스코프를 어떤 경로로 벗어나든(성공·에러·타임아웃) Drop 이 등록을 지운다
    let _live = LiveGuard::new(cancel_key, child.id());

    {
        let mut stdin = child.stdin.take().expect("stdin piped");
        stdin
            .write_all(input.as_bytes())
            .await
            .map_err(|e| AiError::detailed("STDIN_ERROR", e.to_string(), e.to_string()))?;
        let _ = stdin.shutdown().await;
    }

    // stderr 는 별도 태스크로 동시에 비운다(파이프 가득 참으로 인한 교착 방지).
    let stderr = child.stderr.take().expect("stderr piped");
    let mut stderr_task = tokio::spawn(async move {
        let mut buf = String::new();
        let mut r = BufReader::new(stderr);
        let _ = r.read_to_string(&mut buf).await;
        buf
    });

    let stdout = child.stdout.take().expect("stdout piped");
    let mut lines = BufReader::new(stdout).lines();
    let mut envelope: Option<Envelope> = None;

    // 델타를 토큰마다 그대로 보내면 IPC·리렌더가 초당 수십 번 일어나 WebView 메인
    // 스레드가 포화되고 로딩 스윕까지 얼어붙는다 — 80ms 로 모아서 흘린다.
    const DELTA_FLUSH: Duration = Duration::from_millis(80);
    let mut delta_buf = String::new();
    let mut last_flush = std::time::Instant::now();
    // 지금 열려 있는 콘텐츠 블록의 종류(thinking/text/tool_use) — 닫힐 때 "생각 끝" 신호를 내기 위해
    let mut current_block = String::new();
    let mut turns = TurnTracker::default();

    let read_loop = async {
        while let Some(line) = lines
            .next_line()
            .await
            .map_err(|e| AiError::detailed("WAIT_ERROR", e.to_string(), e.to_string()))?
        {
            if line.trim().is_empty() {
                continue;
            }
            let v: serde_json::Value = match serde_json::from_str(&line) {
                Ok(v) => v,
                Err(_) => continue, // JSON 아닌 줄(경고 등) 무시
            };
            match v.get("type").and_then(|t| t.as_str()) {
                Some("stream_event") => {
                    let ev = v.get("event");
                    match ev.and_then(|e| e.get("type")).and_then(|t| t.as_str()) {
                        Some("message_start") => turns.start(),
                        // 턴이 끝난 이유 — max_tokens 면 이 턴의 텍스트를 보관해 두고 다음 턴 앞에 붙인다
                        Some("message_delta") => turns.stop(
                            ev.and_then(|e| e.pointer("/delta/stop_reason")).and_then(|r| r.as_str()),
                        ),
                        // 단계 신호 — 대기 문구가 "생각 중 / 생각 끝 / 쓰기 시작 / 도구" 로 바뀐다(lib/aiWait.ts).
                        // 실제 블록 경계라 추측이 아니다: "거의 다 생각했어요" 는 thinking 블록이 닫힐 때만 나간다.
                        Some("content_block_start") => {
                            let block = ev.and_then(|e| e.get("content_block"));
                            let bt = block.and_then(|b| b.get("type")).and_then(|t| t.as_str()).unwrap_or("");
                            current_block = bt.to_string();
                            if let Some(act) = on_activity {
                                let phase = match bt {
                                    "thinking" => Some("thinking".to_string()),
                                    "text" => Some("writing".to_string()),
                                    // 도구 이름은 지금 알고 입력은 아직 — 대상은 뒤의 assistant 메시지가 채운다
                                    "tool_use" => block
                                        .and_then(|b| b.get("name"))
                                        .and_then(|n| n.as_str())
                                        .map(String::from),
                                    _ => None,
                                };
                                if let Some(tool) = phase {
                                    let _ = act.send(Activity { tool, target: None });
                                }
                            }
                        }
                        Some("content_block_stop") => {
                            if current_block == "thinking" {
                                if let Some(act) = on_activity {
                                    let _ = act.send(Activity { tool: "thought".into(), target: None });
                                }
                            }
                            current_block.clear();
                        }
                        Some("content_block_delta") => {
                            if let Some(text) = ev
                                .and_then(|e| e.get("delta"))
                                .filter(|d| {
                                    d.get("type").and_then(|t| t.as_str()) == Some("text_delta")
                                })
                                .and_then(|d| d.get("text"))
                                .and_then(|t| t.as_str())
                            {
                                delta_buf.push_str(text);
                                turns.text(text);
                                if last_flush.elapsed() >= DELTA_FLUSH {
                                    let _ = on_delta.send(std::mem::take(&mut delta_buf));
                                    last_flush = std::time::Instant::now();
                                }
                            }
                        }
                        _ => {}
                    }
                }
                Some("assistant") => {
                    // 턴이 끝난 메시지 — tool_use 블록에 도구 이름과 완성된 입력이 들어 있다
                    if let Some(act) = on_activity {
                        if let Some(blocks) =
                            v.pointer("/message/content").and_then(|c| c.as_array())
                        {
                            for b in blocks {
                                if let Some(a) = activity_from_tool_use(b) {
                                    let _ = act.send(a);
                                }
                            }
                        }
                    }
                }
                Some("result") => {
                    // 최종 봉투(신뢰 소스). 뒤에 더 오지 않지만 방어적으로 계속 읽는다.
                    envelope = serde_json::from_str::<Envelope>(&line).ok();
                }
                _ => {}
            }
        }
        Ok::<(), AiError>(())
    };

    match timeout(dur, read_loop).await {
        Err(_) => {
            let _ = child.start_kill();
            return Err(AiError::detailed(
                "AI_TIMEOUT",
                format!("{}초 안에 응답이 없습니다.", dur.as_secs()),
                dur.as_secs().to_string(),
            ));
        }
        Ok(r) => r?,
    }

    // 80ms 창에 걸려 못 나간 꼬리 델타 방출 (최종본은 어차피 envelope 가 정본이지만
    // 스트림 뷰가 마지막 문장 없이 끝나 보이지 않게).
    if !delta_buf.is_empty() {
        let _ = on_delta.send(std::mem::take(&mut delta_buf));
    }

    // 결과 봉투까지 다 받아도 child 종료는 별개다 — 여기서 무한정 기다리면 호출부(리포트 생성 등)가
    // 영영 반환하지 못하므로 상한을 두고 안 끝나면 죽인다.
    let post = Duration::from_secs(POST_STREAM_WAIT_SECS);
    if timeout(post, child.wait()).await.is_err() {
        let _ = child.start_kill();
    }
    // stderr 파이프는 손자 프로세스(MCP 서버)가 붙들고 있을 수 있다. 진단용이라 못 받으면 포기.
    let errbuf = match timeout(post, &mut stderr_task).await {
        Ok(r) => r.unwrap_or_default(),
        Err(_) => {
            stderr_task.abort();
            String::new()
        }
    };

    let envelope = match envelope {
        Some(e) => e,
        None => {
            // 결과 봉투 자체가 안 온 경우 — 단서는 stderr 뿐이다.
            let (code, msg) = match classify_failure(&errbuf) {
                ("AI_ERROR", _) => ("AI_BAD_ENVELOPE", "스트림에서 결과를 받지 못했습니다."),
                hit => hit,
            };
            return Err(AiError::detailed(code, msg, errbuf.trim()));
        }
    };

    if envelope.is_error || envelope.subtype.as_deref() != Some("success") {
        // 봉투가 실패를 알릴 때 이유는 `.result` 에 담겨 온다
        // (예: "Failed to authenticate: OAuth session expired and could not be refreshed").
        // 이걸 버리면 화면엔 "AI CLI 가 오류를 반환했어요" 만 남아 원인도 할 일도 알 수 없다.
        let reason = envelope_reason(&envelope, &errbuf);
        let (code, msg) = classify_failure(&reason);
        return Err(AiError::detailed(code, msg, reason));
    }
    let last = envelope
        .result
        .clone()
        .ok_or_else(|| AiError::new("AI_ERROR", "빈 응답입니다."))?;
    // 상한에서 끊겨 CLI 가 이어 쓴 경우 .result 는 마지막 턴뿐 — 앞 턴들을 복원한다
    let result_str = turns.assemble(&last);

    let usage = envelope.usage;
    let meta = MetaOut {
        model,
        session_id: envelope.session_id,
        cost_usd: envelope.total_cost_usd,
        input_tokens: usage.as_ref().and_then(|u| u.input_tokens),
        output_tokens: usage.as_ref().and_then(|u| u.output_tokens),
        duration_ms: envelope.duration_ms,
        truncated: is_truncated(envelope.stop_reason.as_deref()),
        continued: turns.continued,
    };
    Ok((result_str, meta))
}

/// 스트림의 턴 경계 추적. 한 턴이 max_tokens 로 끊기면 CLI 가 새 턴으로 이어 쓰는데, 결과 봉투의 `.result` 는
/// **마지막 턴의 텍스트만** 담는다 — 실측으로 앞부분이 통째로 사라지고 SVG 속성 중간부터 시작하는 노트가 왔다.
/// 그래서 끊긴 턴의 텍스트를 모아 두고 마지막에 앞에 붙인다. tool_use 로 끝난 턴의 텍스트("먼저 폴더를 볼게요" 같은
/// 서두)는 본문이 아니라 버린다. 델타 흐름(on_delta)은 이와 별개로 화면에 그대로 흘린다.
#[derive(Default)]
struct TurnTracker {
    turn: String,
    carried: String,
    continued: bool,
}

impl TurnTracker {
    fn start(&mut self) {
        self.turn.clear();
    }
    fn text(&mut self, t: &str) {
        self.turn.push_str(t);
    }
    fn stop(&mut self, reason: Option<&str>) {
        if reason == Some("max_tokens") {
            self.carried.push_str(&self.turn);
            self.continued = true;
        }
        self.turn.clear();
    }
    /// 봉투 `.result`(마지막 턴) 앞에 끊긴 턴들을 붙인다. CLI 가 이미 합쳐 준 결과면 그대로 둔다
    fn assemble(&self, last: &str) -> String {
        if self.carried.is_empty() {
            return last.to_string();
        }
        let probe: String = self.carried.chars().take(64).collect();
        if last.starts_with(&probe) {
            return last.to_string();
        }
        format!("{}{last}", self.carried)
    }
}

/// 결과 봉투의 stop_reason 이 출력 상한(max_tokens)인가. end_turn·stop_sequence·없음은 정상 종료로 본다
fn is_truncated(stop_reason: Option<&str>) -> bool {
    stop_reason == Some("max_tokens")
}

/// stdout 이 훅/경고 텍스트로 오염됐을 때를 대비해 최외곽 JSON 객체만 도려내 재시도한다.
fn parse_envelope(stdout: &str) -> Result<Envelope, AiError> {
    let trimmed = stdout.trim();
    if let Ok(e) = serde_json::from_str::<Envelope>(trimmed) {
        return Ok(e);
    }
    if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if end > start {
            if let Ok(e) = serde_json::from_str::<Envelope>(&trimmed[start..=end]) {
                return Ok(e);
            }
        }
    }
    Err(AiError::new(
        "AI_BAD_ENVELOPE",
        "CLI 응답(JSON 봉투) 해석 실패. `claude --version` 확인이 필요할 수 있습니다.",
    ))
}

/// 실패한 봉투에서 사람이 읽을 이유를 뽑는다 — `.result` → stderr → subtype 순.
fn envelope_reason(envelope: &Envelope, stderr: &str) -> String {
    for cand in [
        envelope.result.as_deref().unwrap_or(""),
        stderr,
        envelope.subtype.as_deref().unwrap_or(""),
    ] {
        let t = cand.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    String::new()
}

/// claude headless 공용 실행: spawn → stdin 주입 → 봉투 파싱까지.
/// 봉투 .result(문자열)와 메타를 돌려주고, 그 이후 해석(계약 파싱 / 마크다운)은 호출부가 정한다.
async fn spawn_claude_result(
    program: String,
    model: String,
    dur: Duration,
    system_prompt: &str,
    input: String,
    // 추가 CLI 인자 — MCP 로 재료를 직접 긁는 실행에만 붙는다(나머지는 빈 슬라이스)
    extra_args: &[String],
) -> Result<(String, MetaOut), AiError> {
    let mut cmd = crate::shellenv::command(&program).await;
    cmd.arg("-p").args(["--output-format", "json"]);
    if !model.is_empty() {
        cmd.args(["--model", &model]);
    }
    if !extra_args.is_empty() {
        cmd.args(extra_args);
    }
    let mut child = cmd
        .args(["--append-system-prompt", system_prompt])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AiError::detailed(
                    "AI_NOT_FOUND",
                    format!("claude CLI 를 찾을 수 없습니다: {program}"),
                    program.clone(),
                )
            } else {
                AiError::detailed("SPAWN_ERROR", e.to_string(), e.to_string())
            }
        })?;

    // stdin 으로 원문 전달 후 닫기(EOF)
    {
        let mut stdin = child.stdin.take().expect("stdin piped");
        stdin
            .write_all(input.as_bytes())
            .await
            .map_err(|e| AiError::detailed("STDIN_ERROR", e.to_string(), e.to_string()))?;
        let _ = stdin.shutdown().await;
    }

    let output = match timeout(dur, child.wait_with_output()).await {
        Err(_) => {
            return Err(AiError::detailed(
                "AI_TIMEOUT",
                format!("{}초 안에 응답이 없습니다.", dur.as_secs()),
                dur.as_secs().to_string(),
            ))
        }
        Ok(r) => r.map_err(|e| AiError::detailed("WAIT_ERROR", e.to_string(), e.to_string()))?,
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let (code, msg) = classify_failure(&stderr);
        // stderr 는 detail 로 — message 에 섞으면 errors.ts 가 매핑된 코드에서 문구를 갈아끼우며
        // 통째로 버린다(AI_ERROR/AI_AUTH/AI_RATE_LIMIT 는 전부 매핑돼 있다).
        return Err(AiError::detailed(code, msg, stderr.trim()));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let envelope = parse_envelope(&stdout)?;

    if envelope.is_error || envelope.subtype.as_deref() != Some("success") {
        // 실패 이유는 봉투 `.result` 에 있다 — 버리면 화면에 원인이 남지 않는다.
        let reason = envelope_reason(&envelope, &String::from_utf8_lossy(&output.stderr));
        let (code, msg) = classify_failure(&reason);
        return Err(AiError::detailed(code, msg, reason));
    }

    let result_str = envelope
        .result
        .ok_or_else(|| AiError::new("AI_ERROR", "빈 응답입니다."))?;

    let usage = envelope.usage;
    let meta = MetaOut {
        model,
        session_id: envelope.session_id,
        cost_usd: envelope.total_cost_usd,
        input_tokens: usage.as_ref().and_then(|u| u.input_tokens),
        output_tokens: usage.as_ref().and_then(|u| u.output_tokens),
        duration_ms: envelope.duration_ms,
        truncated: is_truncated(envelope.stop_reason.as_deref()),
        continued: false,
    };
    Ok((result_str, meta))
}

/// 개념 정리 파이프라인: 공용 실행 후 .result 를 우리 JSON 계약(Contract)으로 이중 파싱·정규화.
async fn run_concept_note(
    kind: ProviderKind,
    program: String,
    model: String,
    dur: Duration,
    system_prompt: &str,
    input: String,
) -> Result<GenerateResult, AiError> {
    let (result_str, meta) =
        run_provider_text(kind, program, model, dur, system_prompt, input).await?;

    let contract: Contract = serde_json::from_str(strip_outer_fence(&result_str)).map_err(|e| {
        AiError::new(
            "AI_BAD_CONTRACT",
            format!("정리 결과(JSON) 파싱 실패: {e}"),
        )
    })?;

    // 검증 & 정규화 (PRD §6.3)
    let title = contract.title.trim().to_string();
    let summary = contract.summary.trim().to_string();
    let detail = contract.detail_markdown.trim().to_string();
    if title.is_empty() || summary.is_empty() || detail.is_empty() {
        return Err(AiError::new(
            "AI_BAD_CONTRACT",
            "필수 필드(title/summary/detail)가 비어 있습니다.",
        ));
    }
    let tags: Vec<String> = contract
        .tags
        .into_iter()
        .map(|t| t.trim().trim_start_matches('#').to_string())
        .filter(|t| !t.is_empty() && t.chars().count() <= 30)
        .take(8)
        .collect();
    let confidence = contract.confidence_suggestion.clamp(1, 3);

    Ok(GenerateResult {
        note: NoteOut {
            title: title.chars().take(120).collect(),
            summary: summary.chars().take(400).collect(),
            detail_markdown: detail,
            tags,
            confidence_suggestion: confidence,
            source_excerpt: contract.source_excerpt.filter(|s| !s.trim().is_empty()),
        },
        meta,
    })
}

/// claude CLI 사전 헬스체크: 경로/설치 확인 (버전 문자열 반환)
#[cfg_attr(feature = "tauri", tauri::command)]
pub async fn ai_health(cli_path: Option<String>) -> Result<String, AiError> {
    let program = cli_path.unwrap_or_else(|| "claude".to_string());
    let res = timeout(
        Duration::from_secs(HEALTH_TIMEOUT_SECS),
        crate::shellenv::command(&program).await
            .arg("--version")
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| {
        AiError::new(
            "AI_TIMEOUT",
            format!("{HEALTH_TIMEOUT_SECS}초 안에 응답이 없습니다."),
        )
    })?;
    let output = res.map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            AiError::new(
                "AI_NOT_FOUND",
                format!("claude 를 찾을 수 없습니다: {program}"),
            )
        } else {
            AiError::detailed("SPAWN_ERROR", e.to_string(), e.to_string())
        }
    })?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(AiError::new(
            "AI_ERROR",
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 출력 언어가 프롬프트에 박히지 않고 주입되는지 — 이게 깨지면 영어 UI 에서 한국어 결과가 나온다
    #[test]
    fn lang_directive_switches_output_language() {
        assert!(lang_directive(Some("en")).contains("in English"));
        assert!(lang_directive(Some("ko")).contains("한국어"));
        // 미지정·미지 언어는 한국어(기존 사용자 기본값)
        assert!(lang_directive(None).contains("한국어"));
        assert!(lang_directive(Some("ja")).contains("한국어"));
    }

    // 입력 언어를 따라가는 탈출구가 있으면 영어 식별자로 가득한 기술 노트에서 설정이 무시된다
    #[test]
    fn lang_directive_never_defers_to_the_input_language() {
        for l in [Some("ko"), Some("en"), None] {
            let d = lang_directive(l);
            assert!(
                !d.contains("follow that language"),
                "입력 언어를 따르라는 지시가 남아 있으면 설정이 무력화된다"
            );
            assert!(d.contains("NOT negotiable"), "강제 문구가 있어야 한다");
        }
    }

    // 활동 줄은 도구별로 다른 입력 키에서 대상을 고른다 — 키를 잘못 잡으면 "Read" 만 뜨고 무엇을 읽는지 안 보인다
    #[test]
    fn activity_from_tool_use_picks_the_right_input_key() {
        let read = serde_json::json!({"type":"tool_use","name":"Read","input":{"file_path":"/a/b.ts"}});
        let a = activity_from_tool_use(&read).unwrap();
        assert_eq!((a.tool.as_str(), a.target.as_deref()), ("Read", Some("/a/b.ts")));
        let glob = serde_json::json!({"type":"tool_use","name":"Glob","input":{"pattern":"**/*.rs","path":"/repo"}});
        assert_eq!(activity_from_tool_use(&glob).unwrap().target.as_deref(), Some("**/*.rs"));
        assert!(activity_from_tool_use(&serde_json::json!({"type":"text","text":"hi"})).is_none());
    }

    // 참고 폴더는 열되 읽기 도구만 — 쓰기·셸이 열리면 "읽기 전용" 약속이 깨진다
    #[test]
    fn claude_ref_dir_args_open_dirs_but_only_read_tools() {
        assert!(claude_ref_dir_args(&[]).is_empty());
        let args = claude_ref_dir_args(&["/repo".to_string(), "/docs".to_string()]);
        let joined = args.join(" ");
        assert!(joined.contains("--add-dir /repo") && joined.contains("--add-dir /docs"));
        assert!(joined.contains("--allowedTools Read,Glob,Grep"));
        assert!(joined.contains("--disallowedTools Bash,"));
        assert!(joined.contains("--permission-mode dontAsk"));
    }

    // 초안 폴더가 있으면 그 폴더에만 쓰기를 열고(// 절대경로 규칙), 없으면 Edit/Write 를 명시적으로 막는다
    #[test]
    fn claude_tool_args_open_writes_only_inside_the_draft_dir() {
        let args = claude_tool_args(&[], Some("/private/tmp/amber-ai/draft-1")).join(" ");
        assert!(args.contains("--add-dir /private/tmp/amber-ai/draft-1"));
        assert!(args.contains("Edit(//private/tmp/amber-ai/draft-1/**)"));
        assert!(args.contains("Write(//private/tmp/amber-ai/draft-1/**)"));
        assert!(!args.contains("NotebookEdit,Edit"), "초안 폴더가 있으면 Edit 를 막지 않는다");
        let ro = claude_tool_args(&["/repo".to_string()], None).join(" ");
        assert!(ro.contains("--disallowedTools Bash,WebFetch,WebSearch,NotebookEdit,Edit,Write"));
        assert!(claude_tool_args(&[], None).is_empty());
    }

    // 절 파일은 이름순이 곧 문서 순서 — 00, 01, 03a, 03b, 10 이 그 순서로 붙어야 한다
    #[test]
    fn join_drafts_orders_by_name_and_skips_empty_files() {
        let parts = vec![
            ("10.md".to_string(), "ten".to_string()),
            ("03b.md".to_string(), "three-b".to_string()),
            ("00.md".to_string(), "# Title\n".to_string()),
            ("03a.md".to_string(), " three-a ".to_string()),
            ("02.md".to_string(), "   ".to_string()),
        ];
        assert_eq!(join_drafts(parts), "# Title\n\nthree-a\n\nthree-b\n\nten");
        assert_eq!(join_drafts(vec![]), "");
    }

    #[test]
    fn ref_dirs_are_cleaned_and_listed_for_the_prompt() {
        let dirs = clean_ref_dirs(Some(vec![" /a ".into(), "".into(), "/a".into(), "/b".into()]));
        assert_eq!(dirs, vec!["/a".to_string(), "/b".to_string()]);
        assert_eq!(ref_dirs_section(&dirs), "\n\n[참고 폴더]\n- /a\n- /b");
        assert_eq!(ref_dirs_section(&[]), "");
    }

    #[cfg(all(unix, not(feature = "tauri")))]
    #[tokio::test]
    async fn codex_report_can_be_stopped_before_its_first_delta() {
        use std::os::unix::fs::PermissionsExt;
        let key = format!("test-report-{}", std::process::id());
        let dir = std::env::temp_dir().join(&key);
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("codex");
        std::fs::write(&bin, "#!/bin/sh\ncat >/dev/null\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o700)).unwrap();
        let name = key.clone();
        let job = tokio::spawn(async move {
            stream_provider_result(
                ProviderKind::Codex, bin.to_string_lossy().into_owned(), String::new(),
                Duration::from_secs(10), "report", "test".into(), &[],
                &Channel::new(|_| panic!("unexpected delta")), Some(&name),
            ).await
        });
        tokio::time::timeout(Duration::from_secs(5), async {
            while !live().lock().unwrap().contains_key(&key) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await.unwrap();
        cancel(&key);
        let result = tokio::time::timeout(Duration::from_secs(2), job).await.unwrap().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        assert!(result.is_err());
        assert!(!live().lock().unwrap().contains_key(&key));
    }

    // codex exec --json 의 줄 → 활동/최종 답/실패/사용량 (형태는 codex-rs exec_events.rs 기준)
    #[test]
    fn codex_event_maps_jsonl_lines() {
        let started = serde_json::json!({"type":"item.started","item":{"id":"i1","type":"command_execution","command":"ls -la","aggregated_output":"","exit_code":null,"status":"in_progress"}});
        assert_eq!(
            codex_event(&started),
            CodexEv::Activity(Activity { tool: "command".into(), target: Some("ls -la".into()) })
        );
        let msg = serde_json::json!({"type":"item.completed","item":{"id":"i2","type":"agent_message","text":"# Note"}});
        assert_eq!(codex_event(&msg), CodexEv::Message("# Note".into()));
        let failed = serde_json::json!({"type":"turn.failed","error":{"message":"boom"}});
        assert_eq!(codex_event(&failed), CodexEv::Error("boom".into()));
        let done = serde_json::json!({"type":"turn.completed","usage":{"input_tokens":10,"cached_input_tokens":0,"output_tokens":3}});
        assert_eq!(codex_event(&done), CodexEv::Usage { input: Some(10), output: Some(3) });
        assert_eq!(codex_event(&serde_json::json!({"type":"thread.started","thread_id":"t"})), CodexEv::Other);
        let reasoning = serde_json::json!({"type":"item.completed","item":{"id":"r1","type":"reasoning","text":"…"}});
        assert_eq!(codex_event(&reasoning), CodexEv::Activity(Activity { tool: "thought".into(), target: None }));
    }

    // 차트 스타일은 요청마다 달라지면 안 된다 — 노트 프롬프트 둘 다 같은 가이드를 끝에 싣고, 언어 지시는 그 뒤다
    // 사용자가 직접 그린 ```svg 를 "다듬어 달라" 한 마디에 mermaid 로 갈아엎던 사고(v0.20.20 이전)의 재발 방지.
    // 두 프롬프트 모두 형식 보존을 말하고, 예전의 "prefer mermaid" 지시는 남아 있지 않아야 한다.
    #[test]
    fn note_prompts_keep_a_figure_in_the_format_it_was_drawn_in() {
        for base in [NOTE_SYSTEM_PROMPT, NOTE_EDIT_SYSTEM_PROMPT] {
            assert!(base.contains("그림의 형식은 바꾸지 않는다"), "형식 보존 규칙이 빠졌다");
        }
        // 모델이 보는 것은 본문 + 스타일 가이드를 이은 한 덩어리다. 가이드 쪽에 우열 지시가 남아 있으면
        // 본문이 "우열은 없다"고 해도 뒤에 온 쪽이 이긴다 — 셋 다 검사한다.
        for body in [NOTE_SYSTEM_PROMPT, NOTE_EDIT_SYSTEM_PROMPT, SVG_STYLE_PROMPT, ARCHITECTURE_PROMPT] {
            assert!(
                !body.to_lowercase().contains("prefer mermaid"),
                "mermaid 를 기본으로 삼는 지시가 남아 있으면 svg 가 다시 변환된다"
            );
        }
    }

    // 토글은 렌더러(src/lib/mdDetails.ts)가 `<details>` 와 `<summary>` 를 읽어 접는다. 두 프롬프트가 같은 문법을
    // 가르쳐야 노트 AI 가 쓴 토글이 접혀 보인다 — 다른 모양(예: 노션식 `>` 토글)을 쓰면 인용구로 렌더된다.
    #[test]
    fn note_prompts_teach_the_toggle_syntax_the_renderer_reads() {
        for base in [NOTE_SYSTEM_PROMPT, NOTE_EDIT_SYSTEM_PROMPT] {
            assert!(base.contains("<details>") && base.contains("<summary>"), "토글 문법이 빠졌다");
        }
    }

    // 스타일 가이드와 아키텍처 스킬은 빌드 시점에 굽는 선택 사항이라(build.rs) 있을 때와 없을 때가 둘 다 정상이다.
    // 없을 때 빈 줄만 덧붙이면 프롬프트 끝이 지저분해지고, 있을 때 언어 지시가 가운데 끼면 무시된다.
    #[test]
    fn note_prompts_append_the_svg_guide_only_when_there_is_one() {
        let has_style = !SVG_STYLE_PROMPT.trim().is_empty();
        let has_arch = !ARCHITECTURE_PROMPT.trim().is_empty();
        for base in [NOTE_SYSTEM_PROMPT, NOTE_EDIT_SYSTEM_PROMPT] {
            let p = note_prompt(base);
            assert!(p.starts_with(base), "본문 프롬프트가 앞에 그대로 와야 한다");
            if !has_style && !has_arch {
                assert_eq!(p, base, "가이드가 없으면 아무것도 덧붙이지 않는다");
            } else {
                assert!(p.len() > base.len(), "가이드가 있는데 붙지 않았다");
            }
            // 다리 문단은 스킬 본문이 있을 때만 — 공개 클론의 프롬프트에 없는 스킬을 가리키는 문장이 남으면 안 된다
            assert_eq!(p.contains(ARCHITECTURE_BRIDGE), has_arch);
        }
        // 스킬 목록용 앞머리(name, description)는 굽기 전에 빠진다
        assert!(!ARCHITECTURE_PROMPT.trim_start().starts_with("---"));
        // 배포되는 프롬프트는 로컬 지침의 위치를 모른다(AGENTS.md)
        assert!(!ARCHITECTURE_BRIDGE.contains(".agents"));
        // 언어 지시는 언제나 맨 뒤 — 가이드가 붙든 안 붙든
        let s = sys(&note_prompt(NOTE_SYSTEM_PROMPT), Some("en"));
        assert!(s.rfind("[Output language").unwrap() > s.rfind(NOTE_SYSTEM_PROMPT).unwrap());
    }

    // 빈 모델은 두 공급자 모두 "CLI 기본" — 앱이 옛 모델 id 를 폴백으로 박아 두면 CLI 를 올려도 옛 모델을 부른다
    #[test]
    fn resolve_model_leaves_empty_for_cli_default() {
        assert_eq!(resolve_model(ProviderKind::Claude, None), "");
        assert_eq!(resolve_model(ProviderKind::Claude, Some(String::new())), "");
        assert_eq!(resolve_model(ProviderKind::Codex, Some("gpt-5.5".into())), "gpt-5.5");
        assert_eq!(resolve_model(ProviderKind::Claude, Some("claude-fable-5-1".into())), "claude-fable-5-1");
    }

    // 상한에서 잘린 응답만 잘림으로 — end_turn 을 잘림으로 보면 모든 결과에 경고가 뜬다
    // max_tokens 로 끊긴 턴은 앞에 붙이고, tool_use 서두는 버리고, CLI 가 이미 합친 결과는 두 번 붙이지 않는다
    #[test]
    fn turn_tracker_restores_text_lost_to_auto_continue() {
        let mut t = TurnTracker::default();
        t.start();
        t.text("I'll look at the folder first.");
        t.stop(Some("tool_use"));
        t.start();
        t.text("# Title\n\nfirst half ");
        t.stop(Some("max_tokens"));
        t.start();
        t.text("second half");
        t.stop(Some("end_turn"));
        assert!(t.continued);
        assert_eq!(t.assemble("second half"), "# Title\n\nfirst half second half");
        // CLI 가 이미 합쳐 준 .result 면 그대로
        assert_eq!(t.assemble("# Title\n\nfirst half second half"), "# Title\n\nfirst half second half");

        let mut plain = TurnTracker::default();
        plain.start();
        plain.text("whole");
        plain.stop(Some("end_turn"));
        assert!(!plain.continued);
        assert_eq!(plain.assemble("whole"), "whole");
    }

    #[test]
    fn only_max_tokens_counts_as_truncated() {
        assert!(is_truncated(Some("max_tokens")));
        assert!(!is_truncated(Some("end_turn")));
        assert!(!is_truncated(None));
    }

    #[test]
    fn sys_appends_directive_after_the_prompt() {
        let out = sys("BODY", Some("en"));
        assert!(out.starts_with("BODY"), "프롬프트 본문이 앞에 그대로 와야 한다");
        assert!(out.contains("[Output language"));
    }

    // 인증 만료·한도 초과는 사용자가 직접 할 일이 있는 실패다 — 뭉뚱그려 AI_ERROR 로 보내면
    // 화면에 "오류를 반환했어요" 만 남는다(실제로 그래서 리포트 생성이 원인 불명으로 보였다).
    #[test]
    fn classify_failure_separates_actionable_causes() {
        let expired = "Failed to authenticate: OAuth session expired and could not be refreshed";
        assert_eq!(classify_failure(expired).0, "AI_AUTH");
        assert_eq!(
            classify_failure("Claude AI usage limit reached").0,
            "AI_RATE_LIMIT"
        );
        assert_eq!(classify_failure("EPIPE").0, "AI_ERROR");
        assert_eq!(classify_failure("").0, "AI_ERROR");
    }

    // 실패 봉투의 이유는 .result 에 온다 — 비었을 때만 stderr·subtype 으로 내려간다
    #[test]
    fn envelope_reason_prefers_result_then_stderr() {
        let with_result = Envelope {
            is_error: true,
            subtype: Some("error_during_execution".into()),
            stop_reason: None,
            result: Some("  boom  ".into()),
            session_id: None,
            total_cost_usd: None,
            duration_ms: None,
            usage: None,
        };
        assert_eq!(envelope_reason(&with_result, "stderr text"), "boom");

        let empty_result = Envelope {
            result: None,
            ..with_result
        };
        assert_eq!(envelope_reason(&empty_result, " stderr text "), "stderr text");
        assert_eq!(
            envelope_reason(&empty_result, "  "),
            "error_during_execution"
        );
    }

    // 프롬프트 파일에 특정 언어를 박아두면 그 기능만 UI 언어를 안 따르게 된다(context/README.md 규칙)
    #[test]
    fn prompt_files_do_not_pin_an_output_language() {
        for (name, body) in [
            ("concept-generate", SYSTEM_PROMPT),
            ("concept-augment", AUGMENT_SYSTEM_PROMPT),
            ("note-compose", NOTE_SYSTEM_PROMPT),
            ("note-edit", NOTE_EDIT_SYSTEM_PROMPT),
            ("note-ask", ASK_SYSTEM_PROMPT),
            ("svg-style", SVG_STYLE_PROMPT),
            ("architecture-svg", ARCHITECTURE_PROMPT),
        ] {
            assert!(
                !body.contains("usually Korean"),
                "{name}: 출력 언어를 한국어로 고정하고 있다"
            );
        }
    }
}

/// 진행 중인 AI 실행을 중단한다. 프론트가 실행 시작 때 만든 cancel_key 를 그대로 넘긴다.
/// 이미 끝난 키는 조용히 무시된다 — 중단 버튼과 완료가 겹쳐도 에러를 띄우지 않게.
#[cfg_attr(feature = "tauri", tauri::command)]
pub fn ai_cancel(cancel_key: String) {
    cancel(&cancel_key);
}
