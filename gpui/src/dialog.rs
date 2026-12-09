// 삭제 확인 — 지금 앱 ui.tsx 의 ConfirmDelete(ConfirmShell). 지우는 동작은 예외 없이 한 번 더 묻는다(DESIGN §7.1).
// 무엇을 지우는지 이름을 굵게 말하고, 되돌릴 수 없다고 적는다. 바깥을 눌러도 닫히지 않는다(경고 창).

use amber_gpui::i18n::t;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::assets::icon;
use crate::day_card::{Tag, button, danger_button};
use crate::theme::Tokens;

/// 확인 창 틀(ConfirmShell) — 제목, 본문, 오른쪽 아래 버튼 줄. 바깥을 눌러도 닫히지 않는다(경고 창)
pub fn shell(
    k: &Tokens,
    max_w: f32,
    title: String,
    body: AnyElement,
    buttons: Vec<Stateful<Div>>,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    shell_split(k, max_w, title, body, Vec::new(), buttons, on_close)
}

/// .modal.fixed-h — 단계가 바뀌어도 판 키가 그대로(min(620px, 86%)). 본문이 남은 높이를 채운다
pub fn shell_fixed(
    k: &Tokens,
    max_w: f32,
    title: String,
    body: AnyElement,
    left: Vec<Stateful<Div>>,
    buttons: Vec<Stateful<Div>>,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    shell_with(
        k,
        max_w,
        Some(620.),
        false,
        None,
        title,
        body,
        left,
        buttons,
        on_close,
    )
}

/// .modal.settings — 넓게(980) 열고 키를 고정(min(700px, 88%)). 본문은 여백 없이 가로로(왼쪽 목록 | 판), 판이 제 안에서 구른다
pub fn shell_settings(
    k: &Tokens,
    title: String,
    body: AnyElement,
    left: Vec<Stateful<Div>>,
    buttons: Vec<Stateful<Div>>,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    shell_with(
        k,
        980.,
        Some(700.),
        true,
        None,
        title,
        body,
        left,
        buttons,
        on_close,
    )
}

/// 바닥 줄이 왼쪽 묶음 | 빈칸 | 오른쪽 묶음(.modal-foot 의 spacer). 본문은 넘치면 스크롤(.modal-body), 판은 창의 86% 까지
pub fn shell_split(
    k: &Tokens,
    max_w: f32,
    title: String,
    body: AnyElement,
    left: Vec<Stateful<Div>>,
    buttons: Vec<Stateful<Div>>,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    shell_with(
        k, max_w, None, false, None, title, body, left, buttons, on_close,
    )
}

/// shell_split 인데 열릴 때 작은 알약(170x44)에서 판으로 펴진다(Command palette, DESIGN §8.15): 폭 300/26, 키 240/24,
/// 열림 300/28. 알약이 거의 다 펴질 무렵 안이 드러난다(o * 2 - 0.6). 다시 열 땐 motion::reset(key) 로 처음부터
#[allow(clippy::too_many_arguments)]
pub fn shell_grow(
    k: &Tokens,
    max_w: f32,
    key: &'static str,
    reduce: bool,
    title: String,
    body: AnyElement,
    left: Vec<Stateful<Div>>,
    buttons: Vec<Stateful<Div>>,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    shell_with(
        k,
        max_w,
        None,
        false,
        Some((key, reduce)),
        title,
        body,
        left,
        buttons,
        on_close,
    )
}

