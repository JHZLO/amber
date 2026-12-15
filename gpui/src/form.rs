use crate::theme::Tokens;
use gpui_kit::*;

/// 결과 알림(.error-note / .ok-note / .warn-note) — 왼쪽 바 + 옅은 바탕
#[derive(Clone, Copy)]
pub enum Note {
    Error,
    Ok,
    Warn,
    Info,
}

pub fn note_box(kind: Note, k: &Tokens) -> Div {
    let (bg, fg, bar) = match kind {
        Note::Error => (k.danger_soft, k.danger_text, k.danger),
        Note::Ok => (k.success_soft, k.success_text, k.success),
        Note::Warn => (k.surface_2, k.text, k.warning),
        Note::Info => (k.surface_2, k.text, k.text),
    };
    div()
        .px(px(12.))
        .py(px(10.))
        .rounded(px(4.))
        .border_l(px(3.))
        .border_color(bar)
        .bg(bg)
        .text_color(fg)
        .text_size(px(13.))
}

pub(crate) fn field_label(text: String, k: &Tokens) -> Div {
    div()
        .mb(px(5.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(k.text_2)
        .child(text)
}

pub(crate) fn hint(text: String, k: &Tokens) -> Div {
    div()
        .mt(px(6.))
        .text_size(px(12.))
        .text_color(k.text_3)
        .child(text)
}
