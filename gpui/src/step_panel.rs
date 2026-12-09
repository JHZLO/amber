// 단계 판 — 한 판 안에서 차례로 끝내는 일(.claude/DESIGN.md §7.11 "CLI 기기 연결"의 판, 지금은 설정 › CLI 의 기기 추가).
// 번호 동그라미(끝 = 초록 체크, 지금 = 밝은 테, 대기 = 흐린 테), 제목과 설명 한 줄, 오른쪽 동작 하나. 단계 사이엔 가는 줄,
// 판은 강조 유리 테. 기다리다 무언가 들어오는 단계는 body_row 로 본문을 통째로 받는다(요청 카드처럼 키가 큰 것).
//
//   step_panel::panel(k)
//       .child(step_panel::row(step_panel::num("1", Mark::Done, k), title, Some(step_panel::sub(hint, k)), Some(action)))
//       .child(step_panel::divider(k))
//       .child(step_panel::body_row(step_panel::num("2", Mark::Current, k), body))

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::assets::icon;
use crate::theme::Tokens;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Pending,
    Current,
    Done,
}

/// 단계 번호 동그라미(24px)
pub fn num(n: &'static str, mark: Mark, k: &Tokens) -> Div {
    div()
        .size(px(24.))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .text_size(px(12.))
        .font_weight(FontWeight::BOLD)
        .map(|d| match mark {
            Mark::Done => d
                .bg(k.success_soft)
                .border_color(k.success)
                .text_color(k.success)
                .child(icon("check", 12.).text_color(k.success)),
            Mark::Current => d.border_color(k.text).text_color(k.text).child(n),
            Mark::Pending => d
                .border_color(k.border_strong)
                .text_color(k.text_2)
                .child(n),
        })
}

/// 한 단계 — 번호 | 제목(+설명) | 오른쪽 동작
pub fn row(num: Div, title: String, sub: Option<AnyElement>, right: Option<AnyElement>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .py(px(9.))
        .child(num)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .children(sub),
        )
        .children(right)
}

/// 본문이 큰 단계 — 번호는 위에 붙이고 본문을 통째로(기다리는 중 → 들어온 요청 카드)
pub fn body_row(num: Div, body: impl IntoElement) -> Div {
    div()
        .flex()
        .items_start()
        .gap(px(12.))
        .py(px(9.))
        .child(num)
        .child(div().flex_1().min_w_0().pt(px(2.)).child(body))
}

/// 제목 아래 설명 한 줄
pub fn sub(text: String, k: &Tokens) -> AnyElement {
    div()
        .mt(px(2.))
        .text_size(px(12.))
        .text_color(k.text_3)
        .child(text)
        .into_any_element()
}

/// 단계 사이의 가는 줄
pub fn divider(k: &Tokens) -> Div {
    div().h(px(1.)).bg(k.border)
}

/// 판 — 강조 유리 테. 단계와 줄을 차례로 담는다
pub fn panel(k: &Tokens) -> Div {
    div()
        .p(px(16.))
        .rounded(px(16.))
        .border_1()
        .border_color(k.glass_edge_accent)
        .bg(crate::settings_view::glass(k.glass_fill))
        .flex()
        .flex_col()
}
