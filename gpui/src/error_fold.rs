// 접힌 오류 — designbookmark Morph popover(.claude/DESIGN.md §8.17). 실패를 띠로 깔지 않고 알약 하나(● 제목)로 접어 둔다.
// 알약은 머리의 분절 선택과 같은 높이로 선다.
// 손이 닿으면 그 알약이 오른쪽 위를 축으로 판까지 늘어나고(380/30), 알약 글자가 그대로 판의 머리로 남는다. 원인, 내용,
// 동작은 판이 반쯤 펴진 뒤에 드러난다. 누르면 펴진 채로 남고, 바깥을 누르거나 Esc 로 접는다. 알약이 새로 나타날 때만
// 점 둘레로 테가 한 번 퍼지고, 그때 지난번에 펴 둔 상태는 잊는다. 빨강은 점과 제목 글자에만 쓰고 면은 칠하지 않는다.
//
//   error_fold::view(Fold { key: "erd-sync-fail", title, ago, cause, detail, actions }, k, reduce)

use std::cell::RefCell;
use std::collections::HashMap;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::day_card::Tag;
use crate::motion;
use crate::theme::Tokens;

/// 펴진 판의 폭
const OPEN_W: f32 = 340.;

pub struct Fold {
    /// 태그 머리 — 알약 `{key}`, 판 `{key}-card`
    pub key: &'static str,
    pub title: String,
    /// 언제(머리 오른쪽, 펴질 때만)
    pub ago: Option<String>,
    pub cause: Option<String>,
    pub detail: Option<String>,
    pub actions: Vec<AnyElement>,
}

#[derive(Default, Clone, Copy)]
struct St {
    pill: bool,
    card: bool,
    pinned: bool,
}

thread_local! {
    static ST: RefCell<HashMap<&'static str, St>> = RefCell::new(HashMap::new());
}

fn st(key: &'static str) -> St {
    ST.with(|m| m.borrow().get(key).copied().unwrap_or_default())
}

fn set(key: &'static str, f: impl FnOnce(&mut St)) {
    ST.with(|m| f(m.borrow_mut().entry(key).or_default()));
}

/// Esc — 눌러 펴 둔 판을 접는다. 접은 게 있으면 true
pub fn unpin_all() -> bool {
    ST.with(|m| {
        let mut any = false;
        for s in m.borrow_mut().values_mut() {
            any |= std::mem::take(&mut s.pinned);
        }
        any
    })
}

/// 빨간 점 — ring 이 1 보다 작으면 둘레로 퍼지는 테
fn dot(k: &Tokens, ring: f32) -> Div {
    div()
        .relative()
        .flex_none()
        .size(px(7.))
        .rounded_full()
        .bg(k.danger)
        .when(ring < 0.999, |d| {
            let s = 7. + 12. * ring;
            d.child(
                div()
                    .absolute()
                    .left(px((7. - s) / 2.))
                    .top(px((7. - s) / 2.))
                    .size(px(s))
                    .rounded_full()
                    .border(px(1.5))
                    .border_color(k.danger.opacity(0.9 * (1. - ring))),
            )
        })
}

/// 접힌 알약(자리를 차지한다) + 펴질 때 그 위에 떠오르는 판
pub fn view(f: Fold, k: &Tokens, reduce: bool) -> Div {
    let key = f.key;
    // 새로 나타났다 — 지난번 상태(펴 둠, 스프링)를 버리고 테를 처음부터
    if motion::fresh(&format!("fold/{key}")) {
        set(key, |s| *s = St::default());
        motion::reset(&format!("fold/{key}/"));
    }
    let s = st(key);
    let open = s.pill || s.card || s.pinned;
    let o = motion::spring(
        &format!("fold/{key}/o"),
        if open { 1. } else { 0. },
        380.,
        30.,
        reduce,
    );
    let ring = motion::spring_from(&format!("fold/{key}/ring"), 0., 1., 40., 14., reduce);
    let pill = crate::day_card::button(key, k, false, false)
        .h(px(crate::segmented::Size::Regular.height()))
        .relative()
        .gap(px(7.))
        .text_color(k.danger_text)
        .child(motion::measure(key, 0))
        .child(dot(k, ring.x.clamp(0., 1.)))
        .child(f.title.clone())
        .on_hover(move |h, window, _| {
            set(key, |s| s.pill = *h);
            window.refresh();
        })
        .on_click(move |_, window, _| {
            set(key, |s| s.pinned = true);
            window.refresh();
        });
    let card = motion::bounds(key, 0)
        .filter(|_| open || o.x > 0.001)
        .map(|a| card(f, a, o.x.max(0.), o.moving, k));
    div()
        .flex_none()
        .child(pill)
        .children(card)
        .children(motion::frames(ring.moving))
}

