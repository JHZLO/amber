// 리포트 패널 — 지금 앱 DailyReportPanel.tsx, WeeklyReportPanel.tsx. 할 일 카드 아래에 붙는 카드 한 장.
// 일간: ① 미생성(버튼) → ② 수집(소스 칩) → 흐르는 글 → ③ 완성(마크다운 + 메타) / ④ 빈 날, 오류.
// 주간: ① 재료(요일 칩) → ② 흐르는 글 → ③ 완성(평문 — 들여쓰기가 곧 계층이라 마크다운으로 태우지 않는다) / ④.
// 생성은 report_run 스토어가 백그라운드로 돌린다 — 여기는 들여다보기만 한다.
//
// 실패한 다시 생성은 표시에서 뺀다: 멀쩡한 리포트가 사용량 한도 같은 남 탓으로 화면에서 사라지면 안 된다.
// 갈아 끼우는 때는 새 문서가 완성된 때 하나뿐이고, 실패는 모달로 알린다(닫으면 실행을 비운다).
//
// 카드 묶음(useStackCollapse): 리포트를 굴리면 할 일 카드가 묶음 위로 밀려 올라가고 리포트가 커진다.
// 할 일 카드가 다 올라간 뒤에 리포트 안이 구른다. 위로는 거꾸로. 묶음은 카드와 같은 둥근 틀로 자른다.

mod stream;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use amber_gpui::dates;
use amber_gpui::db::Row;
use amber_gpui::i18n::{t, t_with};
use amber_gpui::report::{self, WeekDaySource};
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value as Json;

use crate::assets::icon;
use crate::calendar::Unit;
use crate::controls::{Tag, button, chip, danger_button, primary_button};
use crate::notes_view::Block;
use crate::report_run::{Chip, ChipStatus, Phase, Run, weekly_key};
use crate::theme::Tokens;
use crate::tip::tip;
use crate::{Spike, hex};

/// 접기를 넘기는 데 필요한 굴림 — 타임테이블 기둥(tt_card 의 SIDE_FLIP)과 같은 값
const FOLD_FLIP: f32 = 24.;

/// 휠 한 번의 입력 — 아래가 +
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoldInput {
    pub dy: f32,
    pub folded: bool,
    /// 같은 쪽으로 모은 굴림
    pub acc: f32,
    /// 커서가 할 일 카드 위이고 목록이 아래로 더 구를 수 있다
    pub list_below: bool,
    /// 커서 밑 안쪽 칸(리포트, 흐르는 글, 미리보기)이 위로 더 구를 수 있다
    pub inner_above: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoldStep {
    pub folded: bool,
    pub acc: f32,
    /// 이 휠을 먹었는가(먹으면 기본 스크롤을 막는다)
    pub eaten: bool,
}

/// 할 일 카드 접기 — 타임테이블 기둥과 같은 문법. 펼쳐 있으면 아래로 굴리는 손이 카드를 접고(리포트만 남는다),
/// 접혀 있으면 리포트가 구르다 맨 위에서 위로 굴리면 다시 펼친다. 그 사이의 휠은 먹는다(카드가 반쯤 걸친 채 멈추지
/// 않게). 할 일 목록은 끝까지 먼저 구른다
pub fn fold_wheel(s: FoldInput) -> FoldStep {
    let toward = if s.folded {
        s.dy < 0. && !s.inner_above
    } else {
        s.dy > 0. && !s.list_below
    };
    if !toward {
        return FoldStep {
            folded: s.folded,
            acc: 0.,
            eaten: false,
        };
    }
    let acc = s.acc + s.dy.abs();
    if acc >= FOLD_FLIP {
        FoldStep {
            folded: !s.folded,
            acc: 0.,
            eaten: true,
        }
    } else {
        FoldStep {
            folded: s.folded,
            acc,
            eaten: true,
        }
    }
}

/// 묻는 것 — 다시 생성, 지우기, 고친 초안 버리기
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    Regen,
    Delete,
    Discard,
}

pub struct ReportEdit {
    pub state: Entity<TextareaState>,
    pub preview: Vec<Block>,
    pub dirty: bool,
}

/// 패널 상태 — 키는 일간이 날짜, 주간이 `w:<주 시작>`
#[derive(Default)]
pub struct Panel {
    /// 디스크에서 읽은 리포트(행, 본문) — 실행이 없을 때의 정본
    pub loaded: Option<report::StoredReport>,
    /// 읽은 키와 그때 실행이 있었나 — 키가 바뀌거나 실행이 비면 다시 읽는다
    pub loaded_for: Option<(String, bool)>,
    /// 주간 재료(요일 7개) — 키와 실행 단계가 바뀌면 다시 읽는다
    pub sources: Option<Vec<WeekDaySource>>,
    pub sources_for: Option<(String, Option<Phase>)>,
    /// 그려 둔 본문(마크다운 덩어리) — 본문이 바뀔 때만 다시 짓는다
    pub blocks: Option<(String, Vec<Block>)>,
    pub ask: Option<Ask>,
    pub copied: Option<crate::copy_button::Feedback>,
    pub saved: bool,
    pub op_error: Option<String>,
    pub edit: Option<ReportEdit>,
    pub stack: Stack,
    draft: stream::Draft,
    sources_open: bool,
}

/// 카드 묶음의 자리와 스크롤
#[derive(Default)]
pub struct Stack {
    /// 그린 접힘 양(스프링이 fold 를 따라간다)
    pub collapse: f32,
    /// 할 일 카드를 접어 리포트만 보이는가, 그쪽으로 모은 굴림
    pub fold: bool,
    pub acc: f32,
    pub key: String,
    pub bounds: Rc<Cell<Bounds<Pixels>>>,
    pub card: Rc<Cell<Bounds<Pixels>>>,
    pub list: ScrollHandle,
    pub report: ScrollHandle,
    pub stream: ScrollHandle,
    pub preview: ScrollHandle,
    pub split: Rc<Cell<Bounds<Pixels>>>,
    /// 흐르는 글의 길이 — 새 글이 오면 맨 아래로 굴린다
    pub stream_len: usize,
    /// 끈 할 일 카드의 최대 높이(amber.todo.split). 끈 적이 없으면 None — 처음 그릴 때 한 번 읽는다
    pub card_max: Option<f32>,
    pub card_max_read: bool,
    /// 두 카드 사이 틈을 누른 y, 끄는 중인 것(누른 y, 그때 보이던 카드 높이, 리포트가 내줄 수 있는 높이)
    pub split_press: Option<Pixels>,
    pub split_grab: Option<(f32, f32, f32)>,
    /// 리포트에 본문이 있나 — 있을 때만 리포트가 REPORT_MIN 까지 줄어든다
    pub has_body: bool,
    pub report_b: Rc<Cell<Bounds<Pixels>>>,
    /// 리포트 스크롤 내용의 끝 — 본문이 없을 때 리포트가 더 줄지 않는 높이를 잰다
    pub report_end: Rc<Cell<Bounds<Pixels>>>,
}

/// 카드 사이 틈(--board-gap)
const GAP: f32 = 8.;

/// 두 카드 사이 틈을 끌어 정한 할 일 카드 최대 높이의 자리 — 지금 앱 lib/useStackSplit.ts
pub(crate) const SPLIT_KEY: &str = "amber.todo.split";
const CARD_MIN: f32 = 160.;
/// 본문이 있는 리포트가 끈 뒤에 줄어들 수 있는 높이 — 머리 띠와 본문 몇 줄
const REPORT_MIN: f32 = 120.;

/// 끄는 중의 할 일 카드 높이. start: 잡을 때 보이던 높이, dy: 그 뒤 커서 이동, room: 리포트가 내줄 수 있는 높이
fn clamp_split(start: f32, dy: f32, room: f32) -> f32 {
    let hi = CARD_MIN.max(start + room.max(0.));
    (start + dy).max(CARD_MIN).min(hi).round()
}

/// 두 카드 사이 틈을 끄는 것
#[derive(Clone, Copy)]
pub struct SplitGrab;

