// 도는 중 → 끝(Loading > Success) — designbookmark Loading success(.claude/DESIGN.md §9.23). 누르면 글자가 아래로 빠지고
// 단추가 도는 표시만 담는 폭으로 준다(폭 300/22). 일이 끝나면 초록으로 섞이며(200/30) 다시 펴지고, 체크가 그어지고
// (0.15초 뒤 120/20) '됨' 글자가 12px 아래에서 떠오른다(220/20). 2초 뒤 원래 글자가 아래에서 돌아온다(400/30).
//
//   let (inner, green) = loading_success::content("erd-sync", phase, idle, t("..synced"), k, reduce);
//   button(..).when(green > 0.01, |b| b.bg(mix(k.surface_2, k.success, green))).child(inner)

use gpui_kit::*;

use crate::check_motion::{drawn_check, mix};
use crate::motion;
use crate::theme::Tokens;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Idle,
    Busy,
    Done,
}

/// 끝 표시가 머무는 시간
pub const DONE_SECS: f32 = 2.;

/// 단추 안쪽과 초록 섞임(0..1) — 바탕은 부르는 쪽이 칠한다(단추마다 바탕이 다르다)
pub fn content(
    key: &'static str,
    phase: Phase,
    idle: AnyElement,
    done: String,
    k: &Tokens,
    reduce: bool,
) -> (Div, f32) {
    // 이 상태로 막 들어왔으면 그 상태의 드러남 스프링을 처음부터
    // (처음 그릴 때는 이미 드러난 채로 — 앱을 켜자마자 움직이지 않게)
    let enter = |name: &str, kc: (f32, f32)| {
        let state_key = format!("ls/{key}/{name}");
        let c_key = format!("{state_key}/c");
        if motion::since(&state_key, true) == 0. {
            motion::reset(&c_key);
            motion::spring_from(&c_key, 0., 1., kc.0, kc.1, reduce)
        } else {
            motion::spring(&c_key, 1., kc.0, kc.1, reduce)
        }
    };
    let green = motion::spring(
        &format!("ls/{key}/g"),
        if phase == Phase::Done { 1. } else { 0. },
        200.,
        30.,
        reduce,
    );
    let on_green = mix(k.text, k.surface, green.x.clamp(0., 1.));
    let (inner, moving) = match phase {
        Phase::Idle => {
            let c = enter("idle", (400., 30.));
            (
                div()
                    .relative()
                    .top(px((1. - c.x) * 14.))
                    .opacity(c.x.clamp(0., 1.))
                    .child(idle),
                c.moving,
            )
        }
        Phase::Busy => {
            let c = enter("busy", (300., 28.));
            (
                div()
                    .opacity(c.x.clamp(0., 1.))
                    .child(crate::spinner::spinner(k, reduce)),
                c.moving,
            )
        }
        Phase::Done => {
            let c = enter("done", (220., 20.));
            let since = motion::since(&format!("ls/{key}/done-k"), true);
            if since == 0. {
                motion::reset(&format!("ls/{key}/check"));
            }
            let check = motion::spring(
                &format!("ls/{key}/check"),
                if since >= 0.15 || reduce { 1. } else { 0. },
                120.,
                20.,
                reduce,
            );
            (
                div()
                    .relative()
                    .top(px((1. - c.x) * 12.))
                    .opacity(c.x.clamp(0., 1.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_color(on_green)
                    .child(drawn_check(14., check.x, on_green, 2.))
                    .child(done),
                // 끝 표시는 머무는 동안 계속 다시 그려야 제때 돌아간다
                true,
            )
        }
    };
    // 다른 상태에서 떠난 표시(since 의 깃발)를 내려 둔다 — 다시 들어올 때 처음부터
    for (name, on) in [
        ("idle", phase == Phase::Idle),
        ("busy", phase == Phase::Busy),
        ("done", phase == Phase::Done),
    ] {
        if !on {
            motion::since(&format!("ls/{key}/{name}"), false);
        }
    }
    if phase != Phase::Done {
        motion::since(&format!("ls/{key}/done-k"), false);
    }
    let width = motion::bounds(key, 0).map(|b| {
        motion::spring(
            &format!("ls/{key}/w"),
            f32::from(b.size.width),
            300.,
            22.,
            reduce,
        )
    });
    let measured = div()
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(motion::measure(key, 0))
        .child(inner);
    let mut clip = div()
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .child(measured);
    if let Some(w) = width {
        clip = clip.w(px(w.x.max(0.)));
    }
    (
        clip.children(motion::frames(
            moving || green.moving || width.is_some_and(|w| w.moving),
        )),
        green.x.clamp(0., 1.),
    )
}
