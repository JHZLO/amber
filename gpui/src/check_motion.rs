// 체크 모션 — 할 일을 끝낼 때(.claude/DESIGN.md §8.4). designbookmark 의 Checkbox list 를 GPUI 로 옮겼다: 칸이 초록으로
// 차오르며 톡 튀고, 조금 뒤 체크가 그어지고, 그 뒤 글자 위로 줄이 왼쪽에서 오른쪽으로 지나가며 글자가 흐려진다.
// 스프링은 원본 그대로 — 채움 300/24, 튐 520/13(눌린 0.7 에서 위로 차고 오른다), 체크 160/20(0.08초 뒤), 줄 140/22(0.16초 뒤).
// 상태를 들지 않는다: 누른 시각과 방향만 받아 그때부터 스프링을 다시 풀어 지금 값을 낸다(at). 색은 원본처럼 칸이 초록
// (success 토큰), 체크는 판 색, 줄은 흐린 글자색이다(끝낸 일만 초록 — 사용자가 고른 원본 모양).
//
//   let m = CheckMotion::of(self.check_anim.get(&id).copied(), done, reduce);
//   check_motion::checkbox(id, k, m, disabled)            // 칸
//   check_motion::strike(content, m.strike, k.text_3, ..)  // 지나가는 줄(다 그어지면 글자 자체의 취소선)

use std::time::Instant;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::day_card::Tag;
use crate::theme::Tokens;

/// 가장 느린 줄 스프링까지 가라앉는 시간 — 이 뒤로는 끝난 값
pub const DURATION: f32 = 1.2;
const DT: f32 = 1. / 240.;
const BOX: f32 = 20.;
/// 원본 체크 경로(24 칸 viewBox)와 그 길이
const CHECK: [(f32, f32); 3] = [(6., 12.5), (10., 16.5), (18., 8.)];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CheckMotion {
    /// 칸 채움 0..1
    pub fill: f32,
    /// 칸 크기 배율(튐)
    pub pop: f32,
    /// 체크가 그어진 정도 0..1
    pub check: f32,
    /// 글자 위 줄이 지나간 정도 0..1
    pub strike: f32,
}

struct Spring {
    x: f32,
    v: f32,
    k: f32,
    c: f32,
}

impl Spring {
    fn step(&mut self, target: f32) {
        self.v += (-self.k * (self.x - target) - self.c * self.v) * DT;
        self.x += self.v * DT;
    }
}

impl CheckMotion {
    pub fn settled(on: bool) -> Self {
        let v = if on { 1. } else { 0. };
        CheckMotion {
            fill: v,
            pop: 1.,
            check: v,
            strike: v,
        }
    }

    /// 누른 지 elapsed 초 — on 이면 끝내는 쪽, 아니면 되돌리는 쪽
    pub fn at(elapsed: f32, on: bool) -> Self {
        let from = if on { 0. } else { 1. };
        let to = 1. - from;
        let mut fill = Spring {
            x: from,
            v: 0.,
            k: 300.,
            c: 24.,
        };
        let mut pop = Spring {
            x: if on { 0.7 } else { 0.85 },
            v: 5.,
            k: 520.,
            c: 13.,
        };
        let mut check = Spring {
            x: from,
            v: 0.,
            k: 160.,
            c: 20.,
        };
        let mut strike = Spring {
            x: from,
            v: 0.,
            k: 140.,
            c: 22.,
        };
        let steps = (elapsed.clamp(0., DURATION) / DT) as usize;
        for i in 0..steps {
            let t = i as f32 * DT;
            fill.step(to);
            pop.step(1.);
            // 끝낼 땐 체크와 줄이 차례로 늦게, 되돌릴 땐 함께 바로
            check.step(if on && t < 0.08 { from } else { to });
            strike.step(if on && t < 0.16 { from } else { to });
        }
        CheckMotion {
            fill: fill.x.clamp(0., 1.),
            pop: pop.x,
            check: check.x.clamp(0., 1.),
            strike: strike.x.clamp(0., 1.),
        }
    }

    /// 화면에 그릴 값과, 아직 움직이는 중인지. anim = (누른 시각, 끝내는 쪽인가). 움직임 줄이기면 바로 끝난 값
    pub fn of(anim: Option<(Instant, bool)>, done: bool, reduce: bool) -> (Self, bool) {
        match anim {
            Some((at, on)) if on == done && !reduce => {
                let e = at.elapsed().as_secs_f32();
                if e < DURATION {
                    return (Self::at(e, on), true);
                }
                (Self::settled(done), false)
            }
            _ => (Self::settled(done), false),
        }
    }
}

/// 체크 경로의 앞 t(0..1) 만큼 — 원본의 dash offset 과 같은 길이 비율
fn check_path(origin: Point<Pixels>, scale: f32, t: f32, width: f32) -> Option<Path<Pixels>> {
    let at = |(x, y): (f32, f32)| point(origin.x + px(x * scale), origin.y + px(y * scale));
    let len = |a: (f32, f32), b: (f32, f32)| ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
    let (l1, l2) = (len(CHECK[0], CHECK[1]), len(CHECK[1], CHECK[2]));
    let mut left = (l1 + l2) * t.clamp(0., 1.);
    if left <= 0.01 {
        return None;
    }
    let mut b = PathBuilder::stroke(px(width));
    b.move_to(at(CHECK[0]));
    for (seg, l) in [(0, l1), (1, l2)] {
        let (a, z) = (CHECK[seg], CHECK[seg + 1]);
        let f = (left / l).min(1.);
        b.line_to(at((a.0 + (z.0 - a.0) * f, a.1 + (z.1 - a.1) * f)));
        left -= l;
        if left <= 0. {
            break;
        }
    }
    b.build().ok()
}

