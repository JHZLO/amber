// 말풍선 — 지금 앱 ui.tsx 의 Tooltip(styles.css .tip): 떠 있는 유리, 11px 중간 굵기, 한 줄.
// GPUI 의 `.tooltip(tip("..."))` 로 건다(요소에 id 가 있어야 한다).
// 움직임은 designbookmark Morph tooltip(.claude/DESIGN.md §8.16): 처음엔 그 자리에서 톡 떠오르고(420/24), 바로 옆
// 단추로 옮겨 가면(사라진 지 0.7초 안 — GPUI 말풍선은 0.5초 기다렸다 뜬다) 떠오르지 않고 폭이 새 글자로 늘거나 줄며(620/36) 새 글자가 가는 쪽에서 밀려 들어온다(420/32).

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use gpui_kit::*;

use crate::motion;
use crate::theme::Tokens;

/// 마지막으로 보인 말풍선 — (글자, 폭, 마우스 x, 시각)
struct Last {
    text: SharedString,
    width: f32,
    x: f32,
    at: Instant,
}

thread_local! {
    static LAST: RefCell<Option<Last>> = const { RefCell::new(None) };
}

static SEQ: AtomicU64 = AtomicU64::new(0);

pub struct Tip {
    text: SharedString,
    key: String,
    /// 옆 단추에서 옮겨 왔으면 (가는 쪽 -1/1, 옛 폭). 첫 그리기에서 정한다
    travel: Option<Option<(f32, f32)>>,
}

impl Render for Tip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let k = Tokens::get(cx);
        let reduce = cx.reduce_motion();
        let mouse_x = f32::from(window.mouse_position().x);
        let travel = *self.travel.get_or_insert_with(|| {
            LAST.with(|l| {
                l.borrow().as_ref().and_then(|last| {
                    (last.text != self.text && last.at.elapsed().as_secs_f32() < 0.7)
                        .then(|| ((mouse_x - last.x).signum(), last.width))
                })
            })
        });
        let key: &str = &self.key;
        let label_key = "tip-label";
        let natural = motion::bounds(label_key, 0)
            .filter(|_| travel.is_some())
            .map(|b| f32::from(b.size.width));
        // 떠오름 — 옮겨 온 말풍선은 이미 떠 있다
        let a = motion::spring_from(
            &format!("{key}/a"),
            if travel.is_some() { 1. } else { 0. },
            1.,
            420.,
            24.,
            reduce,
        );
        let o = motion::spring_from(
            &format!("{key}/o"),
            if travel.is_some() { 0. } else { 1. },
            1.,
            420.,
            32.,
            reduce,
        );
        let width = travel.map(|(_, from)| {
            motion::spring_from(
                &format!("{key}/w"),
                from,
                natural.unwrap_or(from),
                620.,
                36.,
                reduce,
            )
        });
        let shown = a.x.clamp(0., 1.);
        let slide = travel.map_or(0., |(dir, _)| dir * (1. - o.x.clamp(0., 1.)) * 14.);
        let label = div()
            .relative()
            .flex_none()
            .left(px(slide))
            .opacity(o.x.clamp(0., 1.))
            .child(motion::measure(label_key, 0))
            .child(self.text.clone());
        let mut tip = div()
            .px(px(8.))
            .py(px(4.))
            .rounded(px(6.))
            .border_1()
            .border_color(k.glass_edge)
            .relative()
            .top(px((1. - shown) * 6.))
            .opacity(shown)
            .bg(k.surface.opacity(0.96))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(6.))
                    .bg(crate::note_ai_view::glass(k.glass_fill)),
            )
            .shadow(k.glass_shadow(false))
            .text_size(px(11.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(k.text)
            .whitespace_nowrap();
        // 폭이 옮겨 가는 동안엔 글자 칸을 그 폭으로 자른다(여백 8 + 8 + 테 2 는 바깥)
        if let Some(w) = width {
            tip = tip.overflow_hidden().child(
                div()
                    .w(px(w.x.max(0.)))
                    .overflow_hidden()
                    .flex()
                    .child(label),
            );
        } else {
            tip = tip.child(label);
        }
        let moving = a.moving || o.moving || width.is_some_and(|w| w.moving);
        let now_w = width.map_or_else(|| natural_or_measured(label_key), |w| w.x);
        LAST.with(|l| {
            *l.borrow_mut() = Some(Last {
                text: self.text.clone(),
                width: now_w,
                x: mouse_x,
                at: Instant::now(),
            })
        });
        tip.children(motion::frames(moving))
    }
}

fn natural_or_measured(key: &str) -> f32 {
    motion::bounds(key, 0).map_or(0., |b| f32::from(b.size.width))
}

pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        cx.new(|_| Tip {
            text: text.clone(),
            key: format!("tip/{n}"),
            travel: None,
        })
        .into()
    }
}
