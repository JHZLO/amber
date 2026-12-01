// 모션 바탕 — 프레임을 넘어 이어지는 스프링과 지난 프레임에 잰 자리(.claude/DESIGN.md §9.9). designbookmark 모션을 GPUI 로
// 옮길 때마다 같은 일을 다시 짜지 않게: 키마다 스프링 하나가 실제 시간으로 목표를 따라가고(spring, edges), 요소가 그려진
// 자리를 적어 두면(measure) 다음 프레임이 읽는다(bounds). 움직이는 동안 frames(true) 가 다음 프레임을 부른다.
// 원본(motion.js)과 같은 반암시적 오일러를 1/240초로 쪼개 푼다. 상태는 UI 스레드 하나에만 있다.
//
//   let x = motion::spring("seg-cal/x", target, 300., 20., reduce);   // x.x, x.v, x.moving
//   item.relative().child(motion::measure("seg-cal", i))              // 이 프레임의 자리 재기
//   motion::bounds("seg-cal", i)                                      // 지난 프레임의 자리

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use gpui_kit::*;

const DT: f32 = 1. / 240.;
/// 한 번에 풀 시간의 상한 — 무거운 탭으로 바꾸며 한 프레임이 길어져도 실제 시간만큼 간다(0.05 로 자르니 그런 프레임마다
/// 슬로모션처럼 늦게 흘렀다). 오래 멈췄다 돌아온 것(창 숨김 등)만 끊는다
const MAX_STEP: f32 = 0.25;
/// 이만큼 안 불린 스프링, 안 그려진 자리는 지운다(다음에 처음부터)
const STALE_SECS: f32 = 3.;

