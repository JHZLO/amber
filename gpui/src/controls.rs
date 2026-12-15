use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::assets::icon;
use crate::theme::Tokens;

/// 화면 조작 시험대(ui_tests)가 이 이름으로 요소를 찾는다 — 시험 빌드가 아니면 아무 일도 안 한다
pub trait Tag {
    fn tag(self, name: impl Into<SharedString>) -> Self;
}

impl Tag for Stateful<Div> {
    fn tag(self, name: impl Into<SharedString>) -> Self {
        let name: SharedString = name.into();
        self.debug_selector(move || name.to_string())
    }
}

impl Tag for Div {
    fn tag(self, name: impl Into<SharedString>) -> Self {
        let name: SharedString = name.into();
        self.debug_selector(move || name.to_string())
    }
}

/// .btn.btn-sm — 알약 단추(칩 바탕, 테 없음). ghost 면 평소엔 바탕이 없다(카드 머리 띠의 단추)
pub fn button(
    id: impl Into<SharedString>,
    k: &Tokens,
    ghost: bool,
    disabled: bool,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    div()
        .id(id.clone())
        .tag(id)
        .h(px(28.))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded_full()
        .border_1()
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .border_color(transparent_black())
        .when(ghost, |d| d.text_color(k.text_2))
        .when(!ghost, |d| d.bg(k.chip_fill).text_color(k.text))
        .when(disabled, |d| d.text_color(k.text_3).opacity(0.6))
        .when(!disabled, |d| {
            let fill_hover = k.chip_fill_hover;
            let text = k.text;
            d.cursor_pointer()
                .hover(move |s| s.bg(fill_hover).text_color(text))
        })
}

/// .btn-primary — 주 동작(저장 등). 진한 칩 바탕 알약, 글자는 굵게. 반전 채움은 쓰지 않는다 — 부르는 쪽이
/// 아이콘을 글자색으로 칠해 두어 반전하면 아이콘이 바탕에 묻힌다
pub fn primary_button(id: impl Into<SharedString>, k: &Tokens, disabled: bool) -> Stateful<Div> {
    let id: SharedString = id.into();
    let hover = k.chip_fill_accent_hover;
    div()
        .id(id.clone())
        .tag(id)
        .h(px(28.))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded_full()
        .border_1()
        .border_color(transparent_black())
        .bg(k.chip_fill_accent)
        .text_size(px(12.))
        .font_weight(FontWeight::BOLD)
        .whitespace_nowrap()
        .text_color(k.text)
        .when(disabled, |d| d.opacity(0.6))
        .when(!disabled, |d| {
            d.cursor_pointer().hover(move |s| s.bg(hover))
        })
}

/// .btn-danger — 지우기 확인의 '삭제'. 평소엔 빨간 글자, 손이 닿으면 빨간 테와 옅은 바탕
pub fn danger_button(id: impl Into<SharedString>, k: &Tokens) -> Stateful<Div> {
    let id: SharedString = id.into();
    let (danger, soft) = (k.danger, k.danger_soft);
    div()
        .id(id.clone())
        .tag(id)
        .h(px(28.))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded_full()
        .border_1()
        .border_color(transparent_black())
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(danger)
        .cursor_pointer()
        .hover(move |s| s.bg(soft).border_color(danger))
}

/// 둥근 체크 — 끝낸 일은 강조 칩에 체크 표시(.checkbox). ui.tsx 의 Checkbox 도 같은 모양
pub(crate) fn checkbox(
    id: impl Into<SharedString>,
    k: &Tokens,
    checked: bool,
    disabled: bool,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    let accent = k.chip_fill_accent;
    div()
        .id(id.clone())
        .tag(id)
        .size(px(20.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border(px(1.5))
        .border_color(k.border_strong)
        .when(checked, |d| d.bg(accent).border_color(transparent_black()))
        .when(checked, |d| d.child(icon("check", 13.).text_color(k.text)))
        .when(disabled, |d| d.opacity(0.4))
        .when(!disabled, |d| {
            let hover = k.text_2;
            d.cursor_pointer().hover(move |s| s.border_color(hover))
        })
}

/// .chip — 칩(근거 소스, 요일, 빠른 검색 종류, DB 환경)
pub(crate) fn chip(k: &Tokens) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .whitespace_nowrap()
        .text_size(px(12.))
        .text_color(k.text_2)
        .border_1()
        .border_color(transparent_black())
        .rounded(px(6.))
        .px(px(9.))
        .py(px(3.))
        .bg(k.chip_fill)
}