fn src_label(id: &str) -> String {
    match id {
        "todos" => t("report.source.todos"),
        "github" => "GitHub".into(),
        "ai_sessions" => t("report.source.aiSessions"),
        _ => {
            let name = id
                .strip_prefix("claude.ai ")
                .or_else(|| {
                    id.strip_prefix("plugin:")?
                        .split_once(':')
                        .map(|(_, server)| server)
                })
                .filter(|s| !s.is_empty())
                .unwrap_or(id);
            match name.to_ascii_lowercase().as_str() {
                "slack" => "Slack".into(),
                "notion" => "Notion".into(),
                "gmail" => "Gmail".into(),
                "github" => "GitHub".into(),
                _ => name.to_string(),
            }
        }
    }
}

/// "14:05" — 24시간
fn hhmm(ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format("%H:%M").to_string())
        .unwrap_or_default()
}

/// 스크롤 칸의 위로 남은 양, 아래로 남은 양
fn room(h: &ScrollHandle) -> (f32, f32) {
    let top = -f32::from(h.offset().y);
    let max = f32::from(h.max_offset().y);
    (top.max(0.), (max - top).max(0.))
}

/// .note-box 의 오류/성공 한 줄
fn note(kind: crate::form::Note, text: String, k: &Tokens) -> Div {
    crate::form::note_box(kind, k).child(text)
}

/// .icon-sm 버튼 — 머리 띠의 동작(연필, 다시, 복사, 지우기)
fn icon_button(id: &'static str, name: &'static str, k: &Tokens, danger: bool) -> Stateful<Div> {
    let color = if danger { k.danger } else { k.text_2 };
    icon_button_with(id, icon(name, 13.).text_color(color), k, danger)
}

/// 아이콘 자리에 다른 것(복사 표시 등)을 넣는 같은 단추
fn icon_button_with(
    id: &'static str,
    child: impl IntoElement,
    k: &Tokens,
    danger: bool,
) -> Stateful<Div> {
    let hover = k.chip_fill_hover;
    let (soft, red) = (k.danger_soft, k.danger);
    div()
        .id(id)
        .tag(id)
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .border_1()
        .border_color(transparent_black())
        .bg(k.chip_fill)
        .cursor_pointer()
        .child(child)
        .when(!danger, |d| d.hover(move |s| s.bg(hover)))
        .when(danger, |d| d.hover(move |s| s.bg(soft).border_color(red)))
}

impl Spike {
    /// 지금 보이는 리포트의 키 — 일 모드면 날짜, 주 모드면 w:<주 시작>
    pub(crate) fn report_key(&self) -> String {
        if self.cal.unit == Unit::Week {
            weekly_key(&dates::week_start_of(&self.date))
        } else {
            self.date.clone()
        }
    }