#[allow(clippy::too_many_arguments)]
fn shell_with(
    k: &Tokens,
    max_w: f32,
    fixed_h: Option<f32>,
    bare: bool,
    grow: Option<(&'static str, bool)>,
    title: String,
    body: AnyElement,
    left: Vec<Stateful<Div>>,
    buttons: Vec<Stateful<Div>>,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    // 한 줄에 선 버튼은 키가 같다 — 줄이 이긴다(.modal-foot .btn: 32px, 옆 14px, 12.5px)
    let foot = |b: Stateful<Div>| b.h(px(32.)).px(px(14.)).text_size(px(12.5));
    let glass_bg = linear_gradient(
        150.,
        linear_color_stop(k.glass_fill.0, 0.),
        linear_color_stop(k.glass_fill.1, 1.),
    );
    // 펴지는 중이면: (열림 o, 잰 판 크기, 지금 폭/키). 판 크기를 아직 못 쟀으면 한 프레임 안 보이게 그려 잰다
    let opening = grow.map(|(key, reduce)| {
        let o = crate::motion::spring_from(&format!("{key}/o"), 0., 1., 300., 28., reduce);
        let size = crate::motion::bounds(key, 0).map(|b| b.size);
        let wh = size.map(|n| {
            let w = crate::motion::spring_from(
                &format!("{key}/w"),
                170.,
                f32::from(n.width),
                300.,
                26.,
                reduce,
            );
            let h = crate::motion::spring_from(
                &format!("{key}/h"),
                44.,
                f32::from(n.height),
                240.,
                24.,
                reduce,
            );
            (w, h)
        });
        let moving = o.moving || wh.is_none_or(|(w, h)| w.moving || h.moving);
        (key, o.x.clamp(0., 1.), size, wh, moving)
    });
    let shade = opening.map_or(0.4, |(_, o, ..)| 0.4 * o);
    let panel = div()
        .relative()
        .w_full()
        .max_w(px(max_w))
        .when_some(fixed_h, |d, h| d.h(px(h)))
        .max_h(relative(if bare { 0.88 } else { 0.86 }))
        .flex()
        .flex_col()
        .rounded(px(16.))
        .border_1()
        .border_color(k.glass_edge)
        .bg(k.surface)
        .child(div().absolute().inset_0().rounded(px(16.)).bg(glass_bg))
        .shadow(vec![
            k.glass_shadow(false)[0].clone(),
            BoxShadow {
                color: k.seat.opacity(0.5),
                offset: point(px(0.), px(10.)),
                blur_radius: px(30.),
                spread_radius: px(-8.),
                inset: false,
            },
        ])
        .child(
            div()
                .flex()
                .items_center()
                .px(px(20.))
                .py(px(16.))
                .border_b_1()
                .border_color(k.border)
                .child(
                    div()
                        .flex_1()
                        .text_size(px(16.))
                        .font_weight(FontWeight::BOLD)
                        .child(title.clone()),
                )
                .child(
                    // 창마다 다른 id — 설정 위에 연결 창이 겹쳐 뜨면 둘이 같은 id 로 누름 상태를 나눠 닫기가 먹지 않았다
                    div()
                        .id(SharedString::from(format!("x-{title}")))
                        .tag(format!("x-{title}"))
                        .size(px(28.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|s| s.bg(k.text_mix(0.06)))
                        .child(icon("x", 16.).text_color(k.text_2))
                        .on_click(on_close),
                ),
        )
        .child(if bare {
            div()
                .id("modal-body")
                .flex_1()
                .min_h_0()
                .flex()
                .overflow_hidden()
                .text_size(px(14.))
                .line_height(relative(1.6))
                .child(body)
        } else {
            div()
                .id("modal-body")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p(px(20.))
                .text_size(px(14.))
                .line_height(relative(1.6))
                .child(body)
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(20.))
                .py(px(14.))
                .border_t_1()
                .border_color(k.border)
                .children(left.into_iter().map(foot))
                .child(div().flex_1())
                .children(buttons.into_iter().map(foot)),
        );
    let overlay = div()
        .absolute()
        .inset_0()
        .occlude()
        .bg(Hsla::from(rgb(0x0a0a0a)).opacity(shade))
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.));
    let Some((key, o, size, wh, moving)) = opening.filter(|g| g.4) else {
        return overlay.child(match opening {
            Some((key, ..)) => panel.child(crate::motion::measure(key, 0)),
            None => panel,
        });
    };
    let panel = panel.child(crate::motion::measure(key, 0));
    let overlay = overlay.children(crate::motion::frames(moving));
    match (size, wh) {
        // 펴지는 알약 — 판은 잰 크기 그대로 안에 두고 알약이 가운데를 잘라 보여 준다
        (Some(n), Some((w, h))) => overlay.child(
            div()
                .flex_none()
                .w(px(w.x.max(0.)))
                .h(px(h.x.max(0.)))
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .rounded(px(22. - 10. * o))
                .border_1()
                .border_color(k.glass_edge)
                .bg(k.surface)
                .shadow(k.shadow())
                .child(
                    panel
                        .flex_none()
                        .w(n.width)
                        .h(n.height)
                        .max_h(n.height)
                        .opacity((o * 2. - 0.6).clamp(0., 1.)),
                ),
        ),
        _ => overlay.child(panel.opacity(0.)),
    }
}

