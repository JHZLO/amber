// 켜고 끄기(Toggle switch) — designbookmark Toggle switch(.claude/DESIGN.md §9.13). 손잡이는 자리 스프링(320/18)과
// 늘이기 스프링(300/20)을 갖는다. 누르면 늘이기를 속도 60 으로 튕겨 손잡이가 가는 쪽으로 길어졌다가, 자리가 살짝
// 튀며 내려앉고 다시 동그래진다. 바탕은 켜질수록 초록(success)으로 섞인다(원본 색 — §9.6 의 끝낸 칸과 같은 예외).
//
//   switch::toggle("rep-on-github", k, on, disabled, reduce).on_click(..)

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::check_motion::mix;
use crate::day_card::Tag;
use crate::motion;
use crate::theme::Tokens;

// 원본 52 x 32, 손잡이 26 을 설정 줄(체크 칸 20px)에 맞춰 같은 비례로 줄였다
const W: f32 = 34.;
const H: f32 = 20.;
const KNOB: f32 = 16.;
const INSET: f32 = (H - KNOB) / 2.;
const TRAVEL: f32 = W - KNOB - INSET * 2.;
/// 원본은 손잡이 26 에 10 — 같은 비례
const GROW: f32 = 10. * KNOB / 26.;

pub fn toggle(
    id: impl Into<SharedString>,
    k: &Tokens,
    on: bool,
    disabled: bool,
    reduce: bool,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    let key = format!("switch/{id}");
    let stretch = format!("{key}/w");
    if motion::since(&key, on) == 0. && !reduce {
        motion::kick(&stretch, 0., 60.);
    }
    let p = motion::spring(
        &format!("{key}/p"),
        if on { 1. } else { 0. },
        320.,
        18.,
        reduce,
    );
    let w = motion::spring(&stretch, 0., 300., 20., reduce);
    let grow = w.x.clamp(0., 1.) * GROW;
    let x = p.x * TRAVEL;
    // 가는 쪽 모서리가 앞선다 — 켜질 땐 늘어난 만큼 왼쪽 모서리를 남겨 둔다
    let left = if on { x - grow * p.x.clamp(0., 1.) } else { x };
    div()
        .id(id.clone())
        .tag(id)
        .relative()
        .w(px(W))
        .h(px(H))
        .flex_shrink_0()
        .rounded_full()
        .bg(mix(k.border_strong, k.success, p.x.clamp(0., 1.)))
        .child(
            div()
                .absolute()
                .top(px(INSET))
                .left(px(INSET + left))
                .w(px(KNOB + grow))
                .h(px(KNOB))
                .rounded_full()
                .bg(white())
                .shadow(vec![BoxShadow {
                    color: k.shadow_sm,
                    offset: point(px(0.), px(1.)),
                    blur_radius: px(2.),
                    spread_radius: px(0.),
                    inset: false,
                }]),
        )
        .children(motion::frames(p.moving || w.moving))
        .when(disabled, |d| d.opacity(0.4))
        .when(!disabled, |d| d.cursor_pointer())
}
