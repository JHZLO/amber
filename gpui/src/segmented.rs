// 분절 선택(Segmented control) — designbookmark Segmented control(.claude/DESIGN.md §9.9). 고른 칸 표시는 칸마다 따로
// 칠하지 않고 떠 있는 솟은 알약 하나가 스프링(300/20)으로 미끄러진다. 빠를수록 넓고 조금 납작해진다
// (sp = |v|/1400, 최대 .22: 가로 1+sp, 세로 1-sp/2). 알약은 칠하기 단계에서 같은 프레임에 잰 칸 자리를 따라 그린다.
//
//   segmented::bar("seg-cal", active, Size::Small, k, reduce).children(units.map(|(i, u)| {
//       segmented::item("seg-cal", i, i == active, Size::Small, k).id(..).tag(..).child(label).on_click(..)
//   }))
//
// 틀 없이 알약만 필요하면(머리줄에 바로 놓는 탭) bar 대신 track.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::motion::{self, Skin};
use crate::theme::Tokens;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    /// 머리줄의 작은 묶음(달력 일/주, 시간표 일/주/월) — 11px
    Small,
    /// 판 안의 탭 묶음(결과 보기, 개념 상태) — 13px
    Regular,
}

impl Size {
    fn pad(self) -> f32 {
        match self {
            Size::Small => 2.,
            Size::Regular => 3.,
        }
    }
    /// 칸의 (가로 여백, 세로 여백, 글자 크기)
    fn cell(self) -> (f32, f32, f32) {
        match self {
            Size::Small => (8., 2., 11.),
            Size::Regular => (12., 5., 13.),
        }
    }
    /// 틀의 높이 — 옆에 놓는 단추가 이 높이에 맞춰 선다. 글자 줄은 GPUI 기본 줄 높이(phi 배)
    pub fn height(self) -> f32 {
        let (_, py, text) = self.cell();
        2. * (self.pad() + py) + text * 1.618034
    }
    /// 칸 모서리 — 틀도 칸도 알약(Bookmark 분절 선택). Skin 이 짧은 변의 반으로 줄인다
    fn radius(self) -> f32 {
        999.
    }
}

fn skin(size: Size, k: &Tokens) -> Skin {
    let mut shadows = k.glass_shadow(false);
    shadows.truncate(1);
    shadows.push(BoxShadow {
        color: k.shadow_sm,
        offset: point(px(0.), px(1.)),
        blur_radius: px(2.),
        spread_radius: px(0.),
        inset: false,
    });
    Skin {
        bg: k.glass_raise.into(),
        edge: None,
        shadows,
        radius: size.radius(),
    }
}

/// 알약만 깔린 줄 — 칸(item)을 children 으로 받는다
pub fn track(key: &'static str, active: usize, size: Size, k: &Tokens, reduce: bool) -> Div {
    let skin = skin(size, k);
    div().relative().flex().gap(px(2.)).child(
        canvas(
            |_, _, _| {},
            move |b, _, window, _| {
                let Some(item) = motion::bounds(key, active) else {
                    return;
                };
                let x = motion::spring(
                    &format!("{key}/x"),
                    f32::from(item.origin.x - b.origin.x),
                    300.,
                    20.,
                    reduce,
                );
                let sp = (x.v.abs() / 1400.).clamp(0., 0.22);
                let (w, h) = (item.size.width, item.size.height);
                let center = point(b.origin.x + px(x.x) + w / 2., item.center().y);
                let (w, h) = (w * (1. + sp), h * (1. - sp * 0.5));
                skin.paint(
                    Bounds::new(
                        point(center.x - w / 2., center.y - h / 2.),
                        gpui_kit::size(w, h),
                    ),
                    window,
                );
                if x.moving {
                    window.request_animation_frame();
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full(),
    )
}

/// 틀(옅은 칩 바탕, 테 없는 알약) 안의 묶음 — 바탕이 반투명이라 상자 위에서도 한 단 진하다
pub fn bar(key: &'static str, active: usize, size: Size, k: &Tokens, reduce: bool) -> Div {
    track(key, active, size, k, reduce)
        .p(px(size.pad()))
        .bg(k.glass_fill_accent.0)
        .rounded_full()
}

/// 칸 하나 — 고른 표시는 알약이 하니 바탕이 없고 글자색만 바뀐다. id, 글자, 동작은 부르는 쪽이 붙인다
pub fn item(key: &'static str, i: usize, active: bool, size: Size, k: &Tokens) -> Div {
    let text = k.text;
    div()
        .relative()
        .flex()
        .items_center()
        .gap(px(4.))
        .map(|d| {
            let (x, y, text) = size.cell();
            d.px(px(x)).py(px(y)).text_size(px(text))
        })
        .rounded_full()
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .cursor_pointer()
        .text_color(if active { k.text } else { k.text_2 })
        .when(!active, |d| d.hover(move |s| s.text_color(text)))
        .child(motion::measure(key, i))
}
