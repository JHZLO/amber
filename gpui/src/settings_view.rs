// 설정 모달 — 지금 앱 SettingsModal.tsx 의 틀. 넓게(980) 열고 왼쪽에 칸 목록(AI, 프롬프트, 데일리 리포트,
// 데이터베이스, CLI, 모양), 오른쪽 판이 제 안에서 구른다. 열 때마다 AI 칸으로 돌아간다(지금 앱과 같다).
// 칸 내용은 하나씩 옮긴다 — 리포트(D5d)가 먼저, 나머지는 D7.

use std::rc::Rc;

use amber_gpui::i18n::t;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::Spike;
use crate::assets::icon;
use crate::day_card::{Tag, button};
use crate::report_probe::{Core, Fake, ReportProbe};
use crate::report_settings::RepSettings;
use crate::theme::Tokens;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Ai,
    Prompts,
    Report,
    Databases,
    Cli,
    Appearance,
}

const TABS: [(Tab, &str, &str, &str); 6] = [
    (Tab::Ai, "set-tab-ai", "settings.tab.ai", "sparkles"),
    (
        Tab::Prompts,
        "set-tab-prompts",
        "settings.tab.prompts",
        "lightbulb",
    ),
    (
        Tab::Report,
        "set-tab-report",
        "settings.tab.report",
        "calendar-check",
    ),
    (
        Tab::Databases,
        "set-tab-databases",
        "settings.tab.databases",
        "database",
    ),
    (Tab::Cli, "set-tab-cli", "settings.tab.cli", "key"),
    (
        Tab::Appearance,
        "set-tab-appearance",
        "settings.tab.appearance",
        "sun",
    ),
];

pub struct SettingsUi {
    pub open: bool,
    pub confirm_close: bool,
    pub prompt_error: Option<String>,
    pub ai_load_failed: bool,
    pub report_load_failed: bool,
    pub tab: Tab,
    /// 리포트 칸 — 칸이 처음 보일 때 만든다(입력칸은 창이 있어야 만들어진다), 닫으면 버린다
    pub rep: Option<RepSettings>,
    /// AI 칸 — 열 때 만든다(바닥 [저장]이 이 칸의 값을 쓴다)
    pub ai: Option<crate::settings_ai::AiTab>,
    /// gh, claude 확인 — 시험 빌드는 늘 가짜(사용자의 gh, claude 에 닿지 않게)
    pub probe: Rc<dyn ReportProbe>,
    /// 오른쪽 판의 스크롤 — 칸을 바꾸면 맨 위로
    pub pane: ScrollHandle,
    /// 모양 칸 — 테마/언어 고르기 판, 확인을 기다리는 언어
    pub theme_open: bool,
    pub lang_open: bool,
    pub lang_pending: Option<&'static str>,
    /// 프롬프트 칸 — 집중 편집기(열려 있으면 설정 판 대신 뜬다)와 지우기 확인(id, 이름)
    pub prompt_edit: Option<crate::settings_prompts::PromptEdit>,
    pub prompt_del: Option<(String, String)>,
    /// 데이터베이스 칸 — 지우기 확인, 비밀번호 다시 넣기, 오류
    pub db_delete: Option<amber_gpui::dbconn::DbConnection>,
    pub db_password: Option<crate::settings_db::DbPassword>,
    pub db_error: Option<String>,
    /// CLI 칸 — [기기 추가] 판이 열려 요청을 기다리는 중인가, 판에 들어온 요청(seq 로 구별), 방금 연결해 밝혀 둘 기기,
    /// 명령 설치 오류, 연결 명령을 복사했나
    pub cli_adding: bool,
    pub cli_request: Option<crate::cli::PairRequest>,
    pub cli_seq: u64,
    pub cli_fresh: Option<String>,
    pub cli_error: Option<String>,
    pub cli_copied: bool,
    /// 바닥 줄 — 백업 중, 결과(성공?, 글). 결과는 칸과 무관하게 판 맨 위에 남는다
    pub backing_up: bool,
    pub backup_result: Option<(bool, String)>,
    pub theme_anchor: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    pub lang_anchor: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
}

