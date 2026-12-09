// 작업 목록(AI task list) — SmoothUI AI Task List(.claude/DESIGN.md §8.23). 한 번에 하나만 움직인다: 도는 줄에만 밑줄이
// 글자 밑을 지나가고(1.4초 왕복), 끝난 줄은 체크가 그어지고(0.3초 ease-out, 에이전트 단계와 같은 곡선) 1px 내려앉으며
// 흐려진다. 머리의 끝난 수 / 전체는 줄에서 센다(따로 넘기지 않는다 — 어긋나지 않게).
//
//   task_list::list("report-tasks", title, Some(stop_button), &tasks, k, reduce)

use std::time::Duration;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::agent_steps::ease_out;
use crate::check_motion::drawn_check;
use crate::day_card::Tag;
use crate::motion;
use crate::theme::{TabularNums, Tokens};
use crate::tip::tip;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Pending,
    Running,
    Done,
    Failed,
}

pub struct Task {
    /// 줄의 이름표(시험과 말풍선이 찾는다)
    pub id: String,
    pub label: String,
    pub note: Option<String>,
    pub status: Status,
    /// 실패 사유 등 — 말풍선
    pub tip: Option<String>,
}

const DRAW: f32 = 0.3;

fn mark(t: &Task, since: f32, k: &Tokens, reduce: bool) -> AnyElement {
    let ring = |c: Hsla| {
        div()
            .size(px(14.))
            .rounded_full()
            .border(px(1.5))
            .border_color(c)
    };
    match t.status {
        Status::Pending => ring(k.border).into_any_element(),
        Status::Running => ring(k.text_2).into_any_element(),
        Status::Done => drawn_check(
            16.,
            if reduce { 1. } else { ease_out(since / DRAW) },
            k.success,
            2.,
        )
        .into_any_element(),
        Status::Failed => crate::assets::icon("x", 14.)
            .text_color(k.danger)
            .into_any_element(),
    }
}

/// right = 머리 줄 오른쪽 끝(이 일을 멈추는 단추 등 — 멈출 대상과 같은 줄)
pub fn list(
    key: &'static str,
    title: AnyElement,
    right: Option<AnyElement>,
    tasks: &[Task],
    k: &Tokens,
    reduce: bool,
) -> Div {
    let done = tasks.iter().filter(|t| t.status == Status::Done).count();
    let mut moving = false;
    let rows = tasks.iter().map(|t| {
        // 끝난 지 얼마나 — 체크 긋기와 내려앉기의 시계
        let since = motion::since(&format!("task/{key}/{}", t.id), t.status == Status::Done);
        let settle = if t.status == Status::Done && !reduce {
            ease_out(since / DRAW)
        } else if t.status == Status::Done {
            1.
        } else {
            0.
        };
        moving |= t.status == Status::Done && since < DRAW;
        let label_color = crate::check_motion::mix(k.text, k.text_3, settle);
        let label = div()
            .relative()
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if t.status == Status::Pending {
                k.text_3
            } else {
                label_color
            })
            .child(t.label.clone())
            // 도는 줄만 — 글자 밑을 지나가는 짧은 밑줄
            .when(t.status == Status::Running && !reduce, |d| {
                d.child(
                    div()
                        .absolute()
                        .bottom(px(-3.))
                        .h(px(1.5))
                        .w(relative(0.3))
                        .rounded_full()
                        .bg(k.text_2)
                        .with_animation(
                            ElementId::Name(format!("task-line-{key}-{}", t.id).into()),
                            Animation::new(Duration::from_millis(1400))
                                .repeat()
                                .with_easing(ease_in_out),
                            |d, x| {
                                // 왕복 — 0 → 0.7 → 0
                                let p = 1. - (2. * x - 1.).abs();
                                d.left(relative(0.7 * p))
                            },
                        ),
                )
            });
        let row = div()
            .id(ElementId::Name(t.id.clone().into()))
            .tag(t.id.clone())
            .relative()
            .top(px(settle))
            .flex()
            .items_center()
            .gap(px(10.))
            .py(px(5.))
            .child(
                div()
                    .size(px(16.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(mark(t, since, k, reduce)),
            )
            .child(label)
            .child(div().flex_1())
            .when_some(t.note.clone(), |d, n| {
                d.child(div().text_size(px(12.)).text_color(k.text_3).child(n))
            });
        match &t.tip {
            Some(s) => row.tooltip(tip(s.clone())).into_any_element(),
            None => row.into_any_element(),
        }
    });
    let rows: Vec<AnyElement> = rows.collect();
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .mb(px(4.))
                .text_size(px(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title)
                .child(div().flex_1())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .text_size(px(12.))
                        .text_color(k.text_3)
                        .child(crate::number_roll::roll(
                            &format!("task/{key}"),
                            done as i64,
                            16.,
                            reduce,
                        ))
                        .tabular_nums()
                        .child(format!("/{}", tasks.len())),
                )
                .children(right),
        )
        .children(rows)
        .children(motion::frames(moving))
}
