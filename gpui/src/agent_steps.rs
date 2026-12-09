// 에이전트 단계 — AI 응답을 기다리는 동안 지금 몇 번째 단계에서 무엇을 하는지 보여 준다(.claude/DESIGN.md §8.19).
// Kokonut UI 의 AI Loading(Agent steps, MIT)을 GPUI 로 옮겼다: 기다리는 단계는 점, 도는 단계는 초록 원호(0.8초에 한 바퀴)와
// 글자 위를 지나가는 밝기 물결(1.6초, 글자마다 0.05초 늦게), 끝난 단계는 초록 체크가 스스로 그어진다(0.3초). 단계 사이
// 레일은 끝날 때 초록으로 차오르고(0.5초), 도는 단계의 기록은 최근 3줄이 아래에서 올라온다. 머리에는 지금 단계와 지난 시간.
// 시간과 이징(cubic-bezier(0.23, 1, 0.32, 1))은 원본 그대로다. 단계가 언제 바뀌었는지는 이 모듈이 기억한다(UI 스레드 하나).
//
//   agent_steps("ai-modal-steps", &steps, Some(run.started_at), k, reduce)

use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::PI;
use std::time::Instant;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::day_card::Tag;
use crate::theme::{TabularNums, Tokens};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Pending,
    Running,
    Done,
    Error,
}

#[derive(Clone, Debug)]
pub struct Step {
    pub label: String,
    pub status: Status,
    /// 이 단계의 기록 — 도는 동안 최근 3줄이 보인다
    pub detail: Vec<String>,
}

impl Step {
    pub fn new(label: String, status: Status) -> Self {
        Step {
            label,
            status,
            detail: Vec::new(),
        }
    }
}

const ICON_FADE: f32 = 0.18;
const CHECK_DRAW: f32 = 0.3;
const CHECK_DELAY: f32 = 0.05;
const RAIL_FILL: f32 = 0.5;
const SPIN: f32 = 0.8;
const WAVE: f32 = 1.6;
const WAVE_STEP: f32 = 0.05;
const LINE_FADE: f32 = 0.2;
const LINE_H: f32 = 24.;
const VISIBLE_LINES: usize = 3;

/// cubic-bezier(0.23, 1, 0.32, 1) — 원본 EASE_OUT. x 로 t 를 찾고(뉴턴) y 를 돌려준다
pub fn ease_out(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    let (x1, y1, x2, y2) = (0.23f32, 1f32, 0.32f32, 1f32);
    let bez = |t: f32, a: f32, b: f32| {
        3. * (1. - t).powi(2) * t * a + 3. * (1. - t) * t * t * b + t * t * t
    };
    let mut t = x;
    for _ in 0..8 {
        let dx =
            3. * (1. - t).powi(2) * x1 + 6. * (1. - t) * t * (x2 - x1) + 3. * t * t * (1. - x2);
        if dx.abs() < 1e-5 {
            break;
        }
        t = (t - (bez(t, x1, x2) - x) / dx).clamp(0., 1.);
    }
    bez(t, y1, y2)
}

/// 단계 하나가 지금 상태가 된 때와 처음 돈 때, 기록 줄이 나타난 때 — (자리 id, 단계 번호) 마다
#[derive(Clone)]
struct Clock {
    status: Status,
    since: Instant,
    ran_at: Option<Instant>,
    took: Option<f32>,
    lines: Vec<Instant>,
    seen: Instant,
}

