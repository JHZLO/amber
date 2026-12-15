use gpui_kit::{Context, Window};

use crate::vault_pane::Which;
use crate::{Section, Spike};

enum Modal {
    Discard,
    Zoom,
    Confirm,
    NotePrompt,
    Name(Which),
    NoteAi,
    Search,
    Auth,
    Onboarding,
    Connection,
    Disconnect,
    Legacy,
    Settings,
    Report,
    DiagramAi,
    DiagramPrompt,
}

impl Spike {
    // 렌더링의 역순. 가려진 탭의 상태는 현재 창의 키를 가로채지 않는다.
    fn top_modal(&self) -> Option<Modal> {
        let names = if self.section == Section::Diagrams {
            Which::Diagrams
        } else {
            Which::Notes
        };
        Some(if self.confirming_discard() {
            Modal::Discard
        } else if self.mmd_zoom.is_some() {
            Modal::Zoom
        } else if self.confirm.is_some() {
            Modal::Confirm
        } else if self.notes.prompt.is_some() {
            Modal::NotePrompt
        } else if self.ui(names).names.is_some() {
            Modal::Name(names)
        } else if self.section == Section::Notes && self.notes.span_modal.is_some() {
            Modal::NoteAi
        } else if self.search.is_some() {
            Modal::Search
        } else if self.auth.is_some() {
            Modal::Auth
        } else if self.onboarding.is_some() {
            Modal::Onboarding
        } else if self.erd.conn.is_some() {
            Modal::Connection
        } else if self.erd.confirm_disconnect.is_some() {
            Modal::Disconnect
        } else if self.section == Section::Erd && self.erd.confirm_legacy {
            Modal::Legacy
        } else if self.settings.open {
            Modal::Settings
        } else if self.section == Section::Todo && self.report_modal_open() {
            Modal::Report
        } else if self.section == Section::Diagrams && self.diagrams.ai.is_some() {
            Modal::DiagramAi
        } else if self.section == Section::Diagrams && self.diagrams.prompt.is_some() {
            Modal::DiagramPrompt
        } else if self.section == Section::Notes && self.notes.ai_modal.is_some() {
            Modal::NoteAi
        } else {
            return None;
        })
    }

    pub(crate) fn shielded(&self) -> bool {
        self.top_modal().is_some()
    }

    // 입력칸이 처리한 뒤 뿌리까지 온 키다. 모달이 있으면 아래 화면의 단축키는 실행하지 않는다.
    pub(crate) fn route_modal_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(modal) = self.top_modal() else {
            return false;
        };
        if key != "escape" {
            return true;
        }
        match modal {
            Modal::Discard => {
                self.close_dirty_keep(window, cx);
            }
            Modal::Zoom => self.mmd_zoom = None,
            Modal::Confirm => self.confirm = None,
            Modal::NotePrompt => self.notes.prompt = None,
            Modal::Name(w) => {
                let name = match w {
                    Which::Notes => "names-notes",
                    Which::Diagrams => "names-diagrams",
                };
                self.esc_close(name, window, cx, move |s, _, _| s.ui_mut(w).names = None);
            }
            Modal::NoteAi => {
                self.ai_modal_escape(window, cx);
            }
            Modal::Search => self.esc_close("search", window, cx, |s, w, cx| s.close_search(w, cx)),
            Modal::Auth => self.esc_close("auth", window, cx, |s, w, cx| s.close_auth(w, cx)),
            Modal::Onboarding => self.onboard_skip(cx),
            Modal::Connection => {
                if let Some(m) = self.erd.conn.as_mut()
                    && !m.close_tls_menu()
                    && !m.busy
                {
                    self.esc_close("erd-conn", window, cx, |s, w, cx| s.close_conn_modal(w, cx));
                }
            }
            Modal::Disconnect => self.close_disconnect(cx),
            Modal::Legacy => self.erd.confirm_legacy = false,
            Modal::Settings => self.settings_escape(window, cx),
            Modal::Report => {
                self.report_escape();
            }
            Modal::DiagramAi => {
                self.dgm_ai_escape(window, cx);
            }
            Modal::DiagramPrompt => self.diagrams.prompt = None,
        }
        cx.stop_propagation();
        cx.notify();
        true
    }

    fn settings_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.prompt_del.take().is_some() {
        } else if let Some(p) = self.settings.db_password.as_ref() {
            if !p.busy {
                self.esc_close("db-password", window, cx, |s, w, cx| {
                    s.settings.db_password = None;
                    s.focus.focus(w, cx);
                });
            }
        } else if self.settings.prompt_edit.is_some() {
            self.esc_close("settings-prompt", window, cx, |s, w, cx| {
                s.prompt_cancel(w, cx)
            });
        } else if self.settings.lang_pending.take().is_some()
            || std::mem::take(&mut self.settings.theme_open)
            || std::mem::take(&mut self.settings.lang_open)
        {
        } else if !self.ai_escape() && !self.close_settings_menu() {
            if self.settings_dirty(cx) {
                self.request_close_settings(cx);
            } else {
                self.esc_close("settings", window, cx, |s, _, cx| s.close_settings(cx));
            }
        }
    }
}