    /// 그리기 전에: 디스크에서 읽기(키가 바뀌었거나 실행이 비었을 때), 주 재료, 본문 덩어리, 묶음 접힘 되돌리기
    pub(crate) fn prepare_report(&mut self, cx: &mut Context<Self>) {
        if self.reports.panel.sources_open
            && (self.section != crate::Section::Todo || self.shielded())
        {
            self.reports.panel.sources_open = false;
        }
        if self.section != crate::Section::Todo {
            return;
        }
        let key = self.report_key();
        let run = self.reports.runs.get(&key);
        let has_run = run.is_some();
        let phase = run.map(|r| r.phase);
        let p = &mut self.reports.panel;
        let key_changed = p.loaded_for.as_ref().is_none_or(|(k, _)| *k != key);
        let run_cleared = p
            .loaded_for
            .as_ref()
            .is_some_and(|(k, had)| *k == key && *had && !has_run);
        if key_changed || phase != Some(Phase::Streaming) {
            p.draft = stream::Draft::default();
        }
        if let Some(run) = run.filter(|r| r.phase == Phase::Streaming && !key.starts_with("w:")) {
            p.draft.update(&run.stream, std::time::Instant::now());
        }
        if key_changed
            || p.edit.is_some()
            || !run.is_some_and(|r| r.running() || r.phase == Phase::Done && r.report.is_some())
        {
            p.sources_open = false;
        }
        if key_changed {
            // 다른 날로 가면 새로 띄운 패널이다(지금 앱은 key 로 패널을 새로 만든다) — 확인 창, 편집, 알림을 닫는다
            p.loaded = None;
            p.ask = None;
            p.edit = None;
            p.op_error = None;
            p.copied = None;
            p.saved = false;
        }
        // 실행이 있으면 그게 정본이라 읽지 않는다. 실행이 비면(지우기, 실패 닫기, 직접 저장) 디스크로 갈아탄다
        if (key_changed || run_cleared) && !has_run {
            match report::Period::from_key(&key).load(&self.db) {
                Ok(saved) => p.loaded = saved,
                Err(e) => {
                    p.loaded = None;
                    p.op_error = Some(e);
                }
            }
        }
        p.loaded_for = Some((key.clone(), has_run));
        if let Some(week) = key.strip_prefix("w:") {
            let sig = (key.clone(), phase);
            if p.sources_for.as_ref() != Some(&sig) {
                p.sources = Some(report::load_week_sources(&self.db, week));
                p.sources_for = Some(sig);
            }
        }
        // 일간 완성 본문 → 마크다운 덩어리(주간은 평문이라 짓지 않는다)
        if !key.starts_with("w:") {
            let body = self.report_shown(&key).2;
            if let Some(body) = body
                && self
                    .reports
                    .panel
                    .blocks
                    .as_ref()
                    .is_none_or(|(b, _)| *b != body)
            {
                let text = hex(Tokens::get(cx).text);
                let blocks = crate::notes_view::build_blocks(&body, &text, cx).0;
                self.reports.panel.blocks = Some((body, blocks));
            }
        }
        // 날짜, 단위가 바뀌면 묶음을 펼친다 — 새 목록은 위에서부터 본다
        let stack_key = format!("{}:{}", self.cal.unit == Unit::Week, self.date);
        let st = &mut self.reports.panel.stack;
        if !st.card_max_read {
            st.card_max_read = true;
            st.card_max = amber_gpui::prefs::get(&self.db, SPLIT_KEY)
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| *v >= CARD_MIN);
        }
        if st.key != stack_key {
            st.key = stack_key;
            st.stream_len = 0;
            st.report.set_offset(point(px(0.), px(0.)));
            st.fold = false;
            st.acc = 0.;
        }
    }

    /// 표시값 — (단계, 실행(실패를 뺀 것), 완성 본문, 행, 직전 리포트가 있는 실패의 문구, 인라인 오류)
    #[allow(clippy::type_complexity)]
    fn report_shown(
        &self,
        key: &str,
    ) -> (
        Option<Phase>,
        Option<&Run>,
        Option<String>,
        Option<Row>,
        Option<String>,
        Option<String>,
    ) {
        let run = self.reports.runs.get(key);
        let loaded = self.reports.panel.loaded.as_ref();
        let failed = run.is_some_and(|r| matches!(r.phase, Phase::Error | Phase::Stopped));
        let shown = if failed && loaded.is_some() {
            None
        } else {
            run
        };
        let phase = match shown {
            Some(r) => Some(r.phase),
            None if loaded.is_some() => Some(Phase::Done),
            None => None,
        };
        let (body, row) = match (shown, loaded) {
            (Some(r), _) if r.phase == Phase::Done => (Some(r.body.clone()), r.report.clone()),
            (Some(_), _) => (None, None),
            (None, Some(saved)) => (Some(saved.body.clone()), saved.row.clone()),
            (None, None) => (None, None),
        };
        let failed_prev = run.filter(|_| failed && loaded.is_some()).and_then(|r| {
            if r.phase == Phase::Stopped {
                Some(t("report.stoppedKept"))
            } else {
                r.error.clone()
            }
        });
        let error = if failed_prev.is_some() {
            None
        } else {
            run.and_then(|r| r.error.clone())
        };
        (phase, shown, body, row, failed_prev, error)
    }

    /// 생성 — 연결이 없거나 첫 설정 전이면 설정을 연다
    fn report_generate(&mut self, regen: bool, window: &mut Window, cx: &mut Context<Self>) {
        let key = self.report_key();
        let today = dates::today_str(chrono::Local::now().timestamp_millis());
        if self.reports.runs.running(&key) {
            return;
        }
        if crate::note_ai::ai_args(&self.db).is_none() {
            self.open_settings(window, cx);
            return;
        }
        let week = key.strip_prefix("w:").map(str::to_string);
        if !regen {
            let future = match &week {
                Some(w) => *w > today,
                None => self.date > today,
            };
            if future {
                return;
            }
            let rc = report::load_report_config(&self.db).unwrap_or_default();
            if rc["onboarded"].as_bool() != Some(true) {
                self.open_settings(window, cx);
                return;
            }
        }
        self.reports.panel.op_error = None;
        match week {
            Some(w) => {
                let end = dates::week_days(&w)[6].clone();
                self.start_weekly_report(&w, &end, cx);
            }
            None => {
                let date = self.date.clone();
                self.start_report(&date, cx);
            }
        }
    }

    pub(crate) fn report_modal_open(&self) -> bool {
        let p = &self.reports.panel;
        p.ask.is_some()
            || (p.loaded.is_some()
                && self
                    .reports
                    .runs
                    .get(&self.report_key())
                    .is_some_and(|run| matches!(run.phase, Phase::Error | Phase::Stopped)))
    }

    pub(crate) fn close_report_sources(&mut self) -> bool {
        std::mem::take(&mut self.reports.panel.sources_open)
    }

    /// Esc — 묻는 창이 있으면 닫는다(초안 버리기는 '계속 편집'), 실패 알림이면 실행을 비운다
    pub(crate) fn report_escape(&mut self) -> bool {
        if self.reports.panel.ask.take().is_some() {
            return true;
        }
        let key = self.report_key();
        if self.report_shown(&key).4.is_some() {
            self.reports.runs.clear(&key);
            return true;
        }
        false
    }

    fn report_remove(&mut self, cx: &mut Context<Self>) {
        let key = self.report_key();
        self.reports.panel.ask = None;
        match report::Period::from_key(&key).remove(&self.db) {
            Ok(()) => {
                self.reports.runs.clear(&key);
                self.reports.panel.loaded = None;
                self.reports.panel.loaded_for = Some((key, false));
                self.reports.panel.op_error = None;
            }
            Err(report::RemoveError::Record(e)) => self.reports.panel.op_error = Some(e),
            Err(report::RemoveError::FileLeft(_)) => {
                self.reports.runs.clear(&key);
                self.reports.panel.loaded =
                    report::Period::from_key(&key).load(&self.db).ok().flatten();
                self.reports.panel.loaded_for = Some((key, false));
                self.reports.panel.op_error = Some(t("report.fileLeft"));
            }
        }
        cx.notify();
    }

    fn report_copy(&mut self, body: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(body));
        self.reports.panel.copied = Some(crate::copy_button::Feedback::new((), cx, |s| {
            s.reports.panel.copied = None
        }));
    }

    pub(crate) fn report_start_edit(
        &mut self,
        body: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = cx.new(|cx| {
            let mut s = TextareaState::new(window, cx);
            s.set_value(body.clone(), window, cx);
            s
        });
        cx.subscribe_in(&state, window, |this, input, ev: &InputEvent, _, cx| {
            if let InputEvent::Change = ev {
                let draft = input.read(cx).value().to_string();
                let key = this.report_key();
                let base = this.report_shown(&key).2.unwrap_or_default();
                let text = hex(Tokens::get(cx).text);
                let preview = crate::notes_view::build_blocks(&draft, &text, cx).0;
                if let Some(e) = this.reports.panel.edit.as_mut() {
                    e.dirty = draft != base;
                    e.preview = preview;
                }
                cx.notify();
            }
        })
        .detach();
        state.update(cx, |s, cx| s.focus(window, cx));
        let text = hex(Tokens::get(cx).text);
        let preview = crate::notes_view::build_blocks(&body, &text, cx).0;
        self.reports.panel.op_error = None;
        self.reports.panel.edit = Some(ReportEdit {
            state,
            preview,
            dirty: false,
        });
        cx.notify();
    }

    /// 편집 끝 — 고친 게 있으면 묻는다(초안은 파일에 없으니 닫으면 사라진다)
    fn report_close_edit(&mut self, cx: &mut Context<Self>) {
        if self.reports.panel.edit.as_ref().is_some_and(|e| e.dirty) {
            self.reports.panel.ask = Some(Ask::Discard);
        } else {
            self.reports.panel.edit = None;
        }
        cx.notify();
    }

    /// ⌘S — 본문 파일만 다시 쓴다(생성 시각, 모델 같은 메타는 그대로). 저장 뒤로는 파일이 정본이라 실행을 비운다
    pub(crate) fn report_save_edit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.reports.panel.edit.as_ref() else {
            return;
        };
        let md = edit.state.read(cx).value().to_string();
        let date = self.report_key();
        match report::write_report_file(&self.db, &date, &md) {
            Ok(_) => {
                let row = self.report_shown(&date).3;
                self.reports.panel.loaded = Some(report::StoredReport { row, body: md });
                self.reports.panel.op_error = None;
                self.reports.runs.clear(&date);
                self.reports.panel.loaded_for = Some((date, false));
                self.reports.panel.edit = None;
                self.reports.panel.saved = true;
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(1500))
                        .await;
                    let _ = this.update(cx, |s, cx| {
                        s.reports.panel.saved = false;
                        cx.notify();
                    });
                })
                .detach();
            }
            Err(e) => self.reports.panel.op_error = Some(e),
        }
        cx.notify();
    }

    /// 묶음 휠 — 먹었으면 true(기본 스크롤을 막는다)
    fn stack_wheel(&mut self, e: &ScrollEvent, line: Pixels, cx: &mut Context<Self>) -> bool {
        if e.modifiers.control
            || self.reports.panel.sources_open
            || self.reports.panel.ask.is_some()
            || self.confirm.is_some()
        {
            return false;
        }
        let d = e.delta.pixel_delta(line);
        if d.x.abs() > d.y.abs() {
            return false;
        }
        let st = &self.reports.panel.stack;
        // 리포트에 본문이 없으면 접어도 보여 줄 게 없다
        if !st.has_body {
            return false;
        }
        let pos = e.position;
        let on_card = st.card.get().contains(&pos);
        let editing = self.reports.panel.edit.is_some();
        // 커서 밑에서 실제로 구르는 가장 안쪽 칸
        let mut inner: Vec<&ScrollHandle> = Vec::new();
        if !on_card {
            // 흐르는 글 상자는 도는 동안만 있다 — 사라진 뒤에도 그 스크롤 자리는 남아 있어 '위로 남았다'로 읽힌다
            if self.cal.unit == Unit::Week && self.reports.runs.running(&self.report_key()) {
                inner.push(&st.stream);
            }
            if editing && st.split.get().contains(&pos) {
                inner.push(&st.preview);
            }
            inner.push(&st.report);
        }
        let inner_above = inner
            .into_iter()
            .find(|h| h.bounds().contains(&pos) && f32::from(h.max_offset().y) > 1.)
            .is_some_and(|h| room(h).0 > 1.);
        let step = fold_wheel(FoldInput {
            dy: -f32::from(d.y),
            folded: st.fold,
            acc: st.acc,
            list_below: on_card && room(&st.list).1 > 1.,
            inner_above,
        });
        let st = &mut self.reports.panel.stack;
        st.acc = step.acc;
        if step.folded != st.fold {
            st.fold = step.folded;
            cx.notify();
        }
        step.eaten
    }

    /// 할 일 카드 + 리포트 카드 묶음(.todo-stack)
    pub(crate) fn todo_stack(&mut self, k: &Tokens, cx: &mut Context<Self>) -> Stateful<Div> {
        let reduce = cx.reduce_motion();
        let st = &mut self.reports.panel.stack;
        let (bounds, card_b) = (st.bounds.clone(), st.card.clone());
        // 접히면 카드(와 사이 틈)가 스프링으로 위로 빠진다 — 타임테이블 기둥과 같은 스프링
        let h = f32::from(st.card.get().size.height) + GAP;
        let sprung = crate::motion::spring(
            "stack-fold",
            if st.fold && st.has_body { h } else { 0. },
            300.,
            30.,
            reduce,
        );
        st.collapse = sprung.x;
        let (collapse, card_max) = (st.collapse, st.card_max);
        let this = cx.entity().downgrade();
        let card = self
            .day_card(k, cx)
            .tag("todo-card")
            .relative()
            .flex_shrink(1.)
            .min_h(px(CARD_MIN))
            .when_some(card_max, |d, h| d.max_h(px(h)))
            .mt(px(-collapse))
            .child(
                canvas(move |b, _, _| card_b.set(b), |_, _, _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            );
        let report = self.report_card(k, cx);
        let split = self.stack_split(k, cx);
        div()
            .id("todo-stack")
            .tag("todo-stack")
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(16.))
            .child(card)
            .child(split)
            .child(report)
            .children(crate::motion::frames(sprung.moving))
            .child(
                canvas(
                    move |b, _, _| bounds.set(b),
                    move |b, _, window, _| {
                        let this = this.clone();
                        window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
                            if phase != DispatchPhase::Capture || !b.contains(&e.position) {
                                return;
                            }
                            let line = window.line_height();
                            let eaten = this
                                .update(cx, |s, cx| s.stack_wheel(e, line, cx))
                                .unwrap_or(false);
                            if eaten {
                                cx.stop_propagation();
                            }
                        });
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
    }

    /// 두 카드 사이 틈 — 위아래로 끌어 할 일 카드의 최대 높이를 정한다. 더블클릭하면 끈 적 없는 상태로
    fn stack_split(&self, k: &Tokens, cx: &mut Context<Self>) -> Stateful<Div> {
        let dragging = self.reports.panel.stack.split_grab.is_some();
        let this = cx.entity().downgrade();
        div()
            .id("stack-split")
            .tag("stack-split")
            .relative()
            .flex_shrink_0()
            .h(px(GAP))
            .cursor(CursorStyle::ResizeUpDown)
            .tooltip(tip(t("todos.split.resize")))
            .when(dragging, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(16.))
                        .right(px(16.))
                        .top(px(GAP / 2. - 0.5))
                        .h(px(1.))
                        .bg(k.border_strong),
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if e.click_count == 2 {
                        this.split_reset();
                        cx.notify();
                    } else {
                        this.reports.panel.stack.split_press = Some(e.position.y);
                    }
                }),
            )
            .on_drag(SplitGrab, move |_: &SplitGrab, _, _, cx: &mut App| {
                let _ = this.update(cx, |s, cx| {
                    if let Some(y) = s.reports.panel.stack.split_press.take() {
                        s.split_begin(y);
                    }
                    cx.notify();
                });
                cx.new(|_| crate::pane::Nothing)
            })
    }

    /// 끌기 시작 — 보이는 높이로 잡는다(리포트를 굴려 카드가 위로 밀려 있으면 그만큼은 안 보인다)
    fn split_begin(&mut self, y: Pixels) {
        let st = &mut self.reports.panel.stack;
        let start = f32::from(st.card.get().bottom() - st.bounds.get().top());
        let rep = st.report_b.get();
        // 본문이 있으면 REPORT_MIN, 없으면(생성 전, 수집 중) 제 내용 높이 + 아래 여백과 테두리
        let floor = if st.has_body {
            REPORT_MIN
        } else {
            f32::from(st.report_end.get().top() - rep.top()) + 17.
        };
        st.split_grab = Some((f32::from(y), start, f32::from(rep.size.height) - floor));
    }

    /// 끄는 중 — 처음 움직일 때 묶음 접기를 펼친다(접힌 채면 손잡이가 엉뚱한 자리에서 움직인다)
    pub(crate) fn split_move(&mut self, y: Pixels) -> bool {
        let st = &mut self.reports.panel.stack;
        let Some((y0, start, room)) = st.split_grab else {
            return false;
        };
        st.fold = false;
        let h = clamp_split(start, f32::from(y) - y0, room);
        if st.card_max == Some(h) {
            return false;
        }
        st.card_max = Some(h);
        true
    }

    /// 놓았다 — 움직였을 때만 남긴다(클릭만으로 높이가 굳지 않게)
    pub(crate) fn split_drop(&mut self) {
        let st = &mut self.reports.panel.stack;
        st.split_press = None;
        if st.split_grab.take().is_some()
            && let Some(h) = st.card_max
        {
            amber_gpui::prefs::set(&self.db, SPLIT_KEY, &h.to_string());
        }
    }

    fn split_reset(&mut self) {
        let st = &mut self.reports.panel.stack;
        st.card_max = None;
        st.split_press = None;
        st.split_grab = None;
        amber_gpui::prefs::set(&self.db, SPLIT_KEY, "");
    }

    /// 리포트 카드 — 머리 띠(제목 + 동작)는 서고 아래만 카드 안에서 구른다
    fn report_card(&mut self, k: &Tokens, cx: &mut Context<Self>) -> Div {
        let key = self.report_key();
        let weekly = key.starts_with("w:");
        let (phase, shown, body, row, _, error) = self.report_shown(&key);
        let record_failed = phase == Some(Phase::Done) && shown.is_some() && row.is_none();
        let editing = self.reports.panel.edit.is_some();
        let stream = shown
            .filter(|r| weekly && r.running())
            .map(|r| r.stream.clone())
            .unwrap_or_default();
        let stream_len = shown
            .filter(|r| r.running() && (weekly || !self.reports.panel.draft.is_empty()))
            .map_or(0, |r| r.stream.len());
        let has_body = (phase == Some(Phase::Done) && body.is_some()) || stream_len > 0 || editing;
        let chips = shown.map_or_else(Vec::new, |r| r.chips.clone());
        let stack_h = f32::from(self.reports.panel.stack.bounds.get().size.height);
        self.reports.panel.stack.has_body = has_body;
        let (report_b, report_end) = (
            self.reports.panel.stack.report_b.clone(),
            self.reports.panel.stack.report_end.clone(),
        );
        let head = if weekly {
            self.weekly_head(k, &key, phase, body.clone(), cx)
        } else {
            self.daily_head(k, phase, body.clone(), &chips, row.as_ref(), cx)
        };
        let st = &mut self.reports.panel.stack;
        if stream_len != st.stream_len {
            // 위로 읽으러 간 동안에는 새 글이 와도 자리를 빼앗지 않는다.
            let handle = if weekly { &st.stream } else { &st.report };
            if stream_len == 0 {
                handle.set_offset(point(px(0.), px(0.)));
            } else if st.stream_len == 0 || room(handle).1 < 2. {
                handle.scroll_to_bottom();
            }
            st.stream_len = stream_len;
        }
        let mut scroll = div()
            .id("report-scroll")
            .tag("report-scroll")
            .flex()
            .flex_col()
            .flex_shrink(1.)
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.reports.panel.stack.report)
            .pt(px(12.))
            .px(px(16.))
            .pb(px(16.));
        scroll = if weekly {
            self.weekly_body(
                k,
                &key,
                phase,
                &stream,
                body.clone(),
                row.clone(),
                scroll,
                cx,
            )
        } else {
            self.daily_body(k, phase, chips.is_empty(), row, scroll, cx)
        };
        if let (Some(Phase::Error), Some(e)) = (phase, error) {
            scroll = scroll.child(note(crate::form::Note::Error, e, k).mt(px(8.)));
        }
        if record_failed {
            scroll = scroll
                .child(note(crate::form::Note::Error, t("report.recordFailed"), k).mt(px(8.)));
        }
        if let Some(e) = self.reports.panel.op_error.clone() {
            scroll = scroll.child(note(crate::form::Note::Error, e, k).mt(px(8.)));
        }
        if self.reports.panel.saved {
            scroll = scroll.child(
                note(crate::form::Note::Ok, t("report.editSaved"), k)
                    .mt(px(8.))
                    .tag("report-saved"),
            );
        }
        scroll = scroll.child(
            canvas(move |b, _, _| report_end.set(b), |_, _, _, _| {})
                .w_full()
                .h(px(0.)),
        );
        let card_max = self.reports.panel.stack.card_max;
        let mut card = div()
            .tag(if weekly { "report-weekly" } else { "report" })
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .min_h_0()
            .border_1()
            .border_color(transparent_black())
            .rounded(px(16.))
            .bg(k.box_fill)
            .flex_grow(1.)
            .child(head)
            .child(scroll)
            .child(
                canvas(move |b, _, _| report_b.set(b), |_, _, _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            );
        if has_body {
            // 끈 적이 있으면 리포트도 그만큼 내준다 — 머리 띠와 몇 줄까지
            let min = if card_max.is_some() {
                REPORT_MIN
            } else {
                (stack_h * 0.4).min(300.)
            };
            card = card.flex_shrink(1000.).min_h(px(min));
        } else {
            card = card.flex_shrink_0();
        }
        card
    }

    /// 일간 머리 띠 — 편집 중엔 되돌릴 수 없는 동작(다시 생성, 지우기)을 감춘다
    fn daily_head(
        &self,
        k: &Tokens,
        phase: Option<Phase>,
        body: Option<String>,
        chips: &[Chip],
        row: Option<&Row>,
        cx: &mut Context<Self>,
    ) -> Div {
        let editing = self.reports.panel.edit.as_ref();
        let active = matches!(phase, Some(Phase::Collecting | Phase::Streaming));
        let saved = phase == Some(Phase::Done) && row.is_some() && !chips.is_empty();
        let mut head = report_head().child(eyebrow(k, "sparkles", t("report.title")));
        if (active || saved) && !chips.is_empty() && editing.is_none() {
            head = head.child(self.source_button(k, chips, row, cx));
        }
        head = head.child(div().flex_1());
        let actions: AnyElement = match (phase, editing) {
            (Some(Phase::Collecting | Phase::Streaming), _) => {
                let collecting = phase == Some(Phase::Collecting);
                let key = self.report_key();
                let square = k.text;
                let danger = k.danger;
                let stop = button("report-stop", k, false, collecting)
                    .group("report-stop")
                    .size(px(26.))
                    .px_0()
                    .justify_center()
                    .tooltip(tip(t("report.stopHint")))
                    .child(
                        div()
                            .size(px(9.))
                            .rounded(px(2.))
                            .bg(square)
                            .when(!collecting, |d| {
                                d.group_hover("report-stop", move |s| s.bg(danger))
                            }),
                    )
                    .when(!collecting, |d| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            this.cancel_report(&key);
                            cx.notify();
                        }))
                    });
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .text_size(px(12.))
                    .text_color(k.text_2)
                    .child(t(if collecting {
                        "report.collectingShort"
                    } else {
                        "report.writing"
                    }))
                    .child(stop)
                    .into_any_element()
            }
            (Some(Phase::Done), Some(e)) => div()
                .flex()
                .gap(px(2.))
                .child(
                    button("report-edit-cancel", k, false, false)
                        .child(t("common.cancel"))
                        .on_click(cx.listener(|this, _, _, cx| this.report_close_edit(cx))),
                )
                .child({
                    let dirty = e.dirty;
                    primary_button("report-edit-save", k, !dirty)
                        .child(t("common.save"))
                        .when(dirty, |d| {
                            d.on_click(cx.listener(|this, _, _, cx| this.report_save_edit(cx)))
                        })
                })
                .into_any_element(),
            (Some(Phase::Done), None) => {
                let body = body.unwrap_or_default();
                let copied = self.reports.panel.copied.is_some();
                div()
                    .flex()
                    .gap(px(2.))
                    .child(
                        icon_button("report-edit", "pencil", k, false)
                            .tooltip(tip(t("report.edit")))
                            .on_click({
                                let body = body.clone();
                                cx.listener(move |this, _, window, cx| {
                                    this.report_start_edit(body.clone(), window, cx)
                                })
                            }),
                    )
                    .child(
                        icon_button("report-regen", "refresh", k, false)
                            .tooltip(tip(t("report.regen")))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reports.panel.ask = Some(Ask::Regen);
                                cx.notify();
                            })),
                    )
                    .child(
                        icon_button_with(
                            "report-copy",
                            crate::copy_button::icon(
                                "report-copy",
                                copied,
                                13.,
                                k.text_2,
                                cx.reduce_motion(),
                            ),
                            k,
                            false,
                        )
                        .tooltip(tip(t("report.copy")))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.report_copy(body.clone(), cx)),
                        ),
                    )
                    .child(
                        icon_button("report-delete", "trash", k, true)
                            .tooltip(tip(t("common.delete")))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reports.panel.ask = Some(Ask::Delete);
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            }
            (None | Some(Phase::Empty | Phase::Error | Phase::Stopped), _) => {
                let future = self.date > dates::today_str(chrono::Local::now().timestamp_millis());
                let connected = crate::note_ai::ai_args(&self.db).is_some();
                let b = primary_button("report-generate", k, future)
                    .child(icon("sparkles", 13.).text_color(k.text))
                    .child(t(if connected {
                        "report.generate"
                    } else {
                        "report.connectGenerate"
                    }));
                if future {
                    b.tooltip(tip(t("report.futureNo"))).into_any_element()
                } else {
                    b.on_click(
                        cx.listener(|this, _, window, cx| this.report_generate(false, window, cx)),
                    )
                    .into_any_element()
                }
            }
        };
        head.when(saved && editing.is_none(), |h| {
            h.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .text_size(px(12.))
                    .text_color(k.text_2)
                    .child(icon("check", 14.).text_color(k.success))
                    .child(t("report.saved")),
            )
        })
        .child(actions)
    }

    fn source_button(
        &self,
        k: &Tokens,
        chips: &[Chip],
        row: Option<&Row>,
        cx: &mut Context<Self>,
    ) -> Div {
        const ID: &str = "report-sources";
        let open = self.reports.panel.sources_open;
        let reduce = cx.reduce_motion();
        let failed = chips.iter().any(|c| c.status == ChipStatus::Error);
        let label = t_with(
            if chips.len() == 1 {
                "report.source.one"
            } else {
                "report.source.count"
            },
            &[("n", &chips.len().to_string())],
        );
        let trigger = div().flex_none().child(
            button(ID, k, false, false)
                .relative()
                .h(px(24.))
                .px(px(8.))
                .gap(px(5.))
                .text_size(px(11.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(k.text_2)
                .child(
                    icon(if failed { "alert-triangle" } else { "layers" }, 13.)
                        .text_color(if failed { k.warning } else { k.text_2 }),
                )
                .child(label)
                .child(crate::menu::chevron(ID, open, 12., k.text_2, reduce))
                .child(crate::motion::measure(ID, 0))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.reports.panel.sources_open = !this.reports.panel.sources_open;
                    cx.notify();
                })),
        );
        if !open {
            return trigger;
        }
        let Some(anchor) = crate::motion::bounds(ID, 0) else {
            return trigger.children(crate::motion::frames(true));
        };
        use crate::task_list::{Status, Task};
        let tasks: Vec<_> = chips
            .iter()
            .filter(|c| c.status != ChipStatus::Mcp)
            .map(|c| Task {
                id: format!("report-chip-{}", c.id),
                label: src_label(&c.id),
                note: (c.status == ChipStatus::Ok).then(|| c.items.to_string()),
                status: match c.status {
                    ChipStatus::Ok => Status::Done,
                    ChipStatus::Error => Status::Failed,
                    ChipStatus::Pending => Status::Running,
                    ChipStatus::Mcp => Status::Pending,
                },
                tip: c.error.clone(),
            })
            .collect();
        let apps: Vec<_> = chips
            .iter()
            .filter(|c| c.status == ChipStatus::Mcp)
            .map(|c| src_label(&c.id))
            .collect();
        let popup = div()
            .id("report-source-list")
            .tag("report-source-list")
            .occlude()
            .w(px(236.))
            .max_h(px(280.))
            .overflow_y_scroll()
            .p(px(14.))
            .rounded(px(13.))
            .bg(k.surface)
            .shadow(k.shadow())
            .text_size(px(12.))
            .font_weight(FontWeight::NORMAL)
            .text_color(k.text_2)
            .whitespace_normal()
            .child(crate::task_list::list(
                "report-tasks",
                div()
                    .text_size(px(11.))
                    .child(t("report.source.activity"))
                    .into_any_element(),
                None,
                &tasks,
                k,
                reduce,
            ))
            .when(!apps.is_empty(), |d| {
                d.child(
                    div()
                        .mt(px(6.))
                        .border_t_1()
                        .border_color(k.border)
                        .pt(px(9.))
                        .text_size(px(11.))
                        .child(t("report.source.apps"))
                        .child(
                            div()
                                .mt(px(5.))
                                .text_size(px(12.))
                                .text_color(k.text)
                                .child(apps.join(", ")),
                        ),
                )
            })
            .when_some(row, |d, r| d.child(div().mt(px(8.)).child(stamp(k, r))))
            .on_mouse_down_out(cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                if !anchor.contains(&e.position) {
                    this.close_report_sources();
                    cx.notify();
                }
            }));
        trigger.child(
            deferred(
                anchored()
                    .position(point(anchor.left(), anchor.bottom() + px(6.)))
                    .snap_to_window_with_margin(px(10.))
                    .child(popup),
            )
            .with_priority(1),
        )
    }

    fn daily_body(
        &self,
        k: &Tokens,
        phase: Option<Phase>,
        show_meta: bool,
        row: Option<Row>,
        mut d: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let today = dates::today_str(chrono::Local::now().timestamp_millis());
        let reduce = cx.reduce_motion();
        match phase {
            None => {
                d = d.child(hint(
                    k,
                    t(if self.date > today {
                        "report.hintFuture"
                    } else {
                        "report.hintIdle"
                    }),
                ))
            }
            Some(Phase::Collecting | Phase::Streaming) => {
                let draft = &self.reports.panel.draft;
                if draft.is_empty() {
                    let label = t(if phase == Some(Phase::Collecting) {
                        "report.collecting"
                    } else {
                        "report.preparing"
                    });
                    d = d.child(
                        div()
                            .tag("report-thinking")
                            .text_size(px(13.5))
                            .line_height(relative(1.7))
                            .child(crate::text_loading::text(
                                if phase == Some(Phase::Collecting) {
                                    "report-collecting"
                                } else {
                                    "report-thinking"
                                },
                                &label,
                                k.text_2,
                                reduce,
                            )),
                    );
                } else {
                    d = d.child(draft.view(k, reduce));
                }
            }
            Some(Phase::Done) => {
                if show_meta {
                    d = d.child(self.daily_meta(k, row));
                }
                d = if let Some(edit) = self.reports.panel.edit.as_ref() {
                    d.child(self.report_edit_split(k, edit, cx))
                        .child(hint(k, t("report.editHint")))
                } else {
                    d.child(self.report_markdown(k, cx))
                };
            }
            Some(Phase::Empty) => d = d.child(empty_note(k, t("report.empty"))),
            Some(Phase::Error | Phase::Stopped) => {}
        }
        d
    }

    /// 완성 메타 — 근거 소스 태그, 실패한 소스, 시각과 모델
    fn daily_meta(&self, k: &Tokens, row: Option<Row>) -> Div {
        let sources: Vec<Json> = row
            .as_ref()
            .and_then(|r| r.get("sources_json")?.as_str())
            .and_then(|s| serde_json::from_str::<Json>(s).ok())
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default();
        let id = |s: &Json| s["id"].as_str().unwrap_or_default().to_string();
        let mut meta = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .mb(px(12.));
        for s in sources.iter().filter(|s| {
            s["ok"].as_bool() == Some(true)
                && (s["items"].as_f64().unwrap_or(0.) > 0. || s["mcp"].as_bool() == Some(true))
        }) {
            meta = meta.child(chip(k).child(format!("#{}", src_label(&id(s)))));
        }
        for (i, s) in sources
            .iter()
            .filter(|s| s["ok"].as_bool() != Some(true))
            .enumerate()
        {
            meta = meta.child(
                chip(k)
                    .id(ElementId::Name(format!("report-src-failed-{i}").into()))
                    .border_dashed()
                    .text_color(k.text_3)
                    .tooltip(tip(t("report.srcFailedTitle")))
                    .child(t_with("report.srcFailed", &[("name", &src_label(&id(s)))])),
            );
        }
        meta.when_some(row, |d, r| d.child(stamp(k, &r)))
    }

    /// 완성 본문 — 노트와 같은 마크다운(13.5px)
    fn report_markdown(&self, k: &Tokens, cx: &mut Context<Self>) -> Div {
        let on_link = open_link();
        let mut d = div().tag("report-body").flex().flex_col();
        if let Some((_, blocks)) = self.reports.panel.blocks.as_ref() {
            for (i, b) in blocks.iter().enumerate() {
                d = d.child(match b {
                    Block::Text(state) => {
                        crate::markdown::report(state, on_link.clone(), k).into_any_element()
                    }
                    other => self.note_block(other, 2_000_000 + i as u64, &on_link, k, cx),
                });
            }
        }
        d
    }

    /// 편집 — 왼쪽 원문 | 오른쪽 미리보기(노트 편집과 같은 문법), 높이 440 고정, 둘 다 제 안에서 구른다
    fn report_edit_split(&self, k: &Tokens, edit: &ReportEdit, cx: &mut Context<Self>) -> Div {
        let on_link = open_link();
        let split = self.reports.panel.stack.split.clone();
        div()
            .relative()
            .flex()
            .gap(px(12.))
            .h(px(440.))
            .mb(px(8.))
            .child(
                canvas(move |b, _, _| split.set(b), |_, _, _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(k.border_strong)
                    .bg(k.surface)
                    .py(px(9.))
                    .px(px(11.))
                    .font_family(crate::markdown::MONO)
                    .text_size(px(13.))
                    .line_height(relative(1.7))
                    .child(Textarea::new(&edit.state).appearance(false).h(relative(1.))),
            )
            .child(
                div()
                    .id("report-preview")
                    .tag("report-preview")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.reports.panel.stack.preview)
                    .rounded(px(8.))
                    .border_1()
                    .border_color(k.border)
                    .bg(k.surface)
                    .py(px(9.))
                    .px(px(18.))
                    .flex()
                    .flex_col()
                    .children(edit.preview.iter().enumerate().map(|(i, b)| match b {
                        Block::Text(state) => {
                            crate::markdown::report(state, on_link.clone(), k).into_any_element()
                        }
                        other => self.note_block(other, 3_000_000 + i as u64, &on_link, k, cx),
                    })),
            )
    }

    /// 흐르는 글 — 고정폭 평문, 최대 420 에서 구르고 깜빡이는 캐럿
    fn stream_box(&self, k: &Tokens, stream: &str, reduce: bool) -> Stateful<Div> {
        let caret = div().w(px(7.)).h(px(15.)).rounded(px(1.)).bg(k.text);
        let caret = if reduce {
            caret.into_any_element()
        } else {
            caret
                .with_animation(
                    "report-caret",
                    Animation::new(Duration::from_millis(1000)).repeat(),
                    |d, x| d.opacity(if x < 0.5 { 1. } else { 0. }),
                )
                .into_any_element()
        };
        div()
            .id("report-stream")
            .tag("report-stream")
            .max_h(px(420.))
            .overflow_y_scroll()
            .track_scroll(&self.reports.panel.stack.stream)
            .px(px(16.))
            .py(px(14.))
            .border_1()
            .border_color(k.border)
            .rounded(px(8.))
            .bg(k.surface_2)
            .font_family(crate::markdown::MONO)
            .text_size(px(12.5))
            .line_height(relative(1.65))
            .text_color(k.text)
            .child({
                // 캐럿은 마지막 줄 끝에 붙는다 — 앞줄들은 한 덩어리, 마지막 줄만 캐럿과 한 줄로
                let (head, last) = match stream.rfind('\n') {
                    Some(i) => (Some(stream[..i].to_string()), stream[i + 1..].to_string()),
                    None => (None, stream.to_string()),
                };
                div()
                    .flex()
                    .flex_col()
                    .when_some(head, |d, h| d.child(h))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(1.))
                            // 새 단어는 늘 마지막 줄에 온다 — 거기서만 하나씩 드러난다
                            .when(!last.is_empty(), |d| {
                                d.child(crate::stream_text::text(
                                    "report-stream",
                                    &last,
                                    k.text,
                                    reduce,
                                ))
                            })
                            .child(caret),
                    )
            })
    }

    /// 주간 머리 띠 — 제목 + 범위(이 본문은 앱 밖으로 복사돼 나가 어느 주인지가 함께 가야 한다)
    fn weekly_head(
        &self,
        k: &Tokens,
        key: &str,
        phase: Option<Phase>,
        body: Option<String>,
        cx: &mut Context<Self>,
    ) -> Div {
        let week = key.trim_start_matches("w:").to_string();
        let days = dates::week_days(&week);
        let range = format!(
            "{} \u{2013} {}",
            dates::format_day_short(&week),
            dates::format_day_short(&days[6])
        );
        let today = dates::today_str(chrono::Local::now().timestamp_millis());
        let future = week > today;
        let have = self.reports.panel.sources.as_ref().map(|s| {
            s.iter()
                .filter(|d| {
                    d.body
                        .as_deref()
                        .is_some_and(|b| !amber_gpui::vault::js_trim(b).is_empty())
                })
                .count()
        });
        let busy = phase == Some(Phase::Streaming);
        let connected = crate::note_ai::ai_args(&self.db).is_some();
        let reduce = cx.reduce_motion();
        let label = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(eyebrow(k, "calendar-check", t("report.weekly.title")))
            .child(div().text_size(px(11.)).text_color(k.text_3).child(range))
            .when(busy, |d| d.child(busy_dot(k, reduce)));
        let actions: AnyElement = match phase {
            Some(Phase::Done) => {
                let body = body.unwrap_or_default();
                let copied = self.reports.panel.copied.is_some();
                div()
                    .flex()
                    .gap(px(2.))
                    .child(
                        icon_button("report-regen", "refresh", k, false)
                            .tooltip(tip(t("report.regen")))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reports.panel.ask = Some(Ask::Regen);
                                cx.notify();
                            })),
                    )
                    .child(
                        icon_button_with(
                            "report-copy",
                            crate::copy_button::icon(
                                "report-copy",
                                copied,
                                13.,
                                k.text_2,
                                cx.reduce_motion(),
                            ),
                            k,
                            false,
                        )
                        .tooltip(tip(t("report.weekly.copy")))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.report_copy(body.clone(), cx)),
                        ),
                    )
                    .child(
                        icon_button("report-delete", "trash", k, true)
                            .tooltip(tip(t("common.delete")))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reports.panel.ask = Some(Ask::Delete);
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            }
            None | Some(Phase::Empty | Phase::Error | Phase::Stopped) => {
                let off = future || have == Some(0);
                let b = primary_button("report-generate", k, off)
                    .child(icon("sparkles", 13.).text_color(k.text))
                    .child(t(if connected {
                        "report.weekly.generate"
                    } else {
                        "report.connectGenerate"
                    }));
                if future {
                    b.tooltip(tip(t("report.weekly.futureNo")))
                        .into_any_element()
                } else if off {
                    b.into_any_element()
                } else {
                    b.on_click(
                        cx.listener(|this, _, window, cx| this.report_generate(false, window, cx)),
                    )
                    .into_any_element()
                }
            }
            _ => div().into_any_element(),
        };
        report_head()
            .child(label)
            .child(div().flex_1())
            .child(actions)
    }

    #[allow(clippy::too_many_arguments)]
    fn weekly_body(
        &self,
        k: &Tokens,
        key: &str,
        phase: Option<Phase>,
        stream: &str,
        body: Option<String>,
        row: Option<Row>,
        mut d: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let week = key.trim_start_matches("w:").to_string();
        let end = dates::week_days(&week)[6].clone();
        let today = dates::today_str(chrono::Local::now().timestamp_millis());
        let future = week > today;
        let current = !future && end >= today;
        let reduce = cx.reduce_motion();
        let streaming = phase == Some(Phase::Streaming);
        // ① 커버리지 — 어느 날이 재료로 들어가고 어느 날이 빠지는지 먼저 밝힌다
        if !streaming && let Some(sources) = self.reports.panel.sources.as_ref() {
            let has = |s: &WeekDaySource| {
                s.body
                    .as_deref()
                    .is_some_and(|b| !amber_gpui::vault::js_trim(b).is_empty())
            };
            let have = sources.iter().filter(|s| has(s)).count();
            let missing = sources.len() - have;
            let mut row_el = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(4.))
                .mb(px(8.));
            for s in sources {
                let on = has(s);
                let c = chip(k).min_w(px(22.)).justify_center();
                row_el = row_el.child(if on {
                    c.bg(k.surface_2)
                        .text_color(k.text)
                        .child(s.weekday.clone())
                } else {
                    c.bg(transparent_black())
                        .border_dashed()
                        .border_color(k.border_strong)
                        .text_color(k.text_3)
                        .child(s.weekday.clone())
                });
            }
            let count = if have > 0 {
                let mut c = t_with("report.weekly.coverage", &[("n", &have.to_string())]);
                if missing > 0 {
                    c.push(' ');
                    c.push_str(&t_with(
                        "report.weekly.missingDays",
                        &[("n", &missing.to_string())],
                    ));
                }
                c
            } else {
                t("report.weekly.noSources")
            };
            row_el = row_el.child(
                div()
                    .ml(px(4.))
                    .text_size(px(11.))
                    .text_color(k.text_3)
                    .child(count),
            );
            d = d.child(row_el);
        }
        if current && !matches!(phase, Some(Phase::Done | Phase::Streaming)) {
            d = d.child(hint(k, t("report.weekly.currentWeek")));
        }
        match phase {
            Some(Phase::Streaming) => {
                let wk = week.clone();
                d = d.child(
                    div().flex().justify_end().mt(px(6.)).mb(px(2.)).child(
                        stop_button(k, false)
                            .tooltip(tip(t("report.stopHint")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.cancel_report(&weekly_key(&wk));
                                cx.notify();
                            })),
                    ),
                );
                d = if !stream.is_empty() {
                    d.child(self.stream_box(k, stream, reduce))
                } else {
                    d.child(thinking(k, t("report.weekly.summarizing"), reduce))
                };
            }
            Some(Phase::Done) => {
                let mut meta = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.))
                    .mb(px(12.));
                if let Some(r) = row.as_ref() {
                    let n = r
                        .get("sources_json")
                        .and_then(Json::as_str)
                        .and_then(|s| serde_json::from_str::<Json>(s).ok())
                        .and_then(|v| v.as_array().map(Vec::len))
                        .unwrap_or(0);
                    meta = meta
                        .child(
                            chip(k)
                                .child(t_with("report.weekly.builtFrom", &[("n", &n.to_string())])),
                        )
                        .child(stamp(k, r));
                }
                d = d.child(meta).child(
                    div()
                        .tag("report-week-body")
                        .text_size(px(13.))
                        .line_height(relative(1.7))
                        .text_color(k.text)
                        .child(body.unwrap_or_default()),
                );
            }
            Some(Phase::Empty) => d = d.child(empty_note(k, t("report.weekly.empty"))),
            _ => {}
        }
        d
    }

    /// 묻는 창들 — 다시 생성, 지우기, 초안 버리기, 다시 생성 실패(직전 리포트는 그대로)
    pub(crate) fn report_modal(&self, k: &Tokens, cx: &mut Context<Self>) -> Option<Div> {
        if self.section != crate::Section::Todo {
            return None;
        }
        let key = self.report_key();
        let weekly = key.starts_with("w:");
        let close = || {
            cx.listener(|this, _, _, cx| {
                this.reports.panel.ask = None;
                cx.notify();
            })
        };
        let cancel = |label: String| {
            button("report-ask-cancel", k, false, false)
                .child(label)
                .on_click(close())
        };
        if let Some(ask) = self.reports.panel.ask {
            let w = |a: &'static str, b: &'static str| t(if weekly { a } else { b });
            return Some(match ask {
                Ask::Regen => crate::dialog::shell(
                    k,
                    "report-regen",
                    440.,
                    w("report.weekly.regenTitle", "report.regenTitle"),
                    div()
                        .child(w("report.weekly.regenBody", "report.regenBody"))
                        .into_any_element(),
                    vec![
                        cancel(t("common.cancel")),
                        danger_button("report-ask-regen", k)
                            .child(t("report.regen"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.reports.panel.ask = None;
                                this.report_generate(true, window, cx);
                            })),
                    ],
                    close(),
                ),
                Ask::Delete => crate::dialog::shell(
                    k,
                    "report-delete",
                    440.,
                    w("report.weekly.deleteTitle", "report.deleteTitle"),
                    div()
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .child(key.trim_start_matches("w:").to_string()),
                        )
                        .child(w("report.weekly.deleteBody", "report.deleteBody"))
                        .into_any_element(),
                    vec![
                        cancel(t("common.cancel")),
                        danger_button("report-ask-delete", k)
                            .child(t("common.delete"))
                            .on_click(cx.listener(|this, _, _, cx| this.report_remove(cx))),
                    ],
                    close(),
                ),
                Ask::Discard => crate::dialog::shell(
                    k,
                    "report-discard",
                    440.,
                    t("common.unsaved.title"),
                    div().child(t("common.unsaved.body")).into_any_element(),
                    vec![
                        cancel(t("common.unsaved.keep")),
                        danger_button("report-ask-discard", k)
                            .child(t("common.unsaved.discard"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reports.panel.ask = None;
                                this.reports.panel.edit = None;
                                cx.notify();
                            })),
                    ],
                    close(),
                ),
            });
        }
        let failed = self.report_shown(&key).4?;
        let stopped = self.reports.runs.get(&key)?.phase == Phase::Stopped;
        let (k1, k2) = (key.clone(), key);
        Some(crate::dialog::shell(
            k,
            "report-failed",
            440.,
            t(if stopped {
                "report.stopped"
            } else {
                "report.failedTitle"
            }),
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(failed)
                .when(!stopped, |d| {
                    d.child(
                        div()
                            .text_size(px(12.))
                            .text_color(k.text_3)
                            .child(t("report.failedKept")),
                    )
                })
                .into_any_element(),
            vec![
                button("report-failed-close", k, false, false)
                    .child(t("common.close"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.reports.runs.clear(&k1);
                        cx.notify();
                    })),
            ],
            cx.listener(move |this, _, _, cx| {
                this.reports.runs.clear(&k2);
                cx.notify();
            }),
        ))
    }
}

