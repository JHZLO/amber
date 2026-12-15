// DB 연결 모달 — 계정 방식 두 갈래(고르는 카드) 아래에 단계 판(.claude/DESIGN.md §7.12): 접속할 곳 → 로그인(= 연결 확인) →
// 스키마 → 이름. 새 연결과 편집이 같이 쓴다 — 편집은 모든 단계가 끝난 채 이름 단계에서 연다.
// 비밀번호는 저장하는 순간 한 번 키체인에 넣는다 — 프로필(SQLite)엔 들어가지 않고, 편집은 "키체인에 저장됨"만 보인다.
// 동기화는 여기서 하지 않는다: 저장하면 ERD 트리가 행마다 진행을 보이며 스키마를 읽는다(모달이 기다리지 않게).

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use amber_core::ai::AiError;
use amber_core::dbconn::{DbProfile, DbTestResult};
use amber_gpui::dbconn::{DbConnection, DbSchemaPref, env_label, folder_name_for};
use amber_gpui::i18n::{t, t_with};
use gpui_kit::component::Sizable;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::Spike;
use crate::assets::icon;
use crate::day_card::{Tag, button, primary_button};
use crate::menu::{MenuItem, select_menu};
use crate::note_ai_view::{field_label, glass, hint};
use crate::step_panel::{self, Mark};
use crate::theme::{TabularNums, Tokens};

const ENVS: [&str; 3] = ["dev", "staging", "prod"];
const ENV_IDS: [&str; 3] = [
    "erd-conn-env-dev",
    "erd-conn-env-staging",
    "erd-conn-env-prod",
];
const TLS: [&str; 3] = ["preferred", "required", "disabled"];
/// 6열 격자의 칸 사이
const GAP: f32 = 14.;

/// 단계 판의 차례
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub enum Step {
    Where,
    SignIn,
    Schemas,
    Name,
}

const STEPS: [(Step, &str, &str, &str); 4] = [
    (Step::Where, "1", "erd.db.step.where", "erd-conn-edit-where"),
    (
        Step::SignIn,
        "2",
        "erd.db.step.signIn",
        "erd-conn-edit-signin",
    ),
    (
        Step::Schemas,
        "3",
        "erd.db.step.schemas",
        "erd-conn-edit-schemas",
    ),
    (Step::Name, "4", "erd.db.step.name", "erd-conn-edit-name"),
];

pub struct ConnModal {
    /// 편집 대상. None = 새 연결
    pub editing: Option<DbConnection>,
    /// 펼친 단계
    pub step: Step,
    /// 지금까지 연 가장 먼 단계 — 그 안에서 끝난 단계는 요약 한 줄 + [수정]으로 접힌다
    reached: Step,
    /// 계정 방식 카드를 골랐나 — 새 연결은 고르기 전엔 단계 판이 없다
    chosen: bool,
    name: Entity<InputState>,
    host: Entity<InputState>,
    port: Entity<InputState>,
    user: Entity<InputState>,
    password: Entity<InputState>,
    command: Entity<InputState>,
    schema_text: Entity<TextareaState>,
    pub env: String,
    pub tls: String,
    /// 계정을 스키마마다 명령으로 받는가(아니면 키체인의 비밀번호 하나)
    pub by_command: bool,
    /// 편집에서 비밀번호 칸을 열었나 — 기본은 "키체인에 저장됨"
    change_pw: bool,
    show_pw: bool,
    pub testing: bool,
    /// 확인 실패는 저장 실패와 자리가 다르다(확인 칸 안)
    pub test_error: Option<String>,
    pub test: Option<DbTestResult>,
    pub error: Option<String>,
    pub prefs: Vec<DbSchemaPref>,
    labels: HashMap<String, Entity<InputState>>,
    /// 감사(_aud) 표 포함 — 새 연결의 기본. 편집에선 건드렸을 때만 모든 스키마에 다시 적용한다
    include_audit: bool,
    audit_touched: bool,
    pub busy: bool,
    tls_open: bool,
    tls_anchor: Rc<Cell<Bounds<Pixels>>>,
    form_w: Rc<Cell<f32>>,
    task: Option<Task<()>>,
}

fn port_of(s: &str) -> Option<u16> {
    let s = s.trim();
    if s.is_empty() || s.len() > 5 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<u32>()
        .ok()
        .filter(|n| (1..=65535).contains(n))
        .map(|n| n as u16)
}

/// 계정 명령 연결의 스키마 칸 → 이름 목록. 쉼표, 공백, 줄바꿈 어느 것으로 나눠도 된다
fn schema_list_of(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in text.split(|c: char| c == ',' || c.is_whitespace()) {
        if !s.is_empty() && !out.iter().any(|x| x == s) {
            out.push(s.to_string());
        }
    }
    out
}

/// 확인에 실패한 스키마의 이유 — 행이 이미 이름을 말하니 detail 앞의 "스키마: " 는 뗀다
fn fail_reason(name: &str, e: &AiError) -> String {
    let prefix = format!("{name}: ");
    let detail = e
        .detail
        .as_deref()
        .map(|d| d.strip_prefix(&prefix).unwrap_or(d).to_string());
    crate::ai::err_text(&AiError {
        code: e.code.clone(),
        message: e.message.clone(),
        detail,
    })
}

fn tls_label(v: &str) -> String {
    t(&format!("erd.db.tls.{v}"))
}

impl ConnModal {
    pub(crate) fn close_tls_menu(&mut self) -> bool {
        std::mem::take(&mut self.tls_open)
    }

    /// 닫기 전에 묻기(close_dirty)가 세는 입력칸
    pub(crate) fn field_ids(&self) -> Vec<EntityId> {
        let mut ids = vec![
            self.name.entity_id(),
            self.host.entity_id(),
            self.port.entity_id(),
            self.user.entity_id(),
            self.password.entity_id(),
            self.command.entity_id(),
            self.schema_text.entity_id(),
        ];
        ids.extend(self.labels.values().map(|e| e.entity_id()));
        ids
    }

    fn value(e: &Entity<InputState>, cx: &App) -> String {
        e.read(cx).value().to_string()
    }