thread_local! {
    static CLOCKS: RefCell<HashMap<(&'static str, usize), Clock>> = RefCell::default();
    static FIRST: RefCell<HashMap<&'static str, (Instant, Instant)>> = RefCell::default();
}

/// 상태가 바뀐 순간을 적고, 지금 시계를 돌려준다. 오래 안 보인 자리는 지운다(다음 실행은 처음부터)
fn clock(id: &'static str, i: usize, step: &Step, now: Instant) -> Clock {
    CLOCKS.with(|c| {
        let mut c = c.borrow_mut();
        c.retain(|_, v| now.duration_since(v.seen).as_secs_f32() < 2.);
        let e = c.entry((id, i)).or_insert_with(|| Clock {
            status: step.status,
            // 처음부터 끝난 단계는 그리는 모션 없이 끝난 모양으로
            since: now - std::time::Duration::from_secs(5),
            ran_at: (step.status == Status::Running).then_some(now),
            took: None,
            lines: Vec::new(),
            seen: now,
        });
        if e.status != step.status {
            if step.status == Status::Running {
                e.ran_at = Some(now);
                e.took = None;
            }
            if matches!(step.status, Status::Done | Status::Error) {
                e.took = e.ran_at.map(|r| now.duration_since(r).as_secs_f32());
            }
            if step.status == Status::Pending {
                e.ran_at = None;
                e.took = None;
            }
            e.status = step.status;
            e.since = now;
        }
        while e.lines.len() < step.detail.len() {
            e.lines.push(now);
        }
        e.lines.truncate(step.detail.len());
        e.seen = now;
        e.clone()
    })
}

/// 지난 시간의 기준 — 주어지지 않으면 이 자리가 처음 그려진 때
fn first_seen(id: &'static str, now: Instant) -> Instant {
    FIRST.with(|f| {
        let mut f = f.borrow_mut();
        f.retain(|_, (_, seen)| now.duration_since(*seen).as_secs_f32() < 2.);
        let e = f.entry(id).or_insert((now, now));
        e.1 = now;
        e.0
    })
}

pub(crate) fn duration(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else {
        format!("{}m {:02}s", secs / 60, secs % 60)
    }
}

fn step_time(secs: f32) -> String {
    if secs < 10. {
        format!("{secs:.1}s")
    } else {
        format!("{}s", secs.round() as u64)
    }
}

fn arc(center: Point<Pixels>, r: f32, from: f32, to: f32, width: f32) -> Option<Path<Pixels>> {
    let at = |a: f32| point(center.x + px(r * a.cos()), center.y + px(r * a.sin()));
    let mut b = PathBuilder::stroke(px(width));
    b.move_to(at(from));
    let steps = ((to - from) / (PI / 2.)).ceil().max(1.) as usize;
    for s in 1..=steps {
        let a = from + (to - from) * s as f32 / steps as f32;
        b.arc_to(point(px(r), px(r)), px(0.), false, true, at(a));
    }
    b.build().ok()
}

/// 폴리라인의 앞 t 만큼(체크가 짧은 획부터 그어진다)
fn partial(
    points: &[(f32, f32)],
    origin: Point<Pixels>,
    scale: f32,
    t: f32,
    width: f32,
) -> Option<Path<Pixels>> {
    let len: Vec<f32> = points
        .windows(2)
        .map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt())
        .collect();
    let mut left = len.iter().sum::<f32>() * t.clamp(0., 1.);
    if left <= 0.01 {
        return None;
    }
    let at = |(x, y): (f32, f32)| point(origin.x + px(x * scale), origin.y + px(y * scale));
    let mut b = PathBuilder::stroke(px(width));
    b.move_to(at(points[0]));
    for (i, l) in len.iter().enumerate() {
        let (a, z) = (points[i], points[i + 1]);
        let f = (left / l).min(1.);
        b.line_to(at((a.0 + (z.0 - a.0) * f, a.1 + (z.1 - a.1) * f)));
        left -= l;
        if left <= 0. {
            break;
        }
    }
    b.build().ok()
}

