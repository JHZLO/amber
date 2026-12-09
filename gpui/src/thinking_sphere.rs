// 생각하는 구 — AI 응답을 기다리는 큰 자리의 대기 표시(.claude/DESIGN.md §8.20). designbookmark 의 Thinking sphere 를
// GPUI 로 옮겼다: 피보나치 구 위의 점들이 겹친 사인 잡음으로 숨 쉬며 돌고, 피사계 심도로 앞 점은 또렷하게, 뒤 점은
// 크고 흐리고 어둡게 그린다. 마우스를 올리면 그쪽으로 기울고 가까운 점이 비켜나며, 끌면 관성을 갖고 돈다.
// 스프링(강성, 감쇠)과 회전, 잡음 값은 원본 그대로다. 원본의 'Ready.' 글자 모으기는 쓰지 않는다 — 답이 오면 결과가 바로
// 자리를 차지한다(기다리는 시간을 늘리지 않는다). 색은 글자색 토큰, 움직임 줄이기면 한 장면에 멈춘다.
//
//   thinking_sphere("ai-modal-sphere", k, reduce)   // id 마다 회전, 기울기 상태가 프레임을 넘어 이어진다

use std::time::Instant;

use gpui_kit::*;

use crate::theme::Tokens;

/// 그리는 자리 — 구 반지름은 원본 공식(min(92, W*.24, H*.26))으로 여기서 나온다
pub const WIDTH: f32 = 240.;
pub const HEIGHT: f32 = 200.;
/// 원본은 반지름 92 에 점 1,600 개 — 작게 그려도 같은 촘촘함이 되게 넓이에 비례해 줄인다
const DOTS_AT_92: f32 = 1600.;
/// 원근(초점 거리), 끌기 감도
const FOCAL: f32 = 520.;
const DRAG_YAW: f32 = 0.011;
const DRAG_PITCH: f32 = 0.006;
/// 가만히 둘 때의 회전 속도(rad/s)와 기울기
const IDLE_YAW: f32 = 0.38;
const IDLE_PITCH: f32 = 0.32;
/// 마우스가 점을 밀어내는 반경
const PUSH_R: f32 = 64.;

/// 강성 k, 감쇠 c 의 스프링 — 원본 st() 와 같은 반암시적 오일러
struct Spring {
    x: f32,
    v: f32,
    t: f32,
    k: f32,
    c: f32,
}

impl Spring {
    fn new(x: f32, k: f32, c: f32) -> Self {
        Spring {
            x,
            v: 0.,
            t: x,
            k,
            c,
        }
    }
    fn step(&mut self, dt: f32) {
        self.v += (-self.k * (self.x - self.t) - self.c * self.v) * dt;
        self.x += self.v * dt;
    }
}

struct Drag {
    last: Point<f32>,
    start: Point<f32>,
    at: f32,
    moved: bool,
    vx: f32,
}

pub struct SphereState {
    pts: Vec<[f32; 3]>,
    last: Option<Instant>,
    t: f32,
    yaw: f32,
    yaw_v: f32,
    pitch: Spring,
    hx: Spring,
    hy: Spring,
    hov: Spring,
    hover: bool,
    mouse: Point<f32>,
    drag: Option<Drag>,
}

/// 그릴 점 하나 — 창 좌표, 지름, 알파, 흐림(0 또렷 ~ 1 흐림)
struct Dot {
    x: f32,
    y: f32,
    size: f32,
    alpha: f32,
    soft: f32,
}

/// 구 위에 고르게 — 황금각 나선
fn fibonacci(n: usize) -> Vec<[f32; 3]> {
    let ga = std::f32::consts::PI * (3. - 5f32.sqrt());
    (0..n)
        .map(|i| {
            let y = 1. - (i as f32 / (n - 1).max(1) as f32) * 2.;
            let r = (1. - y * y).max(0.).sqrt();
            let th = ga * i as f32;
            [th.cos() * r, y, th.sin() * r]
        })
        .collect()
}

impl SphereState {
    fn new() -> Self {
        SphereState {
            pts: Vec::new(),
            last: None,
            t: 0.,
            yaw: 0.,
            yaw_v: IDLE_YAW,
            pitch: Spring::new(IDLE_PITCH, 90., 14.),
            hx: Spring::new(0., 120., 16.),
            hy: Spring::new(0., 120., 16.),
            hov: Spring::new(0., 200., 26.),
            hover: false,
            mouse: point(0., 0.),
            drag: None,
        }
    }