    fn pw_stored(&self) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|c| c.credential_command.is_empty())
    }

    fn schema_list(&self, cx: &App) -> Vec<String> {
        schema_list_of(&self.schema_text.read(cx).value())
    }

    fn where_valid(&self, cx: &App) -> bool {
        let v = |e: &Entity<InputState>| Self::value(e, cx);
        !v(&self.host).trim().is_empty() && port_of(&v(&self.port)).is_some()
    }

    /// 접속 정보와 계정이 다 찼나(이름은 비워도 된다 — 환경 이름을 쓴다)
    fn fields_valid(&self, cx: &App) -> bool {
        let v = |e: &Entity<InputState>| Self::value(e, cx);
        self.where_valid(cx)
            && if self.by_command {
                !v(&self.command).trim().is_empty() && !self.schema_list(cx).is_empty()
            } else {
                !v(&self.user).trim().is_empty()
                    && (self.pw_stored() && !self.change_pw || !v(&self.password).is_empty())
            }
    }

    pub(crate) fn name_value(&self, cx: &App) -> String {
        let name = Self::value(&self.name, cx).trim().to_string();
        if name.is_empty() {
            env_label(&self.env)
        } else {
            name
        }
    }

    /// 접속 정보가 바뀌었다 — 직전 확인은 다른 서버 얘기다. 새 연결은 스키마부터 다시 연다
    fn forget_test(&mut self) {
        self.test = None;
        self.test_error = None;
        if self.editing.is_none() && self.reached > Step::SignIn {
            self.reached = Step::SignIn;
        }
    }

    /// 접힌 단계가 끝났나 — 연 적이 있고 지금도 유효하면. 새 연결의 로그인은 확인까지 해야 끝난다
    fn step_done(&self, s: Step, cx: &App) -> bool {
        s <= self.reached
            && match s {
                Step::Where => self.where_valid(cx),
                Step::SignIn => {
                    self.test.is_some() || self.editing.is_some() && self.fields_valid(cx)
                }
                Step::Schemas => self.test.is_some() || self.editing.is_some(),
                Step::Name => true,
            }
    }

    fn enabled_count(&self) -> usize {
        self.prefs.iter().filter(|p| p.enabled).count()
    }

    fn failed_count(&self) -> usize {
        self.test.as_ref().map_or(0, |r| {
            r.schemas.iter().filter(|s| s.error.is_some()).count()
        })
    }

    fn ok_count(&self) -> usize {
        self.test.as_ref().map_or(0, |r| r.schemas.len()) - self.failed_count()
    }

    /// 저장할 스키마 목록 — 새 연결이거나 감사 체크를 건드렸으면 모든 스키마에 적용한다
    fn prefs_to_save(&self) -> Vec<DbSchemaPref> {
        if self.editing.is_some() && !self.audit_touched {
            return self.prefs.clone();
        }
        self.prefs
            .iter()
            .map(|p| DbSchemaPref {
                audit: (!self.include_audit).then_some(false),
                ..p.clone()
            })
            .collect()
    }
}

