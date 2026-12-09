// 굴러 바뀌는 숫자(Number roll) — designbookmark Number stepper 의 굴림(.claude/DESIGN.md §8.25). 값이 바뀌면 굴림
// 스프링을 1 로 되돌려 0 에 가라앉힌다(260/24): 커지면 새 숫자가 아래에서 올라오고 옛 숫자는 위로 빠진다(작아지면 반대).
//
//   number_roll::roll("group-3", kids_done, 18., reduce)   // 키는 그 숫자 자리마다 하나

use std::cell::RefCell;
use std::collections::HashMap;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::motion;
use crate::theme::TabularNums;

thread_local! {
    /// 키마다 (지금 값, 옛 값, 방향 1 = 커짐)
    static VALUES: RefCell<HashMap<String, (i64, i64, f32)>> = RefCell::default();
}

/// line = 글자 한 줄 높이(굴러가는 거리이자 잘라 보이는 칸의 키)
pub fn roll(key: &str, value: i64, line: f32, reduce: bool) -> Div {
    let spring_key = format!("roll/{key}/r");
    let (prev, dir, changed) = VALUES.with(|m| {
        let mut m = m.borrow_mut();
        match m.get_mut(key) {
            Some(e) if e.0 != value => {
                *e = (value, e.0, if value > e.0 { 1. } else { -1. });
                (e.1, e.2, true)
            }
            Some(e) => (e.1, e.2, false),
            None => {
                m.insert(key.to_string(), (value, value, 1.));
                (value, 1., false)
            }
        }
    });
    if changed {
        motion::reset(&spring_key);
    }
    let r = motion::spring_from(
        &spring_key,
        if changed { 1. } else { 0. },
        0.,
        260.,
        24.,
        reduce,
    );
    let rx = r.x.clamp(-1., 1.);
    div()
        .tabular_nums()
        .relative()
        .h(px(line))
        .overflow_hidden()
        .flex()
        .items_center()
        .child(
            div()
                .relative()
                .top(px(dir * rx * line))
                .opacity((1. - rx.abs()).clamp(0., 1.))
                .child(value.to_string()),
        )
        .when(r.moving, |d| {
            d.child(
                div()
                    .absolute()
                    .left_0()
                    .top(px((rx - 1.) * dir * line))
                    .opacity(rx.clamp(0., 1.))
                    .child(prev.to_string()),
            )
            .children(motion::frames(true))
        })
}
