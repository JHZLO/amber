// 먼지로 지우기(Dust delete) — designbookmark Dust delete(.claude/DESIGN.md §8.8). 지운 줄을 2px 알갱이로 바꿔
// 오른쪽부터 날려 보낸다: 알갱이마다 시작이 글자 오른쪽 끝에서 멀수록 늦고(0.3 + 무작위 0.1), 왼쪽 위로 불려 가며
// 조금 떨어지고(아래로 60px/s²) 0.7초에 사라진다. 원본(0.56 + 0.16, 1.15초)은 2초 가까이 끌려 렉처럼 보여 줄였다.
// 되돌리기는 우리 앱에 없어(지우기는 확인 창을 거친다) 날아가기만 옮겼다.
//
// GPUI 는 그려진 화면을 다시 읽을 수 없다 — 그래서 체크 칸 테와 글자(바탕이 칠해진 카드면 바탕도)를 resvg 로 따로
// 구워 알갱이 색을 얻는다. 바탕 없는 할 일 줄에 바탕을 구우면 없던 판이 생겨 아래 줄을 덮고, 알갱이 수도 열 배가 된다.
//
//   dust::burst(Strip { rect, text, .. });   // 지우기 직전
//   root.child(dust::overlay())             // 맨 위에 한 번

use std::cell::RefCell;
use std::time::Instant;

use gpui_kit::*;
use resvg::tiny_skia;

const LIFE: f32 = 0.7;
const SPREAD: f32 = 0.3;
const JITTER: f32 = 0.1;
const GRAIN: f32 = 2.;

/// 구울 줄 — 창 좌표의 자리와 그 안의 모양
pub struct Strip {
    pub rect: Bounds<Pixels>,
    /// 칠해진 바탕(서랍 카드) — 바탕 없는 줄은 None
    pub bg: Option<Hsla>,
    pub radius: f32,
    /// 체크 칸 테 — (줄 안 가운데 x, y, 색)
    pub ring: Option<(f32, f32, Hsla)>,
    pub text: String,
    /// 글자 왼쪽, 첫 줄 기준선(줄 안 좌표), 크기, 색
    pub text_at: (f32, f32),
    pub size: f32,
    pub color: Hsla,
}

struct Grain {
    home: Point<f32>,
    color: Hsla,
    delay: f32,
    v: Point<f32>,
}

struct Burst {
    origin: Point<Pixels>,
    grains: Vec<Grain>,
    at: Instant,
}

thread_local! {
    static BURSTS: RefCell<Vec<Burst>> = RefCell::default();
}

/// 0..1 — 알갱이마다 같은 값(그릴 때마다 흔들리지 않게)
fn rnd(i: u32, salt: u32) -> f32 {
    let mut x = i.wrapping_mul(2_654_435_761) ^ salt.wrapping_mul(40_503);
    x ^= x >> 15;
    x = x.wrapping_mul(2_246_822_519);
    x ^= x >> 13;
    (x & 0xffff) as f32 / 65_535.
}

fn hex(c: Hsla) -> String {
    let c = Rgba::from(c);
    let b = |v: f32| (v * 255.).round() as u8;
    format!("#{:02x}{:02x}{:02x}", b(c.r), b(c.g), b(c.b))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// 줄을 굽고 알갱이로 나눈다 — 움직임 줄이기면 아무것도 하지 않는다(줄은 그냥 사라진다)
pub fn burst(s: Strip, reduce: bool) {
    if reduce {
        return;
    }
    let (w, h) = (f32::from(s.rect.size.width), f32::from(s.rect.size.height));
    if w < 1. || h < 1. {
        return;
    }
    let ring = s.ring.map_or(String::new(), |(cx, cy, c)| {
        format!(
            "<circle cx=\"{cx}\" cy=\"{cy}\" r=\"9.25\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.5\"/>",
            hex(c)
        )
    });
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\
         {bg}{ring}\
         <text x=\"{x}\" y=\"{y}\" font-family=\"Apple SD Gothic Neo\" font-size=\"{size}\" fill=\"{fg}\">{text}</text></svg>",
        bg = s.bg.map_or(String::new(), |bg| format!(
            "<rect width=\"{w}\" height=\"{h}\" rx=\"{}\" fill=\"{}\" fill-opacity=\"{}\"/>",
            s.radius,
            hex(bg),
            bg.a
        )),
        x = s.text_at.0,
        y = s.text_at.1,
        size = s.size,
        fg = hex(s.color),
        text = escape(&s.text),
    );
    let Ok(tree) = crate::figure::parse(&svg, "#000000") else {
        return;
    };
    let Some(mut pixmap) = tiny_skia::Pixmap::new(w.ceil() as u32, h.ceil() as u32) else {
        return;
    };
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    let mid = h / 2.;
    let mut grains = Vec::new();
    let mut y = 0.;
    while y < h {
        let mut x = 0.;
        while x < w {
            if let Some(p) = pixmap.pixel(x as u32, y as u32)
                && p.alpha() > 24
            {
                let c = p.demultiply();
                let i = grains.len() as u32;
                grains.push(Grain {
                    home: point(x, y),
                    color: Hsla::from(Rgba {
                        r: c.red() as f32 / 255.,
                        g: c.green() as f32 / 255.,
                        b: c.blue() as f32 / 255.,
                        a: c.alpha() as f32 / 255.,
                    }),
                    delay: rnd(i, 1) * JITTER + (y - mid).abs() * 0.0012,
                    v: point(-(50. + rnd(i, 2) * 150.), -(25. + rnd(i, 3) * 75.)),
                });
            }
            x += GRAIN;
        }
        y += GRAIN;
    }
    // 줄 폭이 아니라 알갱이가 있는 폭으로 잰다 — 줄의 빈 오른쪽을 기다리느라 글자 전체가 0.3초 멈춰 있었다
    let right = grains.iter().map(|g| g.home.x).fold(0., f32::max);
    let left = grains.iter().map(|g| g.home.x).fold(right, f32::min);
    let span = (right - left).max(1.);
    for g in &mut grains {
        g.delay += (right - g.home.x) / span * SPREAD;
    }
    BURSTS.with(|b| {
        b.borrow_mut().push(Burst {
            origin: s.rect.origin,
            grains,
            at: Instant::now(),
        })
    });
}

/// 화면 맨 위의 빈 캔버스 — 날리는 알갱이를 그린다
pub fn overlay() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, _, window, _| {
            let alive = BURSTS.with(|b| {
                let mut b = b.borrow_mut();
                b.retain(|burst| burst.at.elapsed().as_secs_f32() < SPREAD + JITTER + 0.1 + LIFE);
                for burst in b.iter() {
                    let t = burst.at.elapsed().as_secs_f32();
                    for (i, g) in burst.grains.iter().enumerate() {
                        let age = t - g.delay;
                        let (p, a) = if age <= 0. {
                            (g.home, 1.)
                        } else {
                            let wobble = (age * 4. + i as f32).sin() * 10. * age;
                            (
                                point(
                                    g.home.x + g.v.x * age + wobble,
                                    g.home.y + g.v.y * age + 60. * age * age,
                                ),
                                1. - age / LIFE,
                            )
                        };
                        if a <= 0. {
                            continue;
                        }
                        let at = burst.origin + point(px(p.x), px(p.y));
                        window.paint_quad(fill(
                            Bounds::new(at, size(px(GRAIN), px(GRAIN))),
                            g.color.opacity(a),
                        ));
                    }
                }
                !b.is_empty()
            });
            if alive {
                window.request_animation_frame();
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