impl Spike {
    /// 모달을 연다 — 편집이면 그 연결의 값으로
    pub(crate) fn open_conn_modal(
        &mut self,
        conn: Option<DbConnection>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let c = conn.as_ref();
        let mut input = |v: String, ph: Option<String>, masked: bool, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut s = InputState::new(window, cx).default_value(v).masked(masked);
                if let Some(ph) = ph {
                    s = s.placeholder(ph);
                }
                s
            })
        };
        let env = c.map_or("dev".to_string(), |c| c.env.clone());
        // 비워 두면 환경 이름이 이름이 된다 — 자리표시가 그걸 보인다(환경을 바꾸면 따라 바뀐다)
        let name = input(
            c.map(|c| c.name.clone()).unwrap_or_default(),
            Some(env_label(&env)),
            false,
            cx,
        );
        let host = input(
            c.map_or("127.0.0.1".into(), |c| c.host.clone()),
            None,
            false,
            cx,
        );
        let port = input(
            c.map_or("3306".into(), |c| c.port.to_string()),
            None,
            false,
            cx,
        );
        let user = input(
            c.map(|c| c.username.clone()).unwrap_or_default(),
            None,
            false,
            cx,
        );
        let password = input(String::new(), None, true, cx);
        let command = input(
            c.map(|c| c.credential_command.clone()).unwrap_or_default(),
            Some("~/bin/db-credential {schema}".into()),
            false,
            cx,
        );
        let by_command = c.is_some_and(|c| !c.credential_command.is_empty());
        let schema_text = cx.new(|cx| {
            let mut s = TextareaState::new(window, cx)
                .auto_grow(3, 3)
                .placeholder(t("erd.db.field.schemaListPh"));
            if by_command && let Some(c) = c {
                let names: Vec<&str> = c.schemas.iter().map(|p| p.name.as_str()).collect();
                s.set_value(names.join(", "), window, cx);
            }
            s
        });
        // 접속 정보를 고치면 직전 확인은 다른 서버 얘기다 — 다시 확인하게 한다. Enter = 그 단계의 다음
        for (e, touch) in [
            (&name, false),
            (&host, true),
            (&port, true),
            (&user, true),
            (&password, true),
            (&command, true),
        ] {
            cx.subscribe_in(e, window, move |this, _, ev: &InputEvent, window, cx| {
                match ev {
                    InputEvent::Change => {
                        if let Some(m) = this.erd.conn.as_mut()
                            && touch
                        {
                            m.forget_test();
                        }
                    }
                    InputEvent::PressEnter { .. } => this.conn_advance(window, cx),
                    _ => {}
                }
                cx.notify();
            })
            .detach();
        }
        cx.subscribe_in(&schema_text, window, |this, _, ev: &InputEvent, _, cx| {
            if let (InputEvent::Change, Some(m)) = (ev, this.erd.conn.as_mut()) {
                m.forget_test();
            }
            cx.notify();
        })
        .detach();
        let include_audit = !c.is_some_and(|c| {
            !c.schemas.is_empty() && c.schemas.iter().all(|p| p.audit == Some(false))
        });
        // 편집은 모든 단계가 끝난 채 이름에서 연다 — 가장 흔한 편집이 이름 고치기다
        let edit = conn.is_some();
        let step = if edit { Step::Name } else { Step::Where };
        self.erd.conn = Some(ConnModal {
            env,
            tls: c.map_or("preferred".into(), |c| c.tls.clone()),
            prefs: c.map(|c| c.schemas.clone()).unwrap_or_default(),
            editing: conn,
            step,
            reached: step,
            chosen: edit,
            name,
            host,
            port,
            user,
            password,
            command,
            schema_text,
            by_command,
            change_pw: false,
            show_pw: false,
            testing: false,
            test_error: None,
            test: None,
            error: None,
            labels: HashMap::new(),
            include_audit,
            audit_touched: false,
            busy: false,
            tls_open: false,
            tls_anchor: Default::default(),
            form_w: Rc::new(Cell::new(0.)),
            task: None,
        });
        if edit {
            self.conn_focus_step(Step::Name, window, cx);
        }
    }

    /// 닫는다 — 입력칸이 사라지니 포커스를 뿌리로(남아 있으면 그 뒤 키가 뿌리에 닿지 않는다)
    pub(crate) fn close_conn_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.erd.conn.as_ref().is_some_and(|m| m.busy) {
            return;
        }
        self.erd.conn = None;
        self.focus.focus(window, cx);
    }

    fn conn_profile(&self, cx: &App) -> Option<DbProfile> {
        let m = self.erd.conn.as_ref()?;
        let v = |e: &Entity<InputState>| ConnModal::value(e, cx);
        Some(DbProfile {
            ulid: m.editing.as_ref().map_or("new".into(), |c| c.ulid.clone()),
            kind: "mysql".into(),
            host: v(&m.host).trim().to_string(),
            port: port_of(&v(&m.port)).unwrap_or(3306),
            username: v(&m.user).trim().to_string(),
            tls: m.tls.clone(),
            credential_command: if m.by_command {
                v(&m.command).trim().to_string()
            } else {
                String::new()
            },
        })
    }

    /// 연결 확인 — 붙어 보고 스키마 목록을 받는다. 이미 있던 설정(표시명, 체크)은 지키고 새로 보인 스키마만
    /// 기본값으로(표가 있으면 켠다). 로그인 단계에서 붙으면 스키마 단계로 넘어간다
    pub(crate) fn conn_run_test(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(profile) = self.conn_profile(cx) else {
            return;
        };
        let Some(m) = self.erd.conn.as_ref() else {
            return;
        };
        if !m.fields_valid(cx) || m.testing || m.busy {
            return;
        }
        // 편집 중 비밀번호를 안 바꿨으면 Rust 가 키체인에서 읽는다
        let password = (!m.by_command && !(m.pw_stored() && !m.change_pw))
            .then(|| ConnModal::value(&m.password, cx));
        let schemas = m.by_command.then(|| m.schema_list(cx));
        let rx = self.erd_db().test(profile, password, schemas);
        let m = self.erd.conn.as_mut().unwrap();
        m.testing = true;
        m.test_error = None;
        m.task = Some(cx.spawn_in(window, async move |this, cx| {
            let r = crate::ai::wait(rx, cx.background_executor().clone()).await;
            let _ = this.update_in(cx, |s, window, cx| {
                let Some(m) = s.erd.conn.as_mut() else {
                    return;
                };
                m.testing = false;
                let advance = match r {
                    Some(Ok(res)) => {
                        m.prefs = res
                            .schemas
                            .iter()
                            .map(|sc| {
                                m.prefs
                                    .iter()
                                    .find(|p| p.name == sc.name)
                                    .cloned()
                                    .unwrap_or(DbSchemaPref {
                                        name: sc.name.clone(),
                                        label: String::new(),
                                        enabled: sc.tables > 0,
                                        audit: None,
                                        starred: None,
                                    })
                            })
                            .collect();
                        m.test = Some(res);
                        m.step == Step::SignIn
                    }
                    Some(Err(e)) => {
                        m.test_error = Some(crate::ai::err_text(&e));
                        false
                    }
                    None => false,
                };
                if advance {
                    s.conn_enter_schemas(window, cx);
                }
                cx.notify();
            });
        }));
    }

    /// 지금 단계의 다음 — 단계 안의 [계속], [연결]과 Enter 가 모두 여기로 온다
    pub(crate) fn conn_advance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.erd.conn.as_ref() else {
            return;
        };
        if m.busy {
            return;
        }
        match m.step {
            Step::Where if m.where_valid(cx) => self.conn_open_step(Step::SignIn, window, cx),
            Step::SignIn => self.conn_run_test(window, cx),
            Step::Schemas if m.editing.is_some() || m.enabled_count() > 0 => {
                self.conn_open_step(Step::Name, window, cx)
            }
            Step::Name => self.conn_save(window, cx),
            _ => {}
        }
    }

    /// 단계를 펼친다 — 그 단계의 첫 칸으로 포커스를 옮긴다(앞 단계의 칸이 사라진다)
    pub(crate) fn conn_open_step(&mut self, s: Step, window: &mut Window, cx: &mut Context<Self>) {
        if s == Step::Schemas {
            self.conn_enter_schemas(window, cx);
            return;
        }
        let Some(m) = self.erd.conn.as_mut() else {
            return;
        };
        m.step = s;
        if m.reached < s {
            m.reached = s;
        }
        self.conn_focus_step(s, window, cx);
    }

    fn conn_focus_step(&mut self, s: Step, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.erd.conn.as_ref() else {
            return;
        };
        let first = match s {
            Step::Where => &m.host,
            Step::SignIn if m.by_command => &m.command,
            Step::SignIn => &m.user,
            Step::Name => &m.name,
            Step::Schemas => {
                self.focus.focus(window, cx);
                return;
            }
        };
        first.update(cx, |e, cx| e.focus(window, cx));
    }

    /// 끝난 단계의 [수정]. 편집에서 스키마를 고치려면 목록부터 받아야 한다 — 로그인 단계에서 다시 붙어 넘어간다
    fn conn_edit_step(&mut self, s: Step, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.erd.conn.as_ref() else {
            return;
        };
        if s == Step::Schemas && m.test.is_none() {
            self.conn_open_step(Step::SignIn, window, cx);
            self.conn_run_test(window, cx);
            return;
        }
        self.conn_open_step(s, window, cx);
    }

    /// 계정 방식 카드 — 처음 고르면 단계 판이 열리고, 바꾸면 로그인부터 다시 한다
    pub(crate) fn conn_pick_path(
        &mut self,
        by_command: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(m) = self.erd.conn.as_mut() else {
            return;
        };
        if !m.chosen {
            m.chosen = true;
            m.by_command = by_command;
            self.conn_focus_step(Step::Where, window, cx);
            return;
        }
        if m.by_command == by_command {
            return;
        }
        m.by_command = by_command;
        m.forget_test();
        if m.step >= Step::SignIn {
            self.conn_open_step(Step::SignIn, window, cx);
        }
    }

    /// 스키마 단계 — 표시명 칸을 만든다(창이 있어야 만들어진다)
    pub(crate) fn conn_enter_schemas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // 로그인 칸이 사라진다 — 포커스를 뿌리로
        self.focus.focus(window, cx);
        let Some(m) = self.erd.conn.as_mut() else {
            return;
        };
        m.step = Step::Schemas;
        if m.reached < Step::Schemas {
            m.reached = Step::Schemas;
        }
        let names: Vec<(String, String)> = m
            .prefs
            .iter()
            .filter(|p| !m.labels.contains_key(&p.name))
            .map(|p| (p.name.clone(), p.label.clone()))
            .collect();
        for (name, label) in names {
            let e = cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(label)
                    .placeholder(t("erd.db.schemas.labelPh"))
            });
            let key = name.clone();
            cx.subscribe_in(&e, window, move |this, e, ev: &InputEvent, _, cx| {
                if let (InputEvent::Change, Some(m)) = (ev, this.erd.conn.as_mut()) {
                    let v = e.read(cx).value().to_string();
                    if let Some(p) = m.prefs.iter_mut().find(|p| p.name == key) {
                        p.label = v;
                    }
                    cx.notify();
                }
            })
            .detach();
            self.erd.conn.as_mut().unwrap().labels.insert(name, e);
        }
    }

    /// 새 연결의 스냅샷 폴더 이름 — 디스크의 폴더나 다른 연결의 folder_path 와 겹치면 -2, -3… (소문자로 견준다:
    /// macOS 파일시스템은 대소문자를 가리지 않는다)
    fn conn_pick_folder(&self, name: &str) -> String {
        let base = folder_name_for(name);
        let taken: Vec<String> = self
            .erd
            .connections
            .iter()
            .flatten()
            .map(|c| c.folder_path.to_lowercase())
            .collect();
        let files = amber_gpui::vault::Tree::new(&self.db, &amber_gpui::vault::ERD);
        let mut folder = base.clone();
        let mut i = 2;
        while taken.contains(&folder.to_lowercase()) || files.file_exists(&folder) {
            folder = format!("{base}-{i}");
            i += 1;
        }
        folder
    }

    /// 저장 — 편집은 행을 고치고 키체인을 맞춘다. 새 연결은 행을 만들고 비밀번호를 넣는다(못 넣으면 행을 되돌린다)
    pub(crate) fn conn_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.erd.conn.as_ref() else {
            return;
        };
        let v = |e: &Entity<InputState>| ConnModal::value(e, cx);
        let Some(port) = port_of(&v(&m.port)) else {
            return;
        };
        if m.busy || !m.fields_valid(cx) {
            return;
        }
        if m.editing.is_none() && m.enabled_count() == 0 {
            self.erd.conn.as_mut().unwrap().error = Some(t("erd.db.schemas.none"));
            return;
        }
        let by_command = m.by_command;
        let (name, host, user, command, password) = (
            m.name_value(cx),
            v(&m.host),
            if by_command {
                String::new()
            } else {
                v(&m.user)
            },
            if by_command {
                v(&m.command)
            } else {
                String::new()
            },
            v(&m.password),
        );
        let schemas = serde_json::to_value(m.prefs_to_save()).unwrap_or_default();
        let (env, tls) = (m.env.clone(), m.tls.clone());
        let pw_stored = m.pw_stored();
        let change_pw = m.change_pw;
        let tested = m.test.is_some() || m.audit_touched;
        let editing = m.editing.clone();
        let db = self.erd_db();
        let saved: Result<(DbConnection, Option<futures::channel::oneshot::Receiver<_>>), String> =
            match &editing {
                Some(c) => amber_gpui::dbconn::update_connection(
                    &self.db,
                    c.id,
                    &amber_gpui::dbconn::ConnectionPatch {
                        name: Some(name),
                        env: Some(env),
                        host: Some(host),
                        port: Some(port as f64),
                        username: Some(user),
                        tls: Some(tls),
                        credential_command: Some(command),
                        // 확인을 안 했으면 스키마 목록은 손대지 않는다(이름만 고치는 길)
                        schemas: tested.then_some(schemas),
                        ..Default::default()
                    },
                )
                .map_err(|e| e.to_string())
                .and_then(|_| {
                    // 계정 명령으로 바꿨으면 키체인의 비밀번호는 더 쓰지 않는다 — 남기지 않는다
                    let rx = if by_command {
                        pw_stored.then(|| db.secret_delete(c.ulid.clone()))
                    } else if !password.is_empty() && (change_pw || !pw_stored) {
                        Some(db.secret_set(c.ulid.clone(), password.clone()))
                    } else {
                        None
                    };
                    let fresh = amber_gpui::dbconn::get_connection(&self.db, c.id)
                        .map_err(|e| e.to_string())?
                        .and_then(|r| serde_json::from_value::<DbConnection>(r).ok())
                        .ok_or_else(|| "connection vanished".to_string())?;
                    Ok((fresh, rx))
                }),
                None => {
                    let folder = self.conn_pick_folder(&name);
                    amber_gpui::dbconn::create_connection(
                        &self.db,
                        &amber_gpui::dbconn::ConnectionInput {
                            name,
                            kind: "mysql".into(),
                            env,
                            host,
                            port: port as f64,
                            username: user,
                            tls,
                            credential_command: command,
                            folder_path: folder,
                            schemas,
                        },
                    )
                    .map_err(|e| e.to_string())
                    .and_then(|row| {
                        serde_json::from_value::<DbConnection>(row).map_err(|e| e.to_string())
                    })
                    .map(|c| {
                        let rx =
                            (!by_command).then(|| db.secret_set(c.ulid.clone(), password.clone()));
                        (c, rx)
                    })
                }
            };
        let m = self.erd.conn.as_mut().unwrap();
        let (saved, rx) = match saved {
            Ok(x) => x,
            Err(e) => {
                m.error = Some(e);
                return;
            }
        };
        m.busy = true;
        m.tls_open = false;
        self.focus.focus(window, cx);
        m.error = None;
        let is_new = editing.is_none();
        m.task = Some(cx.spawn_in(window, async move |this, cx| {
            let secret = match rx {
                Some(rx) => crate::ai::wait(rx, cx.background_executor().clone())
                    .await
                    .unwrap_or_else(|| Err(AiError::new("", t("settings.saveFailed")))),
                None => Ok(()),
            };
            // 비밀번호 없는 새 프로필은 쓸모가 없다 — 행을 되돌려 반쪽 상태를 남기지 않는다
            if let Err(e) = secret {
                if is_new {
                    let undo = this.update(cx, |s, cx| s.erd_delete_connection(&saved, cx));
                    if let Ok(undo) = undo {
                        let _ = undo.await;
                    }
                }
                let _ = this.update(cx, |s, cx| {
                    if let Some(m) = s.erd.conn.as_mut() {
                        m.busy = false;
                        m.error = Some(crate::ai::err_text(&e));
                    }
                    s.load_erd();
                    cx.notify();
                });
                return;
            }
            let _ = this.update_in(cx, |s, window, cx| {
                if let Some(m) = s.erd.conn.as_mut() {
                    m.busy = false;
                }
                s.close_conn_modal(window, cx);
                // 저장되면 펼치고, 스냅샷이 없는 스키마를 채운다
                s.erd.expanded.insert(format!("c{}", saved.id));
                s.erd_enter(cx);
                cx.notify();
            });
        }));
    }

    /// .modal — 오류, 계정 방식 카드, 단계 판, 바닥 단추(편집 = 늘 [저장], 새 연결 = 이름 단계에서 [연결하고 동기화])
    pub(crate) fn erd_conn_view(
        &self,
        k: &Tokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let m = self.erd.conn.as_ref()?;
        let editing = m.editing.is_some();
        let body = div()
            .flex()
            .flex_col()
            .when_some(m.error.clone(), |d, e| {
                d.child(
                    crate::note_ai_view::note_box(crate::note_ai_view::Note::Error, k)
                        .tag("erd-conn-error")
                        .mb(px(12.))
                        .child(e),
                )
            })
            .child(self.conn_paths(m, k, cx))
            .child(self.conn_steps(m, k, window, cx).mt(px(14.)))
            .when(m.busy, |d| {
                d.relative().child(div().absolute().inset_0().occlude())
            });
        let mut right = vec![
            button("erd-conn-cancel", k, false, m.busy)
                .child(t("common.cancel"))
                .when(!m.busy, |b| {
                    b.on_click(cx.listener(|this, _, window, cx| {
                        this.close_conn_modal(window, cx);
                        cx.notify();
                    }))
                }),
        ];
        let label = if m.busy {
            Some(t("diagrams.working"))
        } else if editing {
            Some(t("erd.db.saveChanges"))
        } else if m.step == Step::Name {
            Some(t_with(
                "erd.db.connectAndSync",
                &[("n", &m.enabled_count().to_string())],
            ))
        } else {
            None
        };
        if let Some(label) = label {
            let ok = !m.busy
                && m.fields_valid(cx)
                && (editing || m.test.is_some() && m.enabled_count() > 0);
            right.push(
                primary_button("erd-conn-save", k, !ok)
                    .child(label)
                    .when(ok, |d| {
                        d.on_click(cx.listener(|this, _, window, cx| {
                            this.conn_save(window, cx);
                            cx.notify();
                        }))
                    }),
            );
        }
        let modal = crate::dialog::shell_fixed(
            k,
            720.,
            t(if editing {
                "erd.db.modal.editTitle"
            } else {
                "erd.db.modal.title"
            }),
            body.into_any_element(),
            Vec::new(),
            right,
            cx.listener(|this, _, window, cx| {
                this.close_conn_modal(window, cx);
                cx.notify();
            }),
        );
        Some(
            div()
                .absolute()
                .inset_0()
                .child(modal)
                .children(self.conn_tls_menu(m, k, cx))
                .into_any_element(),
        )
    }

    /// 계정 방식 두 갈래 — 고르는 카드(§6.7, AI 프로바이더 카드와 같은 모양). 폼 전체가 갈라지는 갈림길이라 고르기 판에
    /// 숨기지 않는다
    fn conn_paths(&self, m: &ConnModal, k: &Tokens, cx: &mut Context<Self>) -> Div {
        let card = |by_command: bool| {
            let checked = m.chosen && m.by_command == by_command;
            let (id, title, desc) = if by_command {
                (
                    "erd-conn-path-command",
                    t("erd.db.path.per"),
                    t("erd.db.path.perDesc"),
                )
            } else {
                (
                    "erd-conn-path-password",
                    t("erd.db.path.one"),
                    t("erd.db.path.oneDesc"),
                )
            };
            let (hf, he) = (glass(k.glass_fill_hover), k.glass_edge_hover);
            div()
                .id(id)
                .tag(id)
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .py(px(12.))
                .px(px(14.))
                .rounded(px(10.))
                .border_1()
                .cursor_pointer()
                .when(checked, |e| {
                    e.bg(glass(k.glass_fill_accent))
                        .border_color(k.glass_edge_accent)
                        .shadow(k.glass_shadow(true))
                })
                .when(!checked, |e| {
                    e.bg(glass(k.glass_fill))
                        .border_color(k.glass_edge)
                        .shadow(k.glass_shadow(false))
                        .hover(move |s| s.bg(hf).border_color(he))
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .child(
                            div()
                                .size(px(14.))
                                .flex_none()
                                .rounded_full()
                                .border(px(1.5))
                                .when(checked, |e| e.border_color(k.text).bg(k.text))
                                .when(!checked, |e| e.border_color(k.border_strong)),
                        )
                        .child(
                            div()
                                .text_size(px(13.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(if checked { k.text } else { k.text_2 })
                                .child(title),
                        ),
                )
                // 고르고 나면 설명은 접는다 — 단계 판에 자리를 준다
                .when(!m.chosen, |d| {
                    d.child(
                        div()
                            .pl(px(23.))
                            .text_size(px(12.))
                            .text_color(k.text_3)
                            .child(desc),
                    )
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.conn_pick_path(by_command, window, cx);
                    cx.notify();
                }))
        };
        div()
            .flex()
            .gap(px(10.))
            .child(card(false))
            .child(card(true))
    }

    /// 단계 판 — 지금 단계만 펼친다. 끝난 단계는 요약 한 줄 + [수정], 아직인 단계는 제목만. 카드를 고르기 전엔 전부 대기
    fn conn_steps(
        &self,
        m: &ConnModal,
        k: &Tokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut panel = step_panel::panel(k);
        for (i, (s, n, title, edit_id)) in STEPS.into_iter().enumerate() {
            if i > 0 {
                panel = panel.child(step_panel::divider(k));
            }
            let title = t(title);
            panel = if m.chosen && s == m.step {
                panel.child(step_panel::body_row(
                    step_panel::num(n, Mark::Current, k),
                    self.conn_step_body(s, title, m, k, window, cx),
                ))
            } else if m.chosen && m.step_done(s, cx) {
                let summary = self.conn_step_summary(s, m, cx);
                panel.child(step_panel::row(
                    step_panel::num(n, Mark::Done, k),
                    title,
                    Some(step_panel::sub(summary, k)),
                    Some(
                        button(edit_id, k, false, m.busy)
                            .child(t("erd.db.step.edit"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.conn_edit_step(s, window, cx);
                                cx.notify();
                            }))
                            .into_any_element(),
                    ),
                ))
            } else {
                panel.child(step_panel::row(
                    step_panel::num(n, Mark::Pending, k),
                    title,
                    None,
                    None,
                ))
            };
        }
        panel
    }

    /// 접힌 단계의 요약 한 줄
    fn conn_step_summary(&self, s: Step, m: &ConnModal, cx: &App) -> String {
        let v = |e: &Entity<InputState>| ConnModal::value(e, cx);
        match s {
            Step::Where => t_with(
                "erd.db.step.whereSum",
                &[
                    ("host", v(&m.host).trim()),
                    ("port", v(&m.port).trim()),
                    ("tls", &tls_label(&m.tls)),
                ],
            ),
            Step::SignIn if m.by_command => t_with(
                "erd.db.step.commandSum",
                &[("n", &m.schema_list(cx).len().to_string())],
            ),
            Step::SignIn => v(&m.user).trim().to_string(),
            Step::Schemas => t_with(
                "erd.db.step.schemasSum",
                &[
                    ("n", &m.enabled_count().to_string()),
                    ("total", &m.prefs.len().to_string()),
                ],
            ),
            Step::Name => format!("{}, {}", m.name_value(cx), env_label(&m.env)),
        }
    }

    /// 펼친 단계 — 제목, 칸(하나의 6열 격자: span 칸 = span 열 + (span-1) 사이), 그 단계의 다음 단추. 편집은 바닥의
    /// [저장]이 주 단추라 여기 단추는 보조로 둔다
    fn conn_step_body(
        &self,
        s: Step,
        title: String,
        m: &ConnModal,
        k: &Tokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let _ = window;
        let editing = m.editing.is_some();
        let w = m.form_w.get();
        let col = ((w - GAP * 5.) / 6.).max(0.);
        let span = |n: f32| px(col * n + GAP * (n - 1.));
        let boxed = |e: &Entity<InputState>, tag: &'static str| {
            div()
                .tag(tag)
                .rounded(px(6.))
                .border_1()
                .border_color(k.border_strong)
                .bg(k.surface)
                .px(px(11.))
                .py(px(4.))
                .text_size(px(14.))
                .child(Input::new(e).appearance(false).px_0())
        };
        let field = |n: f32, label: String, control: AnyElement| {
            div()
                .w(span(n))
                .flex_none()
                .flex()
                .flex_col()
                .child(field_label(label, k))
                .child(control)
        };
        let row = || div().w_full().flex().gap(px(GAP));
        let form_hint = |text: String| hint(text, k).mt(px(-6.));
        let next = |id: &'static str, label: String, ok: bool| {
            if editing {
                button(id, k, false, !ok)
            } else {
                primary_button(id, k, !ok)
            }
            .child(label)
        };
        let fw = m.form_w.clone();
        let body = div().relative().flex().flex_col().gap(px(GAP)).child(
            canvas(
                move |b, window, _| {
                    let w = f32::from(b.size.width);
                    if fw.get() != w {
                        fw.set(w);
                        window.refresh();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        );
        // 제목 줄 — 그 단계의 다음 단추는 오른쪽 끝(끝난 단계의 [수정]과 같은 자리). 목록이 길어도 늘 보인다
        // 단추(28) 높이로 세우고 위로 4 당겨 제목이 번호 동그라미(24)와 한 줄에 선다
        let head = div()
            .h(px(28.))
            .mt(px(-4.))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(title)
            .when(s == Step::Where, |d| {
                d.child(
                    div()
                        .text_size(px(11.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(k.text_3)
                        .child("MySQL"),
                )
            })
            .child(div().flex_1());
        match s {
            Step::Where => {
                let ok = m.where_valid(cx);
                let go = next("erd-conn-continue", t("erd.db.continue"), ok).when(ok, |d| {
                    d.on_click(cx.listener(|this, _, window, cx| {
                        this.conn_advance(window, cx);
                        cx.notify();
                    }))
                });
                body.child(head.child(go))
                    .child(
                        row()
                            .child(field(
                                3.,
                                t("erd.db.field.host"),
                                boxed(&m.host, "erd-conn-host").into_any_element(),
                            ))
                            .child(field(
                                1.,
                                t("erd.db.field.port"),
                                boxed(&m.port, "erd-conn-port").into_any_element(),
                            ))
                            .child(field(
                                2.,
                                t("erd.db.field.tls"),
                                self.conn_tls_select(m, k, cx).into_any_element(),
                            )),
                    )
                    .child(form_hint(t("erd.db.hint.host")))
            }
            Step::SignIn => {
                let account: Vec<Div> = if m.by_command {
                    // 다른 연결이 이미 고른 스키마를 그대로 가져온다 — 운영 연결은 개발 연결과 스키마가 같다
                    let source = self
                        .erd
                        .connections
                        .iter()
                        .flatten()
                        .filter(|c| m.editing.as_ref().is_none_or(|e| e.id != c.id))
                        .filter(|c| c.schemas.iter().any(|p| p.enabled))
                        .min_by_key(|c| c.env != "dev");
                    let use_list = source.map(|c| {
                        let names = c
                            .schemas
                            .iter()
                            .filter(|p| p.enabled)
                            .map(|p| p.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ");
                        button("erd-conn-use-list", k, true, false)
                            .child(t_with("erd.db.useList", &[("name", &c.name)]))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(m) = this.erd.conn.as_ref() {
                                    let names = names.clone();
                                    m.schema_text
                                        .update(cx, |s, cx| s.set_value(names, window, cx));
                                }
                                cx.notify();
                            }))
                    });
                    vec![
                        row().child(field(
                            6.,
                            t("erd.db.field.command"),
                            boxed(&m.command, "erd-conn-command")
                                .font_family(crate::markdown::MONO)
                                .into_any_element(),
                        )),
                        row().child(
                            div()
                                .w(span(6.))
                                .flex_none()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .mb(px(5.))
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .child(
                                            field_label(t("erd.db.field.schemaList"), k)
                                                .mb(px(0.))
                                                .flex_1(),
                                        )
                                        .children(use_list),
                                )
                                .child(
                                    div()
                                        .tag("erd-conn-schema-list")
                                        .rounded(px(6.))
                                        .border_1()
                                        .border_color(k.border_strong)
                                        .bg(k.surface)
                                        .px(px(3.))
                                        .py(px(7.))
                                        .child(
                                            Textarea::new(&m.schema_text)
                                                .appearance(false)
                                                .small()
                                                .font_family(crate::markdown::MONO)
                                                .text_size(px(13.))
                                                .line_height(relative(1.6)),
                                        ),
                                ),
                        ),
                        form_hint(t("erd.db.hint.command")),
                    ]
                } else {
                    vec![
                        row()
                            .child(field(
                                3.,
                                t("erd.db.field.user"),
                                boxed(&m.user, "erd-conn-user").into_any_element(),
                            ))
                            .child(field(
                                3.,
                                t("erd.db.field.password"),
                                self.conn_password(m, k, cx),
                            )),
                        form_hint(t("erd.db.hint.account")),
                    ]
                };
                let ok = m.fields_valid(cx) && !m.testing && !m.busy;
                let go = next(
                    "erd-conn-connect",
                    t(if m.testing {
                        "erd.db.testing"
                    } else {
                        "erd.db.connect"
                    }),
                    ok,
                )
                .when(ok, |d| {
                    d.on_click(cx.listener(|this, _, window, cx| {
                        this.conn_run_test(window, cx);
                        cx.notify();
                    }))
                });
                body.child(head.child(go)).children(account).when_some(
                    m.test_error.clone(),
                    |d, e| {
                        d.child(
                            crate::note_ai_view::note_box(crate::note_ai_view::Note::Error, k)
                                .tag("erd-conn-test-error")
                                .child(e),
                        )
                    },
                )
            }
            Step::Schemas => {
                let ok = editing || m.enabled_count() > 0;
                let go = next("erd-conn-continue", t("erd.db.continue"), ok).when(ok, |d| {
                    d.on_click(cx.listener(|this, _, window, cx| {
                        this.conn_advance(window, cx);
                        cx.notify();
                    }))
                });
                body.child(head.child(go))
                    .child(self.conn_schemas(m, k, cx))
            }
            Step::Name => {
                let active = ENVS.iter().position(|e| *e == m.env).unwrap_or(0);
                let envs: Vec<Stateful<Div>> = ENVS
                    .iter()
                    .enumerate()
                    .map(|(i, e)| {
                        let v = e.to_string();
                        crate::note_ai_view::seg_tab(
                            "erd-conn-env",
                            i,
                            ENV_IDS[i],
                            env_label(e),
                            i == active,
                            k,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                if let Some(m) = this.erd.conn.as_mut() {
                                    m.env = v.clone();
                                    let ph = env_label(&v);
                                    m.name.update(cx, |s, cx| s.set_placeholder(ph, window, cx));
                                }
                                cx.notify();
                            },
                        ))
                    })
                    .collect();
                let reduce = cx.reduce_motion();
                body.child(head)
                    .child(
                        row()
                            .child(field(
                                3.,
                                t("erd.db.field.env"),
                                div()
                                    .flex()
                                    .child(
                                        crate::note_ai_view::segmented(
                                            "erd-conn-env",
                                            active,
                                            k,
                                            reduce,
                                        )
                                        .children(envs),
                                    )
                                    .into_any_element(),
                            ))
                            .child(field(
                                3.,
                                t("erd.db.field.name"),
                                boxed(&m.name, "erd-conn-name").into_any_element(),
                            )),
                    )
                    .when(m.env == "prod", |d| {
                        d.child(
                            div()
                                .tag("erd-conn-prod-note")
                                .mt(px(-4.))
                                .flex()
                                .items_start()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .mt(px(6.))
                                        .size(px(6.))
                                        .flex_none()
                                        .rounded_full()
                                        .bg(k.warning),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(12.))
                                        .text_color(k.text_2)
                                        .child(t("erd.db.prod.note")),
                                ),
                        )
                    })
            }
        }
    }

    /// 비밀번호 칸 — 편집에서 이미 있으면 "키체인에 저장됨" + [변경], 아니면 가린 입력 + 보기 단추
    fn conn_password(&self, m: &ConnModal, k: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        if m.pw_stored() && !m.change_pw {
            return div()
                .h(px(34.))
                .flex()
                .items_center()
                .gap(px(8.))
                .pl(px(10.))
                .pr(px(4.))
                .border_1()
                .border_dashed()
                .border_color(k.border_strong)
                .rounded(px(6.))
                .text_size(px(13.))
                .text_color(k.text_2)
                .overflow_hidden()
                .child(icon("key", 14.).flex_none().text_color(k.text_2))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(t("erd.db.password.stored")),
                )
                .child(
                    button("erd-conn-change-pw", k, false, false)
                        .flex_none()
                        .child(t("erd.db.password.change"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(m) = this.erd.conn.as_mut() {
                                m.change_pw = true;
                            }
                            cx.notify();
                        })),
                )
                .into_any_element();
        }
        let show = m.show_pw;
        div()
            .relative()
            .child(
                div()
                    .tag("erd-conn-password")
                    .rounded(px(6.))
                    .border_1()
                    .border_color(k.border_strong)
                    .bg(k.surface)
                    .px(px(11.))
                    .py(px(4.))
                    .pr(px(34.))
                    .text_size(px(14.))
                    .child(Input::new(&m.password).appearance(false).px_0()),
            )
            .child(
                div()
                    .id("erd-conn-show-pw")
                    .tag("erd-conn-show-pw")
                    .absolute()
                    .right(px(5.))
                    .top(px(5.))
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(5.))
                    .cursor_pointer()
                    .tooltip(crate::tip::tip(t(if show {
                        "erd.db.password.hide"
                    } else {
                        "erd.db.password.show"
                    })))
                    .child(icon(if show { "eye-off" } else { "eye" }, 14.).text_color(k.text_2))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(m) = this.erd.conn.as_mut() {
                            m.show_pw = !m.show_pw;
                            let masked = !m.show_pw;
                            m.password
                                .update(cx, |s, cx| s.set_masked(masked, window, cx));
                        }
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    /// .select-trigger — TLS 의 고른 값과 꺾쇠. 누르면 그 아래에 판이 뜬다
    fn conn_tls_select(&self, m: &ConnModal, k: &Tokens, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = "erd-conn-tls";
        let anchor = m.tls_anchor.clone();
        let (hover_fill, hover_edge) = (glass(k.glass_fill_hover), k.glass_edge_hover);
        div()
            .id(id)
            .tag(id)
            .relative()
            .h(px(34.))
            .w_full()
            .pl(px(12.))
            .pr(px(10.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(6.))
            .border_1()
            .border_color(k.glass_edge)
            .bg(glass(k.glass_fill))
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(k.text)
            .cursor_pointer()
            .hover(move |s| s.bg(hover_fill).border_color(hover_edge))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(tls_label(&m.tls)),
            )
            .child(crate::menu::chevron(
                id,
                m.tls_open,
                14.,
                k.text_3,
                cx.reduce_motion(),
            ))
            .child(
                canvas(move |b, _, _| anchor.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(m) = this.erd.conn.as_mut() {
                    m.tls_open = !m.tls_open;
                }
                cx.notify();
            }))
    }

    fn conn_tls_menu(&self, m: &ConnModal, k: &Tokens, cx: &mut Context<Self>) -> Option<Deferred> {
        if !m.tls_open {
            return None;
        }
        let items = TLS
            .iter()
            .map(|v| MenuItem {
                label: tls_label(v),
                checked: *v == m.tls,
                ..Default::default()
            })
            .collect();
        let (pick, close) = (cx.entity().downgrade(), cx.entity().downgrade());
        Some(select_menu(
            "erd-conn-menu",
            m.tls_anchor.get(),
            items,
            k,
            cx.reduce_motion(),
            move |i, _, cx| {
                let Some(v) = TLS.get(i) else {
                    return;
                };
                let _ = pick.update(cx, |this, cx| {
                    if let Some(m) = this.erd.conn.as_mut() {
                        m.tls_open = false;
                        // TLS 는 접속 정보다 — 직전 확인을 버린다
                        if m.tls != *v {
                            m.tls = v.to_string();
                            m.forget_test();
                        }
                    }
                    cx.notify();
                });
            },
            move |_, cx| {
                let _ = close.update(cx, |this, cx| {
                    if let Some(m) = this.erd.conn.as_mut() {
                        m.tls_open = false;
                    }
                    cx.notify();
                });
            },
        ))
    }

    /// 스키마 고르기 — 붙은 결과 한 줄, 표(체크, 이름, 표시명 또는 실패 이유, 표 수), 감사 표 포함
    fn conn_schemas(&self, m: &ConnModal, k: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(r) = &m.test else {
            return div();
        };
        let toggle = |name: String| {
            move |this: &mut Spike, _: &ClickEvent, _: &mut Window, cx: &mut Context<Spike>| {
                if let Some(m) = this.erd.conn.as_mut()
                    && let Some(p) = m.prefs.iter_mut().find(|p| p.name == name)
                {
                    p.enabled = !p.enabled;
                }
                cx.notify();
            }
        };
        let rows: Vec<Div> = r
            .schemas
            .iter()
            .map(|s| {
                let on = m
                    .prefs
                    .iter()
                    .find(|p| p.name == s.name)
                    .is_some_and(|p| p.enabled);
                let mut row = div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(12.))
                    .py(px(6.))
                    .border_b_1()
                    .border_color(k.border)
                    .child(
                        crate::day_card::checkbox(
                            format!("erd-conn-schema-{}", s.name),
                            k,
                            on,
                            false,
                        )
                        .on_click(cx.listener(toggle(s.name.clone()))),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!(
                                "erd-conn-schema-name-{}",
                                s.name
                            )))
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_family(crate::markdown::MONO)
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if on { k.text } else { k.text_3 })
                            .cursor_pointer()
                            .child(s.name.clone())
                            .on_click(cx.listener(toggle(s.name.clone()))),
                    );
                row = match &s.error {
                    // 붙지 못한 스키마는 표시명과 표 수 대신 이유를 둔다
                    Some(e) => row.child(
                        div()
                            .w(px(140. + 56. + 10.))
                            .flex_none()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(11.5))
                            .text_color(k.text_3)
                            .child(fail_reason(&s.name, e)),
                    ),
                    None => row
                        .child(
                            div()
                                .w(px(140.))
                                .flex_none()
                                .h(px(26.))
                                .px(px(8.))
                                .flex()
                                .items_center()
                                .rounded(px(6.))
                                .border_1()
                                .border_color(k.border_strong)
                                .bg(k.surface)
                                .text_size(px(12.))
                                .when(!on, |d| d.opacity(0.45))
                                .children(m.labels.get(&s.name).map(|e| {
                                    Input::new(e).appearance(false).px_0().small().disabled(!on)
                                })),
                        )
                        .child(
                            div()
                                .w(px(56.))
                                .flex_none()
                                .flex()
                                .justify_end()
                                .text_size(px(11.5))
                                .text_color(k.text_3)
                                .tabular_nums()
                                .child(s.tables.to_string()),
                        ),
                };
                row
            })
            .collect();
        let audit_click =
            |this: &mut Spike, _: &ClickEvent, _: &mut Window, cx: &mut Context<Spike>| {
                if let Some(m) = this.erd.conn.as_mut() {
                    m.include_audit = !m.include_audit;
                    m.audit_touched = true;
                }
                cx.notify();
            };
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .tag("erd-conn-connected")
                    .mb(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(12.))
                    .text_color(k.text_3)
                    .child(icon("check", 13.).flex_none().text_color(k.success))
                    .child(t_with(
                        "erd.db.connected",
                        &[
                            ("server", &r.server),
                            ("n", &m.ok_count().to_string()),
                            ("ms", &r.latency_ms.to_string()),
                        ],
                    )),
            )
            .child(
                div()
                    .tag("erd-conn-schemas")
                    .flex()
                    .flex_col()
                    .bg(k.surface)
                    .border_1()
                    .border_color(k.border)
                    .rounded(px(10.))
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .px(px(12.))
                            .py(px(8.))
                            .border_b_1()
                            .border_color(k.border)
                            .text_size(px(11.5))
                            .text_color(k.text_3)
                            .child(div().w(px(20.)))
                            .child(div().flex_1().child(t("erd.db.schemas.col.schema")))
                            .child(div().w(px(140.)).child(t("erd.db.schemas.col.label")))
                            .child(
                                div()
                                    .w(px(56.))
                                    .flex()
                                    .justify_end()
                                    .child(t("erd.db.schemas.col.tables")),
                            ),
                    )
                    // 목록이 길어도(운영 25개) 단계의 [계속]이 한 화면에 남게 목록만 구른다
                    .child(
                        div()
                            .id("erd-conn-schema-rows")
                            .max_h(px(264.))
                            .overflow_y_scroll()
                            .children(rows),
                    ),
            )
            .child(
                div()
                    .mt(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        crate::switch::toggle(
                            "erd-conn-audit",
                            k,
                            m.include_audit,
                            false,
                            cx.reduce_motion(),
                        )
                        .on_click(cx.listener(audit_click)),
                    )
                    .child(
                        div()
                            .id("erd-conn-audit-label")
                            .cursor_pointer()
                            .text_size(px(13.))
                            .text_color(k.text_2)
                            .child(t("erd.db.audit.modalLabel"))
                            .on_click(cx.listener(audit_click)),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{port_of, schema_list_of};

    #[test]
    fn port_and_schema_list_read_like_the_app() {
        assert_eq!(port_of(" 3306 "), Some(3306));
        assert_eq!(port_of("0"), None);
        assert_eq!(port_of("65536"), None);
        assert_eq!(port_of("33a"), None);
        assert_eq!(port_of("123456"), None);
        assert_eq!(schema_list_of("a, b\nc  a,,d"), ["a", "b", "c", "d"]);
    }
}