    /// 한 프레임 — 시간을 넘기고 점들을 투영한다. b 는 창 좌표의 자리
    fn frame(&mut self, b: Bounds<Pixels>, reduce: bool) -> Vec<Dot> {
        let now = Instant::now();
        let dt = if reduce {
            0.
        } else {
            self.last
                .map(|l| (now - l).as_secs_f32())
                .unwrap_or(0.)
                .min(0.05)
        };
        self.last = Some(now);
        self.t += dt;
        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
        let r0 = 92f32.min(w * 0.24).min(h * 0.26).max(8.);
        let n = (DOTS_AT_92 * (r0 / 92.).powi(2)).clamp(300., DOTS_AT_92) as usize;
        if self.pts.len() != n {
            self.pts = fibonacci(n);
        }

        if self.drag.is_none() {
            self.yaw_v += (IDLE_YAW - self.yaw_v) * (1. - (-dt * 1.4).exp());
            self.pitch.t += (IDLE_PITCH - self.pitch.t) * (1. - (-dt * 0.8).exp());
        }
        self.yaw += self.yaw_v * dt;
        let (cx, cy) = (w / 2., h / 2.);
        self.hov.t = if self.hover && self.drag.is_none() {
            1.
        } else {
            0.
        };
        self.hx.t = if self.hover {
            ((self.mouse.x - cx) / w).clamp(-0.5, 0.5)
        } else {
            0.
        };
        self.hy.t = if self.hover {
            ((self.mouse.y - cy) / h).clamp(-0.5, 0.5)
        } else {
            0.
        };
        for s in [&mut self.hov, &mut self.hx, &mut self.hy, &mut self.pitch] {
            s.step(dt);
        }

        let ry = self.yaw + self.hx.x * 0.5;
        let rx = self.pitch.x + self.hy.x * 0.4;
        let (cyw, syw, cxp, sxp) = (ry.cos(), ry.sin(), rx.cos(), rx.sin());
        let tt = if reduce { 0. } else { self.t };
        let breath = if reduce {
            0.
        } else {
            0.025 * (self.t * 1.7).sin()
        };
        let zf = r0 * 0.75;
        let (ox, oy) = (f32::from(b.origin.x), f32::from(b.origin.y));
        let hov = self.hov.x;
        let (mx, my) = (self.mouse.x, self.mouse.y);
        self.pts
            .iter()
            .map(|&[px_, py_, pz_]| {
                let nz = 0.1
                    * (px_ * 2.3 + tt * 0.9).sin()
                    * (py_ * 2.9 - tt * 0.7 + 1.3).sin()
                    * (pz_ * 2.1 + tt * 1.1 + 0.5).sin()
                    + 0.018 * (px_ * 5.1 - tt * 1.3 + py_ * 3.7).sin();
                let r = r0 * (1. + nz + breath);
                let x = (px_ * cyw - pz_ * syw) * r;
                let z = (px_ * syw + pz_ * cyw) * r;
                let y = py_ * r;
                let (y, z) = (y * cxp - z * sxp, y * sxp + z * cxp);
                let sc = FOCAL / (FOCAL - z);
                let (mut sx, mut sy) = (cx + x * sc, cy + y * sc);
                let front = ((z / r0 + 1.) / 2.).clamp(0., 1.);
                if hov > 0.01 {
                    let (dx, dy) = (sx - mx, sy - my);
                    let d = (dx * dx + dy * dy).sqrt() + 0.001;
                    if d < PUSH_R {
                        let f = (1. - d / PUSH_R).powi(2) * 18. * hov * (0.3 + 0.7 * front);
                        sx += dx / d * f;
                        sy += dy / d * f;
                    }
                }
                let blur = ((z - zf).abs() / (r0 * 1.5)).clamp(0., 1.);
                Dot {
                    x: ox + sx,
                    y: oy + sy,
                    size: (1.35 + 0.7 * front) * sc + blur * blur * 6.5,
                    alpha: ((0.16 + 0.84 * front) * (1. - blur * 0.45) / (1. + blur * blur * 2.2))
                        .clamp(0., 1.),
                    soft: blur,
                }
            })
            .collect()
    }

    fn local(b: &Bounds<Pixels>, p: Point<Pixels>) -> Point<f32> {
        point(f32::from(p.x - b.origin.x), f32::from(p.y - b.origin.y))
    }
}