impl Default for SettingsUi {
    fn default() -> Self {
        SettingsUi {
            open: false,
            confirm_close: false,
            prompt_error: None,
            ai_load_failed: false,
            report_load_failed: false,
            tab: Tab::Ai,
            rep: None,
            ai: None,
            probe: if cfg!(test) {
                Rc::new(Fake::default())
            } else {
                Rc::new(Core)
            },
            pane: ScrollHandle::new(),
            theme_open: false,
            lang_open: false,
            lang_pending: None,
            prompt_edit: None,
            prompt_del: None,
            db_delete: None,
            db_password: None,
            db_error: None,
            cli_adding: false,
            cli_request: None,
            cli_seq: 0,
            cli_fresh: None,
            cli_error: None,
            cli_copied: false,
            backing_up: false,
            backup_result: None,
            theme_anchor: Default::default(),
            lang_anchor: Default::default(),
        }
    }
}

impl Spike {
    pub(crate) fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.settings.open = true;
        self.settings.confirm_close = false;
        self.settings.prompt_error = None;
        self.settings.ai_load_failed = false;
        self.settings.report_load_failed = false;
        self.settings.tab = Tab::Ai;
        self.settings.rep = None;
        self.settings.ai = None;
        self.settings.backup_result = None;
        self.settings.cli_copied = false;
        self.settings.cli_error = None;
        cx.notify();
    }

    pub(crate) fn close_settings(&mut self, cx: &mut Context<Self>) {
        self.settings.open = false;
        self.settings.rep = None;
        self.settings.ai = None;
        self.settings.prompt_edit = None;
        self.settings.prompt_del = None;
        self.settings.db_delete = None;
        self.settings.db_password = None;
        self.settings.db_error = None;
        // 설정을 닫으면 기다리기도 끝난다 — 판이 안 보이는데 요청을 받지 않게
        self.cli_stop_adding();
        cx.notify();
    }

    /// 그리기 전에 — 보이는 칸의 상태를 만든다(창이 필요하다)
    pub(crate) fn prepare_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.open && self.settings.ai.is_none() && !self.settings.ai_load_failed {
            self.mount_ai_tab(window, cx);
        }
        if self.settings.open
            && self.settings.tab == Tab::Report
            && self.settings.rep.is_none()
            && !self.settings.report_load_failed
        {
            self.mount_report_settings(window, cx);
        }
        if let Some(a) = self.settings.ai.as_mut()
            && a.failed_snapshot
                .as_ref()
                .is_some_and(|old| *old != a.snapshot(cx))
        {
            a.failed_snapshot = None;
        }
        self.sync_report_settings(window, cx);
    }

    pub(crate) fn settings_modal(&self, k: &Tokens, cx: &mut Context<Self>) -> Option<Div> {
        if !self.settings.open {
            return None;
        }
        if let Some(e) = self.settings.prompt_edit.as_ref() {
            return Some(self.prompt_editor(e, k, cx));
        }
        let cur = self.settings.tab;
        let (hover_fill, hover_edge, hover_shadow) =
            (glass(k.glass_fill), k.glass_edge, k.glass_shadow(false));
        let text = k.text;
        let on = TABS.iter().position(|r| r.0 == cur).unwrap_or(0);
        let nav = div()
            .relative()
            .child(crate::tab_pill::pill(
                "set-nav",
                on,
                crate::motion::Skin {
                    bg: glass(k.glass_fill_accent),
                    edge: Some(k.glass_edge_accent),
                    shadows: k.glass_shadow(true),
                    radius: 8.,
                },
                cx.reduce_motion(),
            ))
            .flex_none()
            .w(px(196.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .py(px(14.))
            .px(px(10.))
            .border_r_1()
            .border_color(k.border)
            .children(TABS.iter().enumerate().map(|(i, &(tab, id, label, name))| {
                let active = tab == cur;
                let (hf, he, hs) = (hover_fill.clone(), hover_edge, hover_shadow.clone());
                div()
                    .id(id)
                    .tag(id)
                    .relative()
                    .child(crate::motion::measure("set-nav", i))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .py(px(8.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .border_1()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .when(active, |d| {
                        d.border_color(transparent_black())
                            .text_color(k.text)
                            .child(icon(name, 15.).text_color(k.text_2))
                    })
                    .when(!active, |d| {
                        d.border_color(transparent_black())
                            .text_color(k.text_2)
                            .hover(move |s| s.bg(hf).border_color(he).shadow(hs).text_color(text))
                            .child(icon(name, 15.).text_color(k.text_3))
                    })
                    .child(t(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.tab = tab;
                        this.settings.pane.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    }))
            }));
        let ai_dirty = self.settings.ai.as_ref().is_some_and(|a| a.dirty(cx));
        let report_failed = self.settings.rep.as_ref().is_some_and(|r| r.save_failed);
        let load_failed = (cur == Tab::Ai && self.settings.ai_load_failed)
            || (cur == Tab::Report && self.settings.report_load_failed);
        let pane = div()
            .id("set-pane")
            .tag("set-pane")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .track_scroll(&self.settings.pane)
            .pt(px(18.))
            .px(px(22.))
            .pb(px(22.))
            .when_some(self.settings.backup_result.clone(), |d, (ok, msg)| {
                d.child(
                    crate::note_ai_view::note_box(
                        if ok {
                            crate::note_ai_view::Note::Ok
                        } else {
                            crate::note_ai_view::Note::Error
                        },
                        k,
                    )
                    .mb(px(12.))
                    .tag("set-backup-result")
                    .child(msg),
                )
            })
            .when(load_failed, |d| {
                d.child(
                    crate::note_ai_view::note_box(crate::note_ai_view::Note::Error, k)
                        .child(t("settings.loadFailed"))
                        .child(
                            button("set-reload", k, false, false)
                                .child(t("settings.retry"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.settings.ai_load_failed = false;
                                    this.settings.report_load_failed = false;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .when(cur == Tab::Ai, |d| d.child(self.settings_ai_tab(k, cx)))
            .when(cur == Tab::Prompts, |d| d.child(self.prompts_tab(k, cx)))
            .when(cur == Tab::Databases, |d| {
                d.child(self.databases_tab(k, cx))
            })
            .when(cur == Tab::Cli, |d| d.child(self.cli_tab(k, cx)))
            .when(cur == Tab::Report && !load_failed, |d| {
                d.when(!report_failed, |d| {
                    d.child(crate::note_ai_view::hint(t("settings.autosave"), k).mb(px(8.)))
                })
                .child(self.report_settings(k, cx))
            })
            .when(cur == Tab::Appearance, |d| {
                d.child(self.appearance_tab(k, cx))
            });
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .when(
                report_failed
                    || (ai_dirty
                        && self
                            .settings
                            .ai
                            .as_ref()
                            .is_some_and(|a| a.failed_snapshot.is_some())),
                |d| {
                    d.child(
                        crate::note_ai_view::note_box(crate::note_ai_view::Note::Error, k)
                            .tag("set-save-error")
                            .child(t(if report_failed {
                                "settings.reportSaveFailed"
                            } else {
                                "settings.aiSaveFailed"
                            }))
                            .when(report_failed, |d| {
                                d.child(
                                    button("set-retry-report", k, false, false)
                                        .child(t("settings.retry"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.retry_report_settings(cx)
                                        })),
                                )
                            }),
                    )
                },
            )
            .child(div().flex().flex_1().min_h_0().child(nav).child(pane));
        let mut actions = vec![
            button("set-close", k, false, false)
                .child(t("common.close"))
                .on_click(cx.listener(|this, _, _, cx| this.request_close_settings(cx))),
        ];
        if ai_dirty {
            let disabled = report_failed || self.settings.ai.as_ref().is_some_and(|a| a.testing);
            actions.push(
                crate::day_card::primary_button("set-save", k, disabled)
                    .child(t("settings.saveAi"))
                    .when(!disabled, |b| {
                        b.on_click(cx.listener(|this, _, _, cx| this.ai_save(cx)))
                    }),
            );
        }
        let busy = self.settings.backing_up;
        Some(crate::dialog::shell_settings(
            k,
            t("settings.title"),
            body.into_any_element(),
            vec![
                button("set-open-folder", k, false, false)
                    .child(t("settings.openDataFolder"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        // 시험은 Finder 를 열지 않는다
                        if !cfg!(test) {
                            cx.open_with_system(&this.db.data_dir());
                        }
                    })),
                button("set-backup", k, false, busy)
                    .child(t(if busy {
                        "settings.backup.busy"
                    } else {
                        "settings.backup"
                    }))
                    .when(!busy, |b| {
                        b.on_click(cx.listener(|this, _, _, cx| this.pick_backup_folder(cx)))
                    }),
            ],
            actions,
            cx.listener(|this, _, _, cx| this.request_close_settings(cx)),
        ))
    }
}

pub(crate) fn glass(pair: (Hsla, Hsla)) -> Background {
    linear_gradient(
        150.,
        linear_color_stop(pair.0, 0.),
        linear_color_stop(pair.1, 1.),
    )
}

/// .set-section 의 머리 — 작은 대문자 제목 | 빈칸 | 동작 하나, 그 아래 설명
pub(crate) fn set_section(
    k: &Tokens,
    title: String,
    desc: Option<String>,
    action: Option<AnyElement>,
) -> Div {
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_h(px(26.))
                .mb(px(10.))
                .child(
                    div()
                        .text_size(px(11.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(k.text_3)
                        .child(title.to_uppercase()),
                )
                .child(div().flex_1())
                .children(action),
        )
        .when_some(desc, |d, desc| {
            d.child(
                div()
                    .mb(px(12.))
                    .max_w(px(470.))
                    .text_size(px(12.5))
                    .line_height(relative(1.6))
                    .text_color(k.text_3)
                    .child(desc),
            )
        })
}

const THEMES: [(&str, &str); 3] = [
    ("system", "settings.theme.system"),
    ("light", "settings.theme.light"),
    ("dark", "settings.theme.dark"),
];

/// 언어는 각 언어의 자기 표기(번역하지 않는다)
const LANGS: [(&str, &str); 2] = [("ko", "한국어"), ("en", "English")];

/// 고르기 단추 — 유리, 꺾쇠, 자리를 재 두어 판을 그 아래에 띄운다
pub(crate) fn select_trigger(
    id: &'static str,
    label: String,
    anchor: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    open: bool,
    k: &Tokens,
    reduce: bool,
) -> Stateful<Div> {
    let (hf, he) = (glass(k.glass_fill_hover), k.glass_edge_hover);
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
        .cursor_pointer()
        .hover(move |s| s.bg(hf).border_color(he))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(label),
        )
        .child(crate::menu::chevron(id, open, 14., k.text_3, reduce))
        .child(
            canvas(move |b, _, _| anchor.set(b), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
}

impl Spike {
    fn theme_pref(&self) -> &'static str {
        match amber_gpui::prefs::get(&self.db, "til.theme").as_deref() {
            Some("light") => "light",
            Some("dark") => "dark",
            _ => "system",
        }
    }

    /// 모양 — 테마(즉시), 언어(다시 띄워야 적용돼 한 번 묻는다)
    fn appearance_tab(&self, k: &Tokens, cx: &mut Context<Self>) -> Div {
        let theme = self.theme_pref();
        let lang = if amber_gpui::i18n::is_ko() {
            "ko"
        } else {
            "en"
        };
        let field = |label: String, control: Stateful<Div>, h: Option<String>| {
            div()
                .flex()
                .flex_col()
                .mb(px(16.))
                .max_w(px(440.))
                .child(crate::note_ai_view::field_label(label, k))
                .child(control)
                .when_some(h, |d, h| d.child(crate::note_ai_view::hint(h, k)))
        };
        set_section(k, t("settings.tab.appearance"), None, None)
            .tag("set-appearance")
            .child(field(
                t("settings.theme.label"),
                select_trigger(
                    "set-theme",
                    t(THEMES
                        .iter()
                        .find(|(id, _)| *id == theme)
                        .map_or("settings.theme.system", |x| x.1)),
                    self.settings.theme_anchor.clone(),
                    self.settings.theme_open,
                    k,
                    cx.reduce_motion(),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.theme_open = !this.settings.theme_open;
                    cx.notify();
                })),
                None,
            ))
            .child(field(
                t("settings.lang.label"),
                select_trigger(
                    "set-lang",
                    LANGS
                        .iter()
                        .find(|(id, _)| *id == lang)
                        .map_or("", |x| x.1)
                        .to_string(),
                    self.settings.lang_anchor.clone(),
                    self.settings.lang_open,
                    k,
                    cx.reduce_motion(),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings.lang_open = !this.settings.lang_open;
                    cx.notify();
                })),
                Some(t("settings.lang.hint")),
            ))
    }

    /// 테마 즉시 적용 — 지금 앱의 til.theme 그대로
    pub(crate) fn set_theme_pref(
        &mut self,
        pref: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        amber_gpui::prefs::set(&self.db, "til.theme", pref);
        crate::theme::apply(Some(pref), window.appearance(), cx);
        // 테마를 따라 다시 그려 두는 그림(표식 등)은 다음 그리기에서 다시 굽는다
        cx.notify();
    }

    /// 언어 적용 — 저장하고 앱을 다시 띄운다(지금 앱은 창을 다시 불러온다)
    fn apply_lang(&mut self, cx: &mut Context<Self>) {
        let Some(lang) = self.settings.lang_pending.take() else {
            return;
        };
        amber_gpui::prefs::set(&self.db, "amber.lang", lang);
        if !cfg!(test) {
            cx.restart();
        }
        cx.notify();
    }

    pub(crate) fn appearance_menu(&self, k: &Tokens, cx: &mut Context<Self>) -> Option<Deferred> {
        if !self.settings.open || self.settings.tab != Tab::Appearance {
            return None;
        }
        if self.settings.theme_open {
            let cur = self.theme_pref();
            let items = THEMES
                .iter()
                .map(|(id, label)| crate::menu::MenuItem {
                    label: t(label),
                    checked: *id == cur,
                    ..Default::default()
                })
                .collect();
            let (pick, close) = (cx.entity().downgrade(), cx.entity().downgrade());
            return Some(crate::menu::select_menu(
                "set-theme-menu",
                self.settings.theme_anchor.get(),
                items,
                k,
                cx.reduce_motion(),
                move |i, window, cx| {
                    let _ = pick.update(cx, |this, cx| {
                        this.settings.theme_open = false;
                        this.set_theme_pref(THEMES[i].0, window, cx);
                    });
                },
                move |_, cx| {
                    let _ = close.update(cx, |this, cx| {
                        this.settings.theme_open = false;
                        cx.notify();
                    });
                },
            ));
        }
        if self.settings.lang_open {
            let cur = if amber_gpui::i18n::is_ko() {
                "ko"
            } else {
                "en"
            };
            let items = LANGS
                .iter()
                .map(|(id, label)| crate::menu::MenuItem {
                    label: label.to_string(),
                    checked: *id == cur,
                    ..Default::default()
                })
                .collect();
            let (pick, close) = (cx.entity().downgrade(), cx.entity().downgrade());
            return Some(crate::menu::select_menu(
                "set-lang-menu",
                self.settings.lang_anchor.get(),
                items,
                k,
                cx.reduce_motion(),
                move |i, _, cx| {
                    let _ = pick.update(cx, |this, cx| {
                        this.settings.lang_open = false;
                        let v = LANGS[i].0;
                        if v != cur {
                            this.settings.lang_pending = Some(v);
                        }
                        cx.notify();
                    });
                },
                move |_, cx| {
                    let _ = close.update(cx, |this, cx| {
                        this.settings.lang_open = false;
                        cx.notify();
                    });
                },
            ));
        }
        None
    }

    /// 언어 바꾸기 확인 — 설정 위에 좁게
    pub(crate) fn lang_confirm_modal(&self, k: &Tokens, cx: &mut Context<Self>) -> Option<Div> {
        self.settings.lang_pending?;
        let cancel = || {
            cx.listener(|this, _, _, cx| {
                this.settings.lang_pending = None;
                cx.notify();
            })
        };
        Some(crate::dialog::shell(
            k,
            440.,
            t("settings.lang.confirmTitle"),
            div()
                .child(t("settings.lang.confirmBody"))
                .into_any_element(),
            vec![
                button("set-lang-cancel", k, false, false)
                    .child(t("common.cancel"))
                    .on_click(cancel()),
                crate::day_card::primary_button("set-lang-apply", k, false)
                    .child(t("settings.lang.apply"))
                    .on_click(cx.listener(|this, _, _, cx| this.apply_lang(cx))),
            ],
            cancel(),
        ))
    }
}

impl Spike {
    /// 백업 — 폴더를 고르면 그 안에 amber-backup-<시각>/ 을 만든다(작업 폴더를 바꿨으면 그 폴더도 함께)
    fn pick_backup_folder(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t("settings.backup.pickTitle").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(dir) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |s, cx| {
                s.run_backup(dir.to_string_lossy().into_owned(), cx)
            });
        })
        .detach();
    }

    pub(crate) fn run_backup(&mut self, dest: String, cx: &mut Context<Self>) {
        if self.settings.backing_up {
            return;
        }
        self.settings.backing_up = true;
        self.settings.backup_result = None;
        // 기본 보관함이 아닌 작업 폴더 — vault/ 밖에 있어 따로 넘겨야 백업에 담긴다
        let mut extra = Vec::new();
        for (section, cfg) in [
            ("notes", &amber_gpui::vault::NOTES),
            ("diagrams", &amber_gpui::vault::DIAGRAMS),
        ] {
            let root = amber_gpui::vault::Tree::new(&self.db, cfg).full("");
            if root != cfg.root {
                extra.push((section.to_string(), root));
            }
        }
        let tz = -chrono::Local::now().offset().local_minus_utc() / 60;
        let rx = crate::ai::spawn(amber_core::files::create_backup(
            self.db.at("amber.db"),
            self.db.data_dir(),
            dest,
            tz,
            Some(extra),
        ));
        cx.spawn(async move |this, cx| {
            let ex = cx.background_executor().clone();
            let r = crate::ai::wait(rx, ex).await;
            let _ = this.update(cx, |s, cx| {
                s.settings.backing_up = false;
                s.settings.backup_result = r.map(|r| match r {
                    Ok(out) => (
                        true,
                        amber_gpui::i18n::t_with("settings.backup.done", &[("path", &out)]),
                    ),
                    Err(e) => (
                        false,
                        amber_gpui::i18n::t_with(
                            "settings.backup.fail",
                            &[("err", &crate::ai::err_text(&e))],
                        ),
                    ),
                });
                // 판을 맨 위로 — 아래로 굴려 둔 채면 결과를 못 보고 지나친다
                s.settings.pane.set_offset(point(px(0.), px(0.)));
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