/// 리포트 링크는 브라우저로
fn open_link() -> crate::markdown::OnLink {
    Arc::new(|url, _, _, cx| cx.open_url(url))
}

fn report_head() -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(8.))
        .min_h(px(26.))
        .pt(px(14.))
        .px(px(16.))
        .pb(px(10.))
        .border_b_1()
        .border_color(transparent_black())
}

/// .report-eyebrow — 작은 대문자 제목
fn eyebrow(k: &Tokens, name: &'static str, label: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(11.))
        .font_weight(FontWeight::BOLD)
        .text_color(k.text_3)
        .child(icon(name, 12.).text_color(k.text_3))
        .child(label.to_uppercase())
}

fn hint(k: &Tokens, text: String) -> Div {
    div()
        .text_size(px(12.5))
        .line_height(relative(1.6))
        .text_color(k.text_3)
        .child(text)
}

/// 활동 없음 — 왼쪽 바 + 옅은 바탕(색으로 칠하지 않는다)
fn empty_note(k: &Tokens, text: String) -> Div {
    hint(k, text)
        .px(px(14.))
        .py(px(10.))
        .bg(k.surface_2)
        .border_l(px(2.))
        .border_color(k.text)
        .rounded_r(px(6.))
        .tag("report-empty")
}

/// 시각 · 모델 — 오른쪽 끝
fn stamp(k: &Tokens, r: &Row) -> Div {
    let at = r.get("created_at").and_then(Json::as_f64).unwrap_or(0.) as i64;
    let model = r.get("model").and_then(Json::as_str).unwrap_or_default();
    let mut s = hhmm(at);
    if !model.is_empty() {
        // 지금 앱과 같은 구분자(U+00B7)
        s.push_str(" \u{b7} ");
        s.push_str(model);
    }
    div()
        .ml_auto()
        .text_size(px(11.))
        .text_color(k.text_3)
        .child(s)
}

