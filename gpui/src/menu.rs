// 드롭다운 판 — 지금 앱 components/ui/select.tsx 와 styles.css 의 .select-menu, .select-item, .select-check.
// 트리거 아래 6px 에 뜨는 유리 판이고 너비는 트리거보다 좁아지지 않는다. 항목은 모두 체크 칸(14px)을
// 들고 있어 고른 것만 오른쪽으로 밀리지 않는다. 바깥을 누르면 닫힌다(Radix Select 와 같다).
// 열릴 땐 designbookmark Spring dropdown(.claude/DESIGN.md §8.11): 판 키가 스프링(300/23)으로 떨어지고, 줄이 차례로
// 내려앉고(300/24, 0.05 + i * 0.045 초), 올림 표시는 가는 쪽 모서리가 단단한(620/36 + 200/20) 하나가 줄 사이를 늘어나며 옮겨 간다.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::assets::icon;
use crate::controls::Tag;
use crate::motion::{self, Skin};
use crate::theme::Tokens;

thread_local! {
    /// 판마다 (연 시각, 손이 올라간 줄)
    static OPEN: RefCell<HashMap<&'static str, (Instant, Option<usize>)>> = RefCell::default();
}

/// 고르기 단추와 메뉴는 같은 위치와 너비를 공유한다.
pub(crate) fn select_trigger(
    id: &'static str,
    label: String,
    anchor: Rc<std::cell::Cell<Bounds<Pixels>>>,
    open: bool,
    k: &Tokens,
    reduce: bool,
) -> Stateful<Div> {
    let (hf, he) = (k.glass_fill_hover.0, k.glass_edge_hover);
    div()
        .id(id)
        .tag(id)
        .relative()
        .h(px(34.))
        .w_full()
        .pl(px(12.))
        .pr(px(10.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(6.))
        .border_1()
        .border_color(k.glass_edge)
        .bg(k.glass_fill.0)
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(move |s| s.bg(hf).border_color(he))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(label),
        )
        .child(chevron(id, open, 14., k.text_3, reduce))
        .child(
            canvas(move |b, _, _| anchor.set(b), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
}

/// 트리거의 아래 화살표 — 열리면 반 바퀴 돈다(300/18)
pub fn chevron(key: &str, open: bool, size: f32, color: Hsla, reduce: bool) -> AnyElement {
    let c = motion::spring(
        &format!("chev/{key}"),
        if open { 1. } else { 0. },
        300.,
        18.,
        reduce,
    );
    div()
        .flex_none()
        .child(
            icon("chevron-down", size)
                .text_color(color)
                .with_transformation(Transformation::rotate(radians(std::f32::consts::PI * c.x))),
        )
        .children(motion::frames(c.moving))
        .into_any_element()
}

#[derive(Default)]
pub struct MenuItem {
    pub label: String,
    pub checked: bool,
    /// 둘째 줄(작은 흐린 글자) — 작업 폴더 고르기의 경로 등
    pub sub: Option<String>,
    /// 이 항목 위에 가는 선(.root-menu-divider)
    pub divider_before: bool,
}

/// anchor = 트리거의 창 좌표. 트리거를 다시 누른 것은 바깥이 아니다(트리거가 스스로 닫는다)
pub fn select_menu(
    id: &'static str,
    anchor: Bounds<Pixels>,
    items: Vec<MenuItem>,
    k: &Tokens,
    reduce: bool,
    on_pick: impl Fn(usize, &mut Window, &mut App) + 'static,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
) -> Deferred {
    let on_pick = Rc::new(on_pick);
    // 다시 열렸으면 처음부터 — 올림 표시는 고른 줄에서 시작한다
    let picked = items.iter().position(|it| it.checked);
    if motion::fresh(id) {
        motion::reset(&format!("menu/{id}/"));
        OPEN.with(|o| o.borrow_mut().insert(id, (Instant::now(), picked)));
    }
    let (since, hover) = OPEN.with(|o| {
        o.borrow()
            .get(id)
            .map(|(at, h)| (at.elapsed().as_secs_f32(), *h))
            .unwrap_or((60., None))
    });
    let fold = motion::spring_from(&format!("menu/{id}/o"), 0., 1., 400., 34., reduce);
    // 판 키: 잰 키로 떨어진다. 재기 전 첫 프레임은 안 보이게 그려 잰다
    let natural = motion::bounds(id, 0).map(|b| f32::from(b.size.height));
    let height =
        natural.map(|h| motion::spring_from(&format!("menu/{id}/h"), 0., h, 300., 23., reduce));
    let mut moving = fold.moving || height.is_none_or(|h| h.moving);
    let fill = |pair: (Hsla, Hsla)| {
        linear_gradient(
            150.,
            linear_color_stop(pair.0, 0.),
            linear_color_stop(pair.1, 1.),
        )
    };
    let mut shadow = k.glass_shadow(false)[..1].to_vec();
    shadow.extend(k.shadow());
    let highlight = {
        let pair = k.glass_fill_hover;
        let shown = hover.is_some();
        canvas(
            |_, _, _| {},
            move |b, _, window, _| {
                let o = motion::spring(
                    &format!("menu/{id}/hl-o"),
                    if shown { 1. } else { 0. },
                    400.,
                    32.,
                    reduce,
                );
                let Some(row) = hover.and_then(|i| motion::bounds(id, i + 1)) else {
                    return;
                };
                let base = b.origin.y;
                let (top, bottom) = motion::edges(
                    &format!("menu/{id}/hl"),
                    f32::from(row.top() - base),
                    f32::from(row.bottom() - base),
                    (620., 36.),
                    (200., 20.),
                    reduce,
                );
                let h = (bottom.x - top.x).max(16.);
                Skin {
                    bg: fill(pair).opacity(o.x.clamp(0., 1.)),
                    edge: None,
                    shadows: Vec::new(),
                    radius: 6.,
                }
                .paint(
                    Bounds::new(
                        point(row.left(), base + px(top.x)),
                        size(row.size.width, px(h)),
                    ),
                    window,
                );
                if o.moving || top.moving || bottom.moving {
                    window.request_animation_frame();
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    };
    let panel = div()
        .id(id)
        .tag(id)
        .relative()
        .min_w(anchor.size.width)
        .flex()
        .flex_col()
        .rounded(px(6.))
        .border_1()
        .border_color(k.glass_edge)
        // 판 유리: 웹은 바탕 86% + 뒤 흐림(blur 20px)이라 뒤의 글이 안 읽힌다. GPUI 엔 뒤 흐림이 없어
        // 바탕을 96% 로 올려 같은 효과(뒤가 비치되 읽히지는 않게)를 낸다
        .bg(k.surface.opacity(0.96))
        .shadow(shadow)
        .on_mouse_down_out(move |e: &MouseDownEvent, window, cx| {
            if !anchor.contains(&e.position) {
                on_close(window, cx);
            }
        })
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(6.))
                .bg(fill(k.glass_fill)),
        );
    let mut rows_moving = false;
    let content = div()
        .relative()
        .flex_none()
        .p(px(4.))
        .flex()
        .flex_col()
        .child(motion::measure(id, 0))
        .child(highlight)
        .children(items.into_iter().enumerate().flat_map(|(i, it)| {
            let text = k.text;
            let pick = on_pick.clone();
            // 줄이 차례로 위에서 14px 내려앉는다
            let due = reduce || since >= 0.05 + i as f32 * 0.045;
            let s = motion::spring_from(
                &format!("menu/{id}/row/{i}"),
                0.,
                if due { 1. } else { 0. },
                300.,
                24.,
                reduce,
            );
            rows_moving |= s.moving || !due;
            let divider = it.divider_before.then(|| {
                div()
                    .h(px(1.))
                    .mx(px(6.))
                    .my(px(4.))
                    .bg(k.border)
                    .into_any_element()
            });
            let row = div()
                .id(SharedString::from(format!("{id}-{i}")))
                .tag(format!("{id}-{i}"))
                .relative()
                .top(px((s.x - 1.) * 14.))
                .opacity(s.x.clamp(0., 1.))
                .child(motion::measure(id, i + 1))
                .flex()
                .items_center()
                .gap(px(6.))
                .pl(px(10.))
                .pr(px(30.))
                .py(px(7.))
                .rounded(px(6.))
                .text_size(px(13.))
                .whitespace_nowrap()
                .cursor_pointer()
                .font_weight(if it.checked {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if it.checked { k.text } else { k.text_2 })
                .hover(move |s| s.text_color(text))
                .on_hover(move |on, window, _| {
                    if *on {
                        OPEN.with(|o| {
                            if let Some(e) = o.borrow_mut().get_mut(id) {
                                e.1 = Some(i);
                            }
                        });
                        window.refresh();
                    }
                })
                .child(div().w(px(14.)).flex_shrink_0().when(it.checked, |d| {
                    d.child(icon("check", 12.).text_color(k.text))
                }))
                .child(match it.sub {
                    None => div().child(it.label),
                    Some(sub) => div()
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .min_w_0()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(it.label))
                        .child(
                            div()
                                .max_w(px(280.))
                                .overflow_hidden()
                                .text_ellipsis()
                                .text_size(px(11.))
                                .font_weight(FontWeight::NORMAL)
                                .text_color(k.text_3)
                                .child(sub),
                        ),
                })
                .on_click(move |_, window, cx| pick(i, window, cx))
                .into_any_element();
            divider.into_iter().chain(std::iter::once(row))
        }));
    moving |= rows_moving;
    let panel = match (natural, height) {
        (Some(n), Some(h)) if moving => panel
            .h(px(h.x.clamp(0., n * 1.2)))
            .overflow_hidden()
            .opacity(fold.x.clamp(0., 1.)),
        (None, _) => panel.opacity(0.),
        _ => panel,
    }
    .child(content)
    .children(motion::frames(moving));
    deferred(
        anchored()
            .position(point(anchor.left(), anchor.bottom() + px(6.)))
            .snap_to_window_with_margin(px(10.))
            .child(panel),
    )
    .with_priority(1)
}