/// 단계 표식(16px) — 상태가 바뀌면 0.18초에 걸쳐 새 표식이 떠오른다
fn icon(status: Status, since: f32, k: &Tokens, reduce: bool) -> impl IntoElement {
    let (track, green, danger, dot) = (k.border, k.success, k.danger, k.text_3);
    let fade = if reduce {
        1.
    } else {
        ease_out(since / ICON_FADE)
    };
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let c = b.center();
            let s = f32::from(b.size.width) / 16.;
            let o = b.origin;
            match status {
                Status::Pending => {
                    let r = 3.;
                    window.paint_quad(
                        fill(
                            Bounds::new(
                                point(c.x - px(r), c.y - px(r)),
                                size(px(2. * r), px(2. * r)),
                            ),
                            dot.opacity(0.55 * fade),
                        )
                        .corner_radii(px(r)),
                    );
                }
                Status::Running => {
                    let turn = if reduce {
                        0.
                    } else {
                        let ms = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis())
                            .unwrap_or(0);
                        (ms % (SPIN * 1000.) as u128) as f32 / (SPIN * 1000.) * 2. * PI
                    };
                    let r = 6.25 * 14. / 16. * s;
                    if let Some(p) = arc(c, r, 0., 2. * PI, 1.5) {
                        window.paint_path(p, track.opacity(fade));
                    }
                    if let Some(p) = arc(c, r, -PI / 2. + turn, turn, 1.5) {
                        window.paint_path(p, green.opacity(fade));
                    }
                }
                Status::Done => {
                    let t = if reduce {
                        1.
                    } else {
                        ease_out((since - CHECK_DELAY) / CHECK_DRAW)
                    };
                    // 16 칸 viewBox 의 14px 아이콘
                    let k14 = 14. / 16. * s;
                    let origin = o + point(px(s), px(s));
                    if let Some(p) = partial(
                        &[(3.5, 8.5), (6.5, 11.5), (12.5, 4.5)],
                        origin,
                        k14,
                        t,
                        1.75,
                    ) {
                        window.paint_path(p, green.opacity(fade));
                    }
                }
                Status::Error => {
                    let k14 = 14. / 16. * s;
                    let origin = o + point(px(s), px(s));
                    for seg in [[(4.5, 4.5), (11.5, 11.5)], [(11.5, 4.5), (4.5, 11.5)]] {
                        if let Some(p) = partial(&seg, origin, k14, 1., 1.75) {
                            window.paint_path(p, danger.opacity(fade));
                        }
                    }
                }
            }
        },
    )
    .size(px(16.))
    .flex_none()
}

/// 도는 단계의 글자 — 밝기 물결이 글자를 따라 지나간다(ease-in-out 왕복, 가운데서 0.3)
pub fn wave(label: &str, t: f32, color: Hsla, reduce: bool) -> Div {
    div()
        .flex()
        .flex_nowrap()
        .children(label.chars().enumerate().map(|(i, ch)| {
            let op = if reduce {
                1.
            } else {
                let x = ((t - i as f32 * WAVE_STEP) / WAVE).rem_euclid(1.);
                // 0 → 0.5 에서 0.3 까지 내려갔다 → 1 로(대칭 ease-in-out)
                let tri = 1. - (2. * x - 1.).abs();
                let e = tri * tri * (3. - 2. * tri);
                1. - 0.7 * e
            };
            div().text_color(color.opacity(op)).child(if ch == ' ' {
                "\u{a0}".to_string()
            } else {
                ch.to_string()
            })
        }))
}

