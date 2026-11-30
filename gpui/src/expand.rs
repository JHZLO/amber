// 펼치기(Expand card) — designbookmark Expand card(.claude/DESIGN.md §9.19). 펼침 스프링 하나(240/21)가 꺾쇠(오른쪽 →
// 아래, 90°)와 몸통 키(잰 키의 p 배로 자른다)를 몰고, 안 내용은 펼친 지 0.16초 뒤 따로(260/28) 10px 아래에서 떠오른다.
// 접을 땐 함께 접히고 흐려진다. 처음 그릴 때 이미 펼쳐진 것은 움직이지 않는다(처음 보는 스프링은 목표에서 시작).
//
//   head.child(expand::caret("rep-github", open, 15., k.text_2, reduce))
//   card.children(expand::body("rep-github", ("rep-body", 0), open, reduce, || content.into_any_element()))

use gpui_kit::*;

use crate::motion;

fn spring(key: &str, open: bool, reduce: bool) -> motion::Sprung {
    motion::spring(
        &format!("expand/{key}/p"),
        if open { 1. } else { 0. },
        240.,
        21.,
        reduce,
    )
}

/// 꺾쇠의 돌림 — 아이콘 색을 손으로 다룰 때(손이 닿으면 짙어지는 꺾쇠). 다음 프레임은 같은 키의 body 가 부른다
pub fn rotation(key: &str, open: bool, reduce: bool) -> Transformation {
    Transformation::rotate(radians(
        std::f32::consts::FRAC_PI_2 * spring(key, open, reduce).x,
    ))
}

/// 펼침 꺾쇠 — 접힘은 오른쪽, 펼침은 아래(같은 아이콘을 돌린다)
pub fn caret(key: &str, open: bool, size: f32, color: Hsla, reduce: bool) -> AnyElement {
    let p = spring(key, open, reduce);
    div()
        .flex_none()
        .child(
            crate::assets::icon("chevron-right", size)
                .text_color(color)
                .with_transformation(Transformation::rotate(radians(
                    std::f32::consts::FRAC_PI_2 * p.x,
                ))),
        )
        .children(motion::frames(p.moving))
        .into_any_element()
}

/// 펼친 몸통 — 접혀 가라앉았으면 None(안을 짓지도 않는다). measure = 몸통 키를 잴 자리(키마다 하나)
pub fn body(
    key: &str,
    measure: (&'static str, usize),
    open: bool,
    reduce: bool,
    content: impl FnOnce() -> AnyElement,
) -> Option<AnyElement> {
    let p = spring(key, open, reduce);
    if !open && p.x <= 0.01 {
        return None;
    }
    let due = open && (reduce || motion::since(&format!("expand/{key}"), open) >= 0.16);
    if !open {
        motion::since(&format!("expand/{key}"), false);
    }
    let a = motion::spring(
        &format!("expand/{key}/a"),
        if due { 1. } else { 0. },
        260.,
        28.,
        reduce,
    );
    let natural = motion::bounds(measure.0, measure.1).map(|b| f32::from(b.size.height));
    let inner = div()
        .relative()
        .flex_none()
        .child(motion::measure(measure.0, measure.1))
        .child(
            div()
                .relative()
                .top(px((1. - a.x) * 10.))
                .opacity(a.x.clamp(0., 1.))
                .child(content()),
        );
    let moving = p.moving || a.moving || (open && !due);
    // 펴지고 접히는 동안만 잰 키의 p 배로 자른다(다 펴지면 제 키 그대로)
    let el = if p.moving || p.x < 0.999 {
        div()
            .h(px(natural.unwrap_or(0.) * p.x.max(0.)))
            .overflow_hidden()
            .child(inner)
    } else {
        div().child(inner)
    };
    Some(el.children(motion::frames(moving)).into_any_element())
}