struct Entry {
    x: f32,
    v: f32,
    target: f32,
    k: f32,
    c: f32,
    last: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprung {
    pub x: f32,
    pub v: f32,
    pub moving: bool,
}

thread_local! {
    static SPRINGS: RefCell<HashMap<String, Entry>> = RefCell::default();
    static BOUNDS: RefCell<HashMap<(String, usize), (Bounds<Pixels>, Instant)>> = RefCell::default();
}

fn advance(e: &mut Entry, now: Instant) {
    let dt = now.duration_since(e.last).as_secs_f32().min(MAX_STEP);
    e.last = now;
    let mut left = dt;
    while left > 0. {
        let h = left.min(DT);
        e.v += (-e.k * (e.x - e.target) - e.c * e.v) * h;
        e.x += e.v * h;
        left -= h;
    }
}

fn settled(e: &Entry) -> bool {
    (e.x - e.target).abs() < 0.05 && e.v.abs() < 0.5
}

/// 키의 스프링이 target 을 따라간다(강성 k, 감쇠 c). 처음 보는 키는 target 에서 시작한다. 움직임 줄이기면 바로 target
pub fn spring(key: &str, target: f32, k: f32, c: f32, reduce: bool) -> Sprung {
    let now = Instant::now();
    SPRINGS.with(|s| {
        let mut s = s.borrow_mut();
        s.retain(|_, e| now.duration_since(e.last).as_secs_f32() < STALE_SECS);
        let e = s.entry(key.to_string()).or_insert(Entry {
            x: target,
            v: 0.,
            target,
            k,
            c,
            last: now,
        });
        e.target = target;
        e.k = k;
        e.c = c;
        if reduce {
            e.x = target;
            e.v = 0.;
            e.last = now;
        } else {
            advance(e, now);
        }
        if settled(e) {
            e.x = target;
            e.v = 0.;
        }
        Sprung {
            x: e.x,
            v: e.v,
            moving: !settled(e),
        }
    })
}

/// spring 과 같지만 처음 보는 키는 from 에서 출발한다(열리며 펴지는 판, 새로 들어오는 줄)
pub fn spring_from(key: &str, from: f32, target: f32, k: f32, c: f32, reduce: bool) -> Sprung {
    let now = Instant::now();
    SPRINGS.with(|s| {
        s.borrow_mut().entry(key.to_string()).or_insert(Entry {
            x: from,
            v: 0.,
            target,
            k,
            c,
            last: now,
        });
    });
    spring(key, target, k, c, reduce)
}

thread_local! {
    static FLIPS: RefCell<HashMap<String, (bool, Instant)>> = RefCell::default();
}

/// on 이 마지막으로 바뀐 뒤 흐른 초 — 차례로 시작하는 스프링(0.06 + i * 0.04 초 뒤)의 시계. 처음 보면 오래전으로 친다
pub fn since(key: &str, on: bool) -> f32 {
    let now = Instant::now();
    FLIPS.with(|f| {
        let mut f = f.borrow_mut();
        match f.get_mut(key) {
            Some((was, at)) if *was != on => {
                *was = on;
                *at = now;
                0.
            }
            Some((_, at)) => now.duration_since(*at).as_secs_f32(),
            None => {
                let long_ago = now
                    .checked_sub(std::time::Duration::from_secs(60))
                    .unwrap_or(now);
                f.insert(key.to_string(), (on, long_ago));
                60.
            }
        }
    })
}

/// (강성, 감쇠)
pub type Tune = (f32, f32);

/// 두 모서리(앞 a, 뒤 b)가 따로 따라간다 — 가는 쪽 모서리는 lead(단단하게), 반대쪽은 trail(무르게). 늘어났다가 꼬리를 당긴다.
/// Tab pill 은 620/40 + 170/19, 드롭다운 올림 표시는 620/36 + 200/20, 말풍선은 620/36 + 190/19
pub fn edges(key: &str, a: f32, b: f32, lead: Tune, trail: Tune, reduce: bool) -> (Sprung, Sprung) {
    let (ka, kb) = (format!("{key}/a"), format!("{key}/b"));
    // 목표가 커지는 쪽으로 가면 b 가 앞장선다. 방향은 목표가 바뀔 때만 정하고, 가는 동안엔 그대로 둔다
    let forward = SPRINGS.with(|s| match s.borrow().get(&ka) {
        Some(e) if a != e.target => a > e.target,
        Some(e) => e.k == trail.0,
        None => true,
    });
    let (ta, tb) = if forward {
        (trail, lead)
    } else {
        (lead, trail)
    };
    (
        spring(&ka, a, ta.0, ta.1, reduce),
        spring(&kb, b, tb.0, tb.1, reduce),
    )
}

/// 키의 스프링에 속도를 준다(없으면 x 에서 만든다) — 켜고 끄기의 손잡이 늘이기처럼 목표는 그대로인데 튕길 때
pub fn kick(key: &str, x: f32, v: f32) {
    SPRINGS.with(|s| {
        let mut s = s.borrow_mut();
        let e = s.entry(key.to_string()).or_insert(Entry {
            x,
            v: 0.,
            target: x,
            k: 0.,
            c: 0.,
            last: Instant::now(),
        });
        e.v = v;
    });
}

thread_local! {
    static SEEN: RefCell<HashMap<String, Instant>> = RefCell::default();
}

/// 이 키가 방금(0.25초 넘게 안 그려지다가) 다시 나타났나 — 열 때마다 처음부터 움직이는 판(드롭다운)이 reset 할 때
pub fn fresh(key: &str) -> bool {
    let now = Instant::now();
    SEEN.with(|m| {
        let prev = m.borrow_mut().insert(key.to_string(), now);
        prev.is_none_or(|at| now.duration_since(at).as_secs_f32() > 0.25)
    })
}

/// 이 요소가 그려진 자리를 적는다 — 부모는 relative 여야 한다(덮어 깔린 빈 캔버스)
pub fn measure(key: &'static str, i: usize) -> impl IntoElement {
    canvas(
        move |b, _, _| {
            BOUNDS.with(|m| {
                m.borrow_mut()
                    .insert((key.to_string(), i), (b, Instant::now()));
            });
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// 키가 prefix 로 시작하는 스프링과 잰 자리를 지운다 — 다시 열면 처음부터 움직이게(닫았다 3초 안에 다시 연 판)
pub fn reset(prefix: &str) {
    SPRINGS.with(|s| s.borrow_mut().retain(|k, _| !k.starts_with(prefix)));
    BOUNDS.with(|m| m.borrow_mut().retain(|(k, _), _| !k.starts_with(prefix)));
}

/// 지난 프레임에 잰 자리(창 좌표)
pub fn bounds(key: &str, i: usize) -> Option<Bounds<Pixels>> {
    let now = Instant::now();
    BOUNDS.with(|m| {
        let mut m = m.borrow_mut();
        m.retain(|_, (_, at)| now.duration_since(*at).as_secs_f32() < STALE_SECS);
        m.get(&(key.to_string(), i)).map(|(b, _)| *b)
    })
}

/// 0 에서 1 로 놓아준 스프링의 t 초 뒤 값(닫힌 식) — 상태 없이 시각만으로 그리는 것(흐르는 단어마다, 늦게 시작하는 글자)
pub fn spring_at(t: f32, k: f32, c: f32) -> f32 {
    if t <= 0. {
        return 0.;
    }
    let w = k.sqrt();
    let z = c / (2. * w);
    if z < 1. {
        let wd = w * (1. - z * z).sqrt();
        1. - (-z * w * t).exp() * ((wd * t).cos() + z * w / wd * (wd * t).sin())
    } else {
        // 임계 감쇠 근처 — 넘치지 않고 다가간다
        1. - (-w * t).exp() * (1. + w * t)
    }
}

/// 움직이는 표시(알약 등)의 겉 — 칠하기 단계에서 paint 로 그린다(그림자 → 바탕 → 테 → 안쪽 그림자, CSS 와 같은 순서)
#[derive(Clone)]
pub struct Skin {
    pub bg: Background,
    pub edge: Option<Hsla>,
    pub shadows: Vec<BoxShadow>,
    pub radius: f32,
}

impl Skin {
    /// radius 가 짧은 변의 반보다 크면 반으로 — 알약(999)을 그대로 줄 수 있다
    pub fn paint(&self, rect: Bounds<Pixels>, window: &mut Window) {
        let half = f32::from(rect.size.width.min(rect.size.height)) / 2.;
        let r = Corners::all(px(self.radius.min(half)));
        window.paint_drop_shadows(rect, r, &self.shadows);
        window.paint_quad(quad(
            rect,
            r,
            self.bg,
            px(if self.edge.is_some() { 1. } else { 0. }),
            self.edge.unwrap_or(transparent_black()),
            BorderStyle::default(),
        ));
        window.paint_inset_shadows(rect, r, &self.shadows);
    }
}

/// 움직이는 동안 다음 프레임을 부른다 — 자리를 차지하지 않는다
pub fn frames(moving: bool) -> Option<AnyElement> {
    moving.then(|| {
        canvas(
            |_, _, _| {},
            |_, _, window, _| window.request_animation_frame(),
        )
        .absolute()
        .size_0()
        .into_any_element()
    })
}

#[cfg(test)]
mod tests {
    // super::* 는 gpui_kit 의 test 매크로까지 끌어와 #[test] 를 가린다
    use super::{Entry, advance, settled};
    use std::time::{Duration, Instant};

    #[test]
    fn a_spring_reaches_its_target_with_a_small_overshoot() {
        let t0 = Instant::now();
        let mut e = Entry {
            x: 0.,
            v: 0.,
            target: 100.,
            k: 300.,
            c: 20.,
            last: t0,
        };
        let mut peak: f32 = 0.;
        for i in 1..=120 {
            advance(&mut e, t0 + Duration::from_millis(i * 16));
            peak = peak.max(e.x);
        }
        assert!(settled(&e) || (e.x - 100.).abs() < 0.5, "{}", e.x);
        assert!(peak > 100. && peak < 115., "살짝 넘쳤다 돌아온다 {peak}");
    }

    #[test]
    fn a_long_frame_still_moves_by_the_real_time() {
        let t0 = Instant::now();
        let spring = |gap_ms: u64| {
            let mut e = Entry {
                x: 0.,
                v: 0.,
                target: 100.,
                k: 300.,
                c: 20.,
                last: t0,
            };
            advance(&mut e, t0 + Duration::from_millis(gap_ms));
            e.x
        };
        // 무거운 탭 전환으로 한 프레임이 0.2초 걸려도 0.05초만큼만 가면 안 된다
        assert!(
            spring(200) > spring(50) * 2.,
            "{} vs {}",
            spring(200),
            spring(50)
        );
    }
}