/// 점 하나 — 흐린 점은 두 겹(바깥 옅게, 안쪽 진하게)으로 가장자리를 풀어 피사계 심도를 흉내 낸다
fn paint_dot(d: &Dot, ink: Hsla, window: &mut Window) {
    let disc = |dia: f32, alpha: f32, window: &mut Window| {
        let half = dia / 2.;
        window.paint_quad(
            fill(
                Bounds::new(
                    point(px(d.x - half), px(d.y - half)),
                    size(px(dia), px(dia)),
                ),
                ink.opacity(alpha),
            )
            .corner_radii(px(half)),
        );
    };
    let edge = (d.soft * 0.85).max(1.8 / d.size).min(1.);
    if edge < 0.35 {
        disc(d.size, d.alpha, window);
    } else {
        let outer = d.alpha * 0.4;
        disc(d.size, outer, window);
        disc(
            d.size * (1. - edge * 0.55),
            ((d.alpha - outer) / (1. - outer)).clamp(0., 1.),
            window,
        );
    }
}

pub fn thinking_sphere(id: impl Into<ElementId>, k: &Tokens, reduce: bool) -> impl IntoElement {
    let id: ElementId = id.into();
    let ink = k.text;
    canvas(
        move |_, window, cx| window.use_keyed_state(id, cx, |_, _| SphereState::new()),
        move |b, st, window, cx| {
            // 기울이기, 밀어내기, 끌어 돌리기 — 원본과 같은 감도
            let hover_st = st.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let p = SphereState::local(&b, e.position);
                hover_st.update(cx, |s, _| {
                    s.hover = b.contains(&e.position);
                    s.mouse = p;
                    if let Some(d) = s.drag.as_mut() {
                        let (dx, dy) = (p.x - d.last.x, p.y - d.last.y);
                        let dt = (s.t - d.at).max(1. / 240.);
                        if (p.x - d.start.x).hypot(p.y - d.start.y) > 6. {
                            d.moved = true;
                        }
                        if d.moved {
                            s.yaw += dx * DRAG_YAW;
                            d.vx += (dx * DRAG_YAW / dt - d.vx) * 0.5;
                            s.yaw_v = d.vx;
                            s.pitch.t = (s.pitch.t + dy * DRAG_PITCH).clamp(-0.6, 1.1);
                        }
                        d.last = p;
                        d.at = s.t;
                    }
                });
                window.refresh();
            });
            let down_st = st.clone();
            window.on_mouse_event(move |e: &MouseDownEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble || !b.contains(&e.position) {
                    return;
                }
                let p = SphereState::local(&b, e.position);
                down_st.update(cx, |s, _| {
                    s.drag = Some(Drag {
                        last: p,
                        start: p,
                        at: s.t,
                        moved: false,
                        vx: 0.,
                    });
                });
            });
            let up_st = st.clone();
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                up_st.update(cx, |s, _| {
                    if s.drag.take().is_some_and(|d| d.moved) {
                        s.pitch.t = s.pitch.t.clamp(-0.2, 0.8);
                    }
                });
            });

            let dots = st.update(cx, |s, _| s.frame(b, reduce));
            for d in &dots {
                paint_dot(d, ink, window);
            }
            if !reduce {
                window.request_animation_frame();
            }
        },
    )
    .w(px(WIDTH))
    .h(px(HEIGHT))
    .flex_none()
}

#[cfg(test)]
mod tests {
    // super::* 는 gpui_kit 의 test 매크로까지 끌어와 #[test] 를 가린다
    use super::{SphereState, fibonacci};
    use gpui_kit::{Bounds, point, px, size};

    #[test]
    fn dots_sit_on_the_unit_sphere() {
        let pts = fibonacci(500);
        assert_eq!(pts.len(), 500);
        assert!(
            pts.iter()
                .all(|[x, y, z]| ((x * x + y * y + z * z) - 1.).abs() < 1e-4)
        );
        assert!(
            (pts[0][1] - 1.).abs() < 1e-6 && (pts[499][1] + 1.).abs() < 1e-6,
            "극에서 극까지"
        );
    }

    #[test]
    fn a_frame_fills_the_box_with_density_matching_the_original() {
        let mut s = SphereState::new();
        let b = Bounds::new(point(px(10.), px(20.)), size(px(240.), px(200.)));
        let dots = s.frame(b, true);
        // 반지름 52 → 1600 * (52/92)^2 ≈ 511
        assert!((480..=540).contains(&dots.len()), "{}", dots.len());
        assert!(
            dots.iter()
                .all(|d| d.x > 10. && d.x < 250. && d.y > 20. && d.y < 220.)
        );
        assert!(
            dots.iter()
                .all(|d| (0. ..=1.).contains(&d.alpha) && d.size > 0.)
        );
    }
}
