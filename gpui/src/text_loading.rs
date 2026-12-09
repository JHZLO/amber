// 생각하는 글자(AI text loading) — Kokonut UI AI Text Loading(.claude/DESIGN.md §8.21). 글자를 따라 부드러운 밝기 물결이
// 지나가고(1.6초 ease-in-out, 가운데서 0.3, 글자마다 0.07초 늦게), 문구가 바뀌면 옛 글자는 0.15초에 6px 위로 빠지고
// 새 글자가 하나씩(0.018초 간격) 8px 아래에서 0.28초에 떠오른다(이징 0.23, 1, 0.32, 1 — 원본 그대로).
// 원본은 정해진 문구를 돌려 보이지만 우리는 실제 상태 문구 하나만 쓴다(지어낸 진행을 보이지 않는다).
//
//   text_loading::text("report-thinking", &label, k.text_2, reduce)

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::agent_steps::ease_out;
use crate::motion;

const WAVE: f32 = 1.6;
const WAVE_STEP: f32 = 0.07;
const STAGGER: f32 = 0.018;
const ENTER: f32 = 0.28;
const EXIT: f32 = 0.15;

struct State {
    label: String,
    /// 문구가 바뀐 시각(처음 문구는 None — 떠오르지 않는다), 옛 문구
    changed: Option<(Instant, String)>,
    wave_from: Instant,
}

thread_local! {
    static STATES: RefCell<HashMap<String, State>> = RefCell::default();
}

fn letters(label: &str, f: impl Fn(usize) -> (f32, f32), color: Hsla) -> Div {
    div()
        .flex()
        .flex_nowrap()
        .children(label.chars().enumerate().map(|(i, ch)| {
            let (op, dy) = f(i);
            div()
                .relative()
                .top(px(dy))
                .text_color(color.opacity(op.clamp(0., 1.)))
                .child(if ch == ' ' {
                    "\u{a0}".to_string()
                } else {
                    ch.to_string()
                })
        }))
}

pub fn text(key: &str, label: &str, color: Hsla, reduce: bool) -> Div {
    if reduce {
        return div().text_color(color).child(label.to_string());
    }
    let now = Instant::now();
    let (wave_t, change) = STATES.with(|m| {
        let mut m = m.borrow_mut();
        let st = m.entry(key.to_string()).or_insert_with(|| State {
            label: label.to_string(),
            changed: None,
            wave_from: now,
        });
        if st.label != label {
            let old = std::mem::replace(&mut st.label, label.to_string());
            st.changed = Some((now, old));
        }
        (
            now.duration_since(st.wave_from).as_secs_f32(),
            st.changed
                .as_ref()
                .map(|(at, old)| (now.duration_since(*at).as_secs_f32(), old.clone())),
        )
    });
    let wave = |i: usize| {
        let x = ((wave_t - i as f32 * WAVE_STEP) / WAVE).rem_euclid(1.);
        let tri = 1. - (2. * x - 1.).abs();
        1. - 0.7 * tri * tri * (3. - 2. * tri)
    };
    let enter = |i: usize| {
        change
            .as_ref()
            .map_or(1., |(t, _)| ease_out((t - i as f32 * STAGGER) / ENTER))
    };
    let leaving = change.as_ref().filter(|(t, _)| *t < EXIT);
    div()
        .relative()
        .child(letters(
            label,
            |i| (wave(i) * enter(i), (1. - enter(i)) * 8.),
            color,
        ))
        .when_some(leaving, |d, (t, old)| {
            let e = ease_out(t / EXIT);
            d.child(
                letters(old, |_| (1. - e, -6. * e), color)
                    .absolute()
                    .top_0()
                    .left_0(),
            )
        })
        .children(motion::frames(true))
}
