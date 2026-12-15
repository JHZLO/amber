// 복사 표시(Copy button) — designbookmark Copy button(.claude/DESIGN.md §8.5). 누르면 복사 아이콘이 작아지며 돌아
// 사라지고(−40°, 0.5배) 체크가 톡 튀어나온다(420/18). 글자가 있으면 '복사' → '복사됨' 으로 위로 굴러 올라가고(260/20),
// 글자 칸 폭이 새 글자에 맞춰 스프링으로 늘어난다(300/24). 클립보드에 쓸 내용은 각 화면에서 결정한다.
//
//   button(..).child(copy_button::label("cli-copy", copied, t("..copy"), t("..copied"), 13., k.text_2, reduce))
//   icon_button_with(.., copy_button::icon("report-copy", copied, 13., k.text_2, reduce), ..)

use gpui_kit::*;

use crate::assets::icon as svg_icon;
use crate::motion;

/// 같은 대상을 다시 복사해도 이전 타이머는 표시와 함께 버린다.
pub(crate) struct Feedback<T = ()> {
    pub key: T,
    _timer: Task<()>,
}

impl<T> Feedback<T> {
    pub fn new<V: 'static>(
        key: T,
        cx: &mut Context<V>,
        clear: impl FnOnce(&mut V) + 'static,
    ) -> Self {
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(1500))
                .await;
            let _ = this.update(cx, |s, cx| {
                clear(s);
                cx.notify();
            });
        });
        cx.notify();
        Self { key, _timer: timer }
    }
}

/// 아이콘만 — 복사 아이콘이 돌며 빠지고 체크가 튀어나온다
pub fn icon(key: &str, copied: bool, size: f32, color: Hsla, reduce: bool) -> Div {
    let i = motion::spring(
        &format!("copy/{key}/i"),
        if copied { 1. } else { 0. },
        420.,
        18.,
        reduce,
    );
    let (x, t) = (i.x.clamp(-0.2, 1.2), i.x.clamp(0., 1.));
    let copy = svg_icon("copy", size)
        .text_color(color)
        .opacity((1. - x * 1.6).clamp(0., 1.))
        .with_transformation(
            Transformation::rotate(radians(-40f32.to_radians() * t))
                .with_scaling(size_f(1. - 0.5 * t)),
        );
    let check = svg_icon("check", size)
        .text_color(color)
        .opacity((x * 1.6 - 0.4).clamp(0., 1.))
        .with_transformation(Transformation::scale(size_f((0.4 + 0.6 * x).max(0.))));
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .child(div().absolute().inset_0().child(copy))
        .child(div().absolute().inset_0().child(check))
        .children(motion::frames(i.moving))
}

fn size_f(s: f32) -> Size<f32> {
    size(s, s)
}

/// 아이콘 + 굴러 바뀌는 글자. line = 글자 한 줄 높이(굴러가는 거리)
pub fn label(
    key: &'static str,
    copied: bool,
    copy: String,
    done: String,
    icon_size: f32,
    color: Hsla,
    line: f32,
    reduce: bool,
) -> Div {
    let on = if copied { 1. } else { 0. };
    let r = motion::spring(&format!("copy/{key}/r"), on, 260., 20., reduce);
    // 두 글자의 폭을 재 두고, 지금 글자 폭으로 칸이 늘고 준다(재기 전엔 넓은 쪽)
    let width = motion::bounds(key, usize::from(copied)).map(|b| {
        motion::spring(
            &format!("copy/{key}/w"),
            f32::from(b.size.width),
            300.,
            24.,
            reduce,
        )
    });
    let word = |i: usize, text: String| {
        div()
            .relative()
            .h(px(line))
            .flex()
            .items_center()
            .whitespace_nowrap()
            .child(motion::measure(key, i))
            .child(text)
    };
    let mut roll = div().h(px(line)).overflow_hidden().flex_none().child(
        div()
            .relative()
            .top(px(-line * r.x))
            .flex()
            .flex_col()
            .items_start()
            .child(word(0, copy))
            .child(word(1, done)),
    );
    if let Some(w) = width {
        roll = roll.w(px(w.x.max(0.)));
    }
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(icon(key, copied, icon_size, color, reduce))
        .child(roll)
        .children(motion::frames(r.moving || width.is_some_and(|w| w.moving)))
}