/// body 는 `{name}` 자리를 가진 한 문장
pub fn confirm_delete(
    k: &Tokens,
    title: String,
    body: String,
    name: String,
    on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_confirm: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    // 이름만 굵게 — 한 문장으로 흐르게 StyledText 의 강조 구간으로 그린다
    let (before, after) = body.split_once("{name}").unwrap_or((&body, ""));
    let sentence = format!("{before}{name}{after}");
    let bold = before.len()..before.len() + name.len();
    let on_cancel = std::rc::Rc::new(on_cancel);
    let close = on_cancel.clone();
    let panel = linear_gradient(
        150.,
        linear_color_stop(k.glass_fill.0, 0.),
        linear_color_stop(k.glass_fill.1, 1.),
    );
    div()
        .absolute()
        .inset_0()
        // 뒤의 화면으로 클릭과 hover 가 새지 않게 막는다
        .occlude()
        .bg(rgba(0x0a0a0a66))
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .child(
            div()
                .relative()
                .w_full()
                .max_w(px(440.))
                .flex()
                .flex_col()
                .rounded(px(16.))
                .border_1()
                .border_color(k.glass_edge)
                .bg(k.surface)
                .child(div().absolute().inset_0().rounded(px(16.)).bg(panel))
                .shadow(vec![
                    k.glass_shadow(false)[0].clone(),
                    BoxShadow {
                        color: k.seat.opacity(0.5),
                        offset: point(px(0.), px(10.)),
                        blur_radius: px(30.),
                        spread_radius: px(-8.),
                        inset: false,
                    },
                ])
                .child(
                    div()
                        .flex()
                        .items_center()
                        .px(px(20.))
                        .py(px(16.))
                        .border_b_1()
                        .border_color(k.border)
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(16.))
                                .font_weight(FontWeight::BOLD)
                                .child(title.clone()),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("x-{title}")))
                                .tag(format!("x-{title}"))
                                .size(px(28.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(6.))
                                .cursor_pointer()
                                .hover(|s| s.bg(k.text_mix(0.06)))
                                .child(icon("x", 16.).text_color(k.text_2))
                                .on_click(move |e, w, cx| close(e, w, cx)),
                        ),
                )
                .child(
                    div()
                        .p(px(20.))
                        .text_size(px(14.))
                        .line_height(relative(1.6))
                        .child(StyledText::new(sentence).with_highlights(vec![(
                            bold,
                            HighlightStyle {
                                font_weight: Some(FontWeight::BOLD),
                                ..Default::default()
                            },
                        )]))
                        .child(t("common.irreversible")),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .px(px(20.))
                        .py(px(14.))
                        .border_t_1()
                        .border_color(k.border)
                        .child(
                            button("confirm-cancel", k, false, false)
                                .child(t("common.cancel"))
                                .on_click(move |e, w, cx| on_cancel(e, w, cx)),
                        )
                        .child(
                            danger_button("confirm-delete", k)
                                .child(t("common.delete"))
                                .on_click(on_confirm),
                        ),
                ),
        )
}