/// .btn-danger.btn-sm '중단' — 수집 중엔 꺼진다(생성 단계에서만 멈출 수 있다)
fn stop_button(k: &Tokens, disabled: bool) -> Stateful<Div> {
    danger_button("report-stop", k)
        .child(icon("x", 13.).text_color(k.danger))
        .child(t("report.stop"))
        .when(disabled, |d| d.opacity(0.5).cursor_default())
}

/// .ai-thinking — 넓게 빈 대기: 생각하는 구(§8.20) 하나에 라벨은 가만히. 한 대기 상태에 모션은 하나다(§8.18)
fn thinking(k: &Tokens, label: String, reduce: bool) -> Div {
    div()
        .tag("report-thinking")
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .pt(px(14.))
        .pb(px(24.))
        .child(crate::thinking_sphere::thinking_sphere(
            "report-thinking-sphere",
            k,
            reduce,
        ))
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(k.text_2)
                .child(label),
        )
}

/// .rail-busy — 주간 머리의 생성 중 맥동 점
fn busy_dot(k: &Tokens, reduce: bool) -> AnyElement {
    let dot = div().size(px(6.)).rounded_full().bg(k.text);
    if reduce {
        dot.opacity(0.85).into_any_element()
    } else {
        dot.with_animation(
            "report-weekly-busy",
            Animation::new(Duration::from_millis(1100)).repeat(),
            |d, x| d.opacity(0.3 + 0.7 * (1. - (std::f32::consts::PI * 2. * x).cos()) / 2.),
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{CARD_MIN, FoldInput, FoldStep, clamp_split, fold_wheel, src_label};

    #[test]
    fn report_sources_keep_names_readable() {
        assert_eq!(src_label("plugin:slack:slack"), "Slack");
        assert_eq!(src_label("plugin:Notion:notion"), "Notion");
        assert_eq!(src_label("claude.ai Gmail"), "Gmail");
        assert_eq!(src_label("custom-server"), "custom-server");
    }

    // useStackSplit.test.ts 의 갈래 그대로
    #[test]
    fn the_split_follows_the_cursor_within_both_minimums() {
        assert_eq!(clamp_split(300., 40., 200.), 340.);
        assert_eq!(clamp_split(300., -60., 200.), 240.);
        // 리포트가 내줄 수 있는 만큼만 커진다
        assert_eq!(clamp_split(300., 500., 200.), 500.);
        // 할 일 카드는 최소 높이 아래로 줄지 않는다
        assert_eq!(clamp_split(300., -500., 200.), CARD_MIN);
        // 리포트가 이미 최소 높이면 더 커지지 않고, 줄이는 쪽은 그대로 된다
        assert_eq!(clamp_split(300., 50., -20.), 300.);
        assert_eq!(clamp_split(300., -50., -20.), 250.);
        // 접혀서 보이는 높이가 최소보다 작아도 최소에서 시작한다
        assert_eq!(clamp_split(90., 0., 300.), CARD_MIN);
    }

    const BASE: FoldInput = FoldInput {
        dy: 0.,
        folded: false,
        acc: 0.,
        list_below: false,
        inner_above: false,
    };

    fn step(f: impl FnOnce(&mut FoldInput)) -> FoldStep {
        let mut s = BASE;
        f(&mut s);
        fold_wheel(s)
    }

    #[test]
    fn scrolling_down_folds_the_card_once_the_flick_is_long_enough() {
        // 짧은 굴림은 모으기만 하고 먹는다(카드가 반쯤 걸친 채 멈추지 않게)
        let short = step(|s| s.dy = 10.);
        assert_eq!((short.folded, short.acc, short.eaten), (false, 10., true));
        let flip = step(|s| {
            s.dy = 20.;
            s.acc = 10.;
        });
        assert_eq!((flip.folded, flip.acc, flip.eaten), (true, 0., true));
        // 목록이 아래로 더 구를 수 있으면 목록이 먼저
        let list = step(|s| {
            s.dy = 60.;
            s.list_below = true;
        });
        assert_eq!((list.folded, list.eaten), (false, false));
    }

    #[test]
    fn scrolling_up_at_the_report_top_brings_the_card_back() {
        let back = step(|s| {
            s.folded = true;
            s.dy = -40.;
        });
        assert_eq!((back.folded, back.eaten), (false, true));
        // 리포트가 위로 더 구를 수 있으면 리포트가 먼저
        let inner = step(|s| {
            s.folded = true;
            s.dy = -40.;
            s.inner_above = true;
        });
        assert_eq!((inner.folded, inner.eaten), (true, false));
        // 접힌 채 아래로는 리포트가 구른다, 방향을 바꾸면 모은 굴림은 버린다
        let down = step(|s| {
            s.folded = true;
            s.dy = 30.;
            s.acc = 12.;
        });
        assert_eq!((down.folded, down.acc, down.eaten), (true, 0., false));
    }
}