/// 그려지는 체크 하나(24px 아이콘 비율을 size 에 맞춘다) — 앞 t 만큼만 긋는다. 다른 곳(작업 목록, 끝난 단추)도 이걸 쓴다
pub fn drawn_check(size: f32, t: f32, color: Hsla, width: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let s = f32::from(b.size.width) / 24.;
            if let Some(p) = check_path(b.origin, s, t, width) {
                window.paint_path(p, color);
            }
        },
    )
    .size(px(size))
    .flex_none()
}

/// 둥근 체크 칸 — 끝낸 일은 초록 칸에 체크. 크기는 그대로 두고 안쪽 원만 튄다(자리가 흔들리지 않게)
pub fn checkbox(
    id: impl Into<SharedString>,
    k: &Tokens,
    m: CheckMotion,
    disabled: bool,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    // 원본처럼 초록으로 차오른다 — 체크는 그 위에서 판 색(어두운 판의 밝은 초록 위엔 어둡게, 밝은 판의 짙은 초록 위엔 밝게)
    let (green, ring, ink, hover) = (k.success, k.border_strong, k.surface, k.text_2);
    let d = BOX * m.pop;
    div()
        .id(id.clone())
        .tag(id)
        .group("check-motion")
        .size(px(BOX))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .relative()
                .size(px(d))
                .flex_none()
                .rounded_full()
                .border(px(1.5))
                .border_color(ring)
                .when(!disabled, |c| {
                    c.group_hover("check-motion", move |s| s.border_color(hover))
                })
                .child(
                    div()
                        .absolute()
                        .top(px(-1.5))
                        .left(px(-1.5))
                        .size(px(d))
                        .rounded_full()
                        .bg(green)
                        .border(px(1.5))
                        .border_color(green)
                        .opacity(m.fill),
                )
                .child(
                    canvas(
                        |_, _, _| {},
                        move |b, _, window, _| {
                            // 원본 아이콘(13px) 비율로, 튀는 크기를 따라
                            let s = f32::from(b.size.width) / BOX * 13. / 24.;
                            let o = b.center() - point(px(12. * s), px(12. * s));
                            if let Some(p) = check_path(o, s, m.check, 1.6) {
                                window.paint_path(p, ink);
                            }
                        },
                    )
                    .absolute()
                    .top(px(-1.5))
                    .left(px(-1.5))
                    .size(px(d)),
                ),
        )
        .when(disabled, |d| d.opacity(0.4))
        .when(!disabled, |d| d.cursor_pointer())
}

/// 지나가는 줄 — 같은 글자를 투명하게 겹쳐 그 취소선만 보이고, 왼쪽부터 strike 만큼 드러낸다. 여러 줄이면 줄마다 함께
/// 그어진다. 안쪽 폭을 바깥의 1/strike 로 둬 원래 글과 같은 자리에서 줄이 바뀐다. 다 그어지면(1) None — 글자 자체에
/// line_through 를 건다
pub fn strike(
    content: String,
    strike: f32,
    color: Hsla,
    size: f32,
    line_height: f32,
) -> Option<Div> {
    if strike <= 0.001 || strike >= 0.999 {
        return None;
    }
    Some(
        div()
            .absolute()
            .top_0()
            .left_0()
            .bottom_0()
            .w(relative(strike))
            .overflow_hidden()
            .child(
                div()
                    .w(relative(1. / strike))
                    .text_size(px(size))
                    .line_height(relative(line_height))
                    .text_color(transparent_black())
                    .map(|mut d| {
                        d.text_style().strikethrough = Some(StrikethroughStyle {
                            thickness: px(1.),
                            color: Some(color),
                        });
                        d
                    })
                    .child(content),
            ),
    )
}

/// 두 색 사이 — 글자가 흐려지는 채움 비율로
pub fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let t = t.clamp(0., 1.);
    Hsla {
        h: a.h + (b.h - a.h) * t,
        s: a.s + (b.s - a.s) * t,
        l: a.l + (b.l - a.l) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

#[cfg(test)]
mod tests {
    // super::* 는 gpui_kit 의 test 매크로까지 끌어와 #[test] 를 가린다
    use super::{CheckMotion, DURATION};

    #[test]
    fn checking_fills_pops_then_draws_the_check_then_the_strike() {
        let early = CheckMotion::at(0.05, true);
        assert!(
            early.fill > 0. && early.check == 0. && early.strike == 0.,
            "{early:?}"
        );
        assert!(early.pop < 1., "눌린 데서 시작해 튄다");
        let mid = CheckMotion::at(0.2, true);
        assert!(mid.check > 0. && mid.strike < mid.check, "{mid:?}");
        let end = CheckMotion::at(DURATION, true);
        assert!(
            (end.fill - 1.).abs() < 0.02
                && (end.check - 1.).abs() < 0.02
                && (end.strike - 1.).abs() < 0.02
        );
        assert!((end.pop - 1.).abs() < 0.02, "가라앉는다");
    }

    #[test]
    fn unchecking_runs_everything_back_at_once() {
        let m = CheckMotion::at(0.05, false);
        assert!(m.check < 1. && m.strike < 1. && m.fill < 1., "{m:?}");
        let end = CheckMotion::at(DURATION, false);
        assert!(end.fill < 0.02 && end.check < 0.02 && end.strike < 0.02);
    }
}