pub fn agent_steps(
    id: &'static str,
    steps: &[Step],
    started_ms: Option<i64>,
    k: &Tokens,
    reduce: bool,
) -> Div {
    let now = Instant::now();
    let clocks: Vec<Clock> = steps
        .iter()
        .enumerate()
        .map(|(i, s)| clock(id, i, s, now))
        .collect();
    let running = steps.iter().position(|s| s.status == Status::Running);
    let failed = steps.iter().find(|s| s.status == Status::Error);
    let all_done = !steps.is_empty() && steps.iter().all(|s| s.status == Status::Done);
    let secs = match started_ms {
        Some(ms) => ((chrono::Local::now().timestamp_millis() - ms).max(0) / 1000) as u64,
        None => now.duration_since(first_seen(id, now)).as_secs(),
    };
    let title = match (failed, running) {
        (Some(f), _) => f.label.clone(),
        (_, Some(i)) => steps[i].label.clone(),
        _ if all_done => steps.last().map(|s| s.label.clone()).unwrap_or_default(),
        _ => String::new(),
    };
    let wave_t = now.duration_since(first_seen(id, now)).as_secs_f32();
    // 도는 것이 있거나 막 바뀐 것이 있으면 다음 프레임을 부른다
    let moving = !reduce
        && (running.is_some()
            || clocks
                .iter()
                .any(|c| now.duration_since(c.since).as_secs_f32() < RAIL_FILL + 0.1));

    let header = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .py(px(4.))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(k.text_2)
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(title),
        )
        .when(running.is_some(), |d| {
            d.child(
                div()
                    .flex_none()
                    .text_color(k.text_3)
                    .tabular_nums()
                    .child(duration(secs)),
            )
        });

    let n = steps.len();
    let rows = steps
        .iter()
        .zip(clocks.iter())
        .enumerate()
        .map(|(i, (step, c))| {
            let since = now.duration_since(c.since).as_secs_f32();
            let label_color = match step.status {
                Status::Pending => k.text_3,
                Status::Running => k.text,
                Status::Done => k.text_2,
                Status::Error => k.danger,
            };
            let rail = (i + 1 < n).then(|| {
                let fill = match step.status {
                    Status::Done if reduce => 1.,
                    Status::Done => ease_out(since / RAIL_FILL),
                    _ => 0.,
                };
                div()
                    .absolute()
                    .top(px(34.))
                    .bottom(px(-10.))
                    .left(px(7.5))
                    .w(px(1.))
                    .overflow_hidden()
                    .bg(k.border)
                    .child(div().w_full().h(relative(fill)).bg(k.success.opacity(0.6)))
            });
            let label = if step.status == Status::Running {
                wave(&step.label, wave_t, label_color, reduce).into_any_element()
            } else {
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(label_color)
                    .child(step.label.clone())
                    .into_any_element()
            };
            let time = c
                .took
                .filter(|_| matches!(step.status, Status::Done | Status::Error));
            let log = (step.status == Status::Running && !step.detail.is_empty()).then(|| {
                let shown = step.detail.len().min(VISIBLE_LINES);
                let first = step.detail.len() - shown;
                div()
                    .mt(px(4.))
                    .flex()
                    .flex_col()
                    .font_family(crate::markdown::MONO)
                    .text_size(px(12.))
                    .children((first..step.detail.len()).map(|j| {
                        let age = now.duration_since(c.lines[j]).as_secs_f32();
                        let appear = if reduce {
                            1.
                        } else {
                            ease_out(age / LINE_FADE)
                        };
                        // 원본의 위쪽 흐림 마스크 — 맨 윗줄은 옅게
                        let mask = if shown >= VISIBLE_LINES && j == first {
                            0.4
                        } else {
                            1.
                        };
                        div()
                            .h(px(LINE_H))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .opacity(appear * mask)
                            .child(
                                div()
                                    .w(px(16.))
                                    .flex_none()
                                    .flex()
                                    .justify_end()
                                    .text_color(k.text_3.opacity(0.7))
                                    .child((j + 1).to_string()),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_color(k.text_3)
                                    .child(step.detail[j].clone()),
                            )
                    }))
            });
            div()
                .relative()
                .flex()
                .gap(px(12.))
                .pt(px(14.))
                .children(rail)
                .child(icon(step.status, since, k, reduce))
                .child(
                    div()
                        .mt(px(-2.))
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .flex()
                                .items_baseline()
                                .gap(px(8.))
                                .text_size(px(14.))
                                .child(div().min_w_0().flex_1().child(label))
                                .when_some(time, |d, t| {
                                    d.child(
                                        div()
                                            .flex_none()
                                            .text_size(px(12.))
                                            .text_color(k.text_3)
                                            .tabular_nums()
                                            .child(step_time(t)),
                                    )
                                }),
                        )
                        .children(log),
                )
        });

    div()
        .tag(id)
        .w_full()
        .max_w(px(384.))
        .flex()
        .flex_col()
        .child(header)
        .children(rows)
        .when(moving, |d| {
            d.child(
                canvas(
                    |_, _, _| {},
                    |_, _, window, _| window.request_animation_frame(),
                )
                .absolute()
                .size_0(),
            )
        })
}

#[cfg(test)]
mod tests {
    // super::* 는 gpui_kit 의 test 매크로까지 끌어와 #[test] 를 가린다
    use super::{duration, ease_out, step_time};

    #[test]
    fn the_ease_matches_the_original_curve_ends_and_rises_fast() {
        assert!(ease_out(0.).abs() < 1e-4 && (ease_out(1.) - 1.).abs() < 1e-4);
        assert!(ease_out(0.2) > 0.6, "앞이 빠르다 {}", ease_out(0.2));
        assert!(ease_out(0.5) < ease_out(0.6));
    }

    #[test]
    fn times_read_like_the_original() {
        assert_eq!(duration(42), "42s");
        assert_eq!(duration(125), "2m 05s");
        assert_eq!(step_time(1.24), "1.2s");
        assert_eq!(step_time(12.6), "13s");
    }
}