fn card(f: Fold, a: Bounds<Pixels>, x: f32, moving: bool, k: &Tokens) -> Deferred {
    let key = f.key;
    let (w0, h0) = (f32::from(a.size.width), f32::from(a.size.height));
    let natural = motion::bounds(key, 1).map_or(h0, |b| f32::from(b.size.height));
    let w = w0 + (OPEN_W - w0) * x;
    let h = h0 + (natural - h0) * x;
    let shown = ((x - 0.4) / 0.6).clamp(0., 1.);
    let mut shadow = k.glass_shadow(false)[..1].to_vec();
    shadow.extend(k.shadow());
    let tag = format!("{key}-card");
    let head = div()
        .h(px(h0 - 2.))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(7.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(k.danger_text)
        .whitespace_nowrap()
        .child(dot(k, 1.))
        .child(f.title)
        .child(div().flex_1())
        .children(f.ago.map(|ago| {
            div()
                .font_weight(FontWeight::NORMAL)
                .text_color(k.text_3)
                .opacity(x.clamp(0., 1.))
                .child(ago)
        }));
    let body = div()
        .px(px(12.))
        .pb(px(12.))
        .flex()
        .flex_col()
        .gap(px(4.))
        .opacity(shown)
        .children(f.cause.map(|c| {
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(k.text)
                .child(c)
        }))
        .children(f.detail.map(|d| {
            div()
                .text_size(px(12.5))
                .line_height(px(19.))
                .text_color(k.text_2)
                .child(d)
        }))
        .when(!f.actions.is_empty(), |d| {
            d.child(div().mt(px(8.)).flex().gap(px(6.)).children(f.actions))
        });
    deferred(
        anchored()
            .position(point(a.right() - px(w), a.top()))
            .snap_to_window_with_margin(px(10.))
            .child(
                div()
                    .id(SharedString::from(tag.clone()))
                    .tag(&tag)
                    .occlude()
                    .w(px(w))
                    .h(px(h))
                    .overflow_hidden()
                    .rounded(px(h0 / 2. + (12. - h0 / 2.) * x.min(1.)))
                    .border_1()
                    .border_color(k.glass_edge)
                    .bg(k.surface)
                    .when(x > 0.02, |d| d.shadow(shadow))
                    .on_hover(move |h, window, _| {
                        set(key, |s| s.card = *h);
                        window.refresh();
                    })
                    .on_click(move |_, window, _| {
                        set(key, |s| s.pinned = true);
                        window.refresh();
                    })
                    .on_mouse_down_out(move |e: &MouseDownEvent, window, _| {
                        if !a.contains(&e.position) {
                            set(key, |s| s.pinned = false);
                            window.refresh();
                        }
                    })
                    .child(
                        div()
                            .relative()
                            .w(px(OPEN_W - 2.))
                            .child(motion::measure(key, 1))
                            .child(head)
                            .child(body),
                    )
                    .children(motion::frames(moving)),
            ),
    )
    .with_priority(1)
}

/// 펴진 판의 작은 동작 단추(아이콘 + 글자) — 누를 때 cx.stop_propagation() 하면 판을 고정하지 않는다
pub fn action(id: &'static str, icon: &str, label: impl IntoElement, k: &Tokens) -> Stateful<Div> {
    crate::day_card::button(id, k, false, false)
        .child(crate::assets::icon(icon, 12.).text_color(k.text_2))
        .child(label)
}
