// 색 토큰 — Bookmark 면(DESIGN.md §3): 바닥(bg) 위에 둥근 본문 판(panel), 판 위에 테두리 없는 상자(box_fill).
// 색은 Apple 시스템 색. 화면은 토큰 이름으로만 색을 쓴다. gpui-component(입력칸, 체크박스, 마크다운)도 같은 토큰을 보게 맞춘다.
// 테마는 지금 앱의 기본값(system)처럼 macOS 화면 모드를 따른다.

use gpui_kit::component::theme::{Theme, ThemeMode};
use std::sync::Arc;

use gpui_kit::{
    App, BoxShadow, FontFeatures, Global, Hsla, Rgba, Styled, WindowAppearance, point, px, rgb,
};

#[derive(Clone, Copy)]
pub struct Tokens {
    pub dark: bool,
    /// 창 바닥 — 레일이 앉는 곳
    pub bg: Hsla,
    /// 본문 판(둥근 20) — 탭 내용이 놓이는 바닥
    pub panel: Hsla,
    /// 판 위의 덩어리(카드, 목록, 달력, 시간표) — 라이트는 회색 판 위의 흰 상자, 다크는 반투명 5%
    pub box_fill: Hsla,
    /// 떠 있거나 솟은 면: 입력칸, 메뉴, 대화창
    pub surface: Hsla,
    pub surface_2: Hsla,
    pub surface_3: Hsla,
    pub text: Hsla,
    pub text_2: Hsla,
    pub text_3: Hsla,
    pub border: Hsla,
    pub border_strong: Hsla,
    pub primary_bg: Hsla,
    pub primary_fg: Hsla,
    pub primary_bg_hover: Hsla,
    pub danger: Hsla,
    pub danger_soft: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    /// 결과 알림의 바탕과 글자(.ok-note, .error-note)
    pub success_soft: Hsla,
    pub success_text: Hsla,
    pub danger_text: Hsla,
    /// 변경점(DiffView): 줄 바탕, 거터 바탕, 글자(+/-, 개수)
    pub diff_add: (Hsla, Hsla, Hsla),
    pub diff_del: (Hsla, Hsla, Hsla),
    /// 달력의 일요일(공휴일)/토요일, 휴가(호박색 — 결과 색 예외 둘 중 하나)
    pub cal_sun: Hsla,
    pub cal_sat: Hsla,
    pub vacation: Hsla,
    /// 분절 선택의 고른 칸처럼 한 단 솟은 면(불투명)
    pub glass_raise: Hsla,
    /// --shadow-sm
    pub shadow_sm: Hsla,
    /// 칩(§3): 단추, 칸, 행 hover 의 테두리 없는 반투명 채움 — 흰 상자 위에서도 회색 판 위에서도 한 단 진하다.
    /// 이름은 유리 시절 그대로 둔다(쓰는 곳 수백 군데). 양 끝 두 칸은 같은 값이다
    pub glass_fill: (Hsla, Hsla),
    pub glass_edge: Hsla,
    /// 손이 닿은 유리(--glass-fill-hover, --glass-edge-hover)
    pub glass_fill_hover: (Hsla, Hsla),
    pub glass_edge_hover: Hsla,
    pub glass_fill_accent: (Hsla, Hsla),
    pub glass_fill_accent_hover: (Hsla, Hsla),
    pub glass_edge_accent: Hsla,
    /// 유리의 빛줄기와 두께 — 상자에는 없다(투명). glass_shadow 의 자리만 남긴다
    pub sheen: Hsla,
    pub sheen_hover: Hsla,
    pub seat_in: Hsla,
    pub seat: Hsla,
    pub seat_hover: Hsla,
}

impl Global for Tokens {}

fn c(v: u32) -> Hsla {
    rgb(v).into()
}

fn a(r: u8, g: u8, b: u8, alpha: f32) -> Hsla {
    Rgba {
        r: r as f32 / 255.,
        g: g as f32 / 255.,
        b: b as f32 / 255.,
        a: alpha,
    }
    .into()
}

const NONE: Hsla = Hsla {
    h: 0.,
    s: 0.,
    l: 0.,
    a: 0.,
};

const LIGHT: fn() -> Tokens = || Tokens {
    dark: false,
    bg: c(0xebebef),
    panel: c(0xf4f4f7),
    box_fill: c(0xffffff),
    surface: c(0xffffff),
    surface_2: c(0xe8e8ea),
    surface_3: c(0xdcdcdf),
    text: c(0x1d1d1f),
    text_2: c(0x6e6e73),
    text_3: c(0x8e8e93),
    border: c(0xe5e5ea),
    border_strong: c(0xd1d1d6),
    primary_bg: c(0x1d1d1f),
    primary_fg: c(0xffffff),
    primary_bg_hover: c(0x3a3a3c),
    danger: c(0xff3b30),
    danger_soft: c(0xfff0ef),
    success: c(0x34c759),
    warning: c(0xff9500),
    success_soft: c(0xe8f8ed),
    success_text: c(0x248a3d),
    danger_text: c(0xd70015),
    diff_add: (c(0xe6f7ec), c(0xd3f0dd), c(0x248a3d)),
    diff_del: (c(0xfdecec), c(0xfadcdc), c(0xd70015)),
    cal_sun: c(0xff3b30),
    cal_sat: c(0x007aff),
    vacation: c(0xc93400),
    glass_raise: c(0xffffff),
    shadow_sm: a(0, 0, 0, 0.12),
    glass_fill: (a(0, 0, 0, 0.05), a(0, 0, 0, 0.05)),
    glass_edge: NONE,
    glass_fill_hover: (a(0, 0, 0, 0.085), a(0, 0, 0, 0.085)),
    glass_edge_hover: NONE,
    glass_fill_accent: (a(0, 0, 0, 0.1), a(0, 0, 0, 0.1)),
    glass_fill_accent_hover: (a(0, 0, 0, 0.14), a(0, 0, 0, 0.14)),
    glass_edge_accent: NONE,
    sheen: NONE,
    sheen_hover: NONE,
    seat_in: NONE,
    seat: NONE,
    seat_hover: NONE,
};

const DARK: fn() -> Tokens = || Tokens {
    dark: true,
    bg: c(0x000000),
    panel: c(0x0d0d0d),
    box_fill: a(255, 255, 255, 0.05),
    surface: c(0x1c1c1e),
    surface_2: c(0x2c2c2e),
    surface_3: c(0x3a3a3c),
    text: c(0xf5f5f7),
    text_2: c(0xaeaeb2),
    text_3: c(0x8e8e93),
    border: c(0x262628),
    border_strong: c(0x38383a),
    primary_bg: c(0xf5f5f7),
    primary_fg: c(0x000000),
    primary_bg_hover: c(0xe5e5ea),
    danger: c(0xff453a),
    danger_soft: c(0x2c1514),
    success: c(0x30d158),
    warning: c(0xff9f0a),
    success_soft: c(0x112a19),
    success_text: c(0x5de38a),
    danger_text: c(0xff6961),
    diff_add: (c(0x13291d), c(0x17331f), c(0x30d158)),
    diff_del: (c(0x2c1618), c(0x3a1a1d), c(0xff453a)),
    cal_sun: c(0xff6961),
    cal_sat: c(0x409cff),
    vacation: c(0xffb340),
    glass_raise: c(0x3a3a3c),
    shadow_sm: a(0, 0, 0, 0.5),
    glass_fill: (a(255, 255, 255, 0.05), a(255, 255, 255, 0.05)),
    glass_edge: NONE,
    glass_fill_hover: (a(255, 255, 255, 0.09), a(255, 255, 255, 0.09)),
    glass_edge_hover: NONE,
    glass_fill_accent: (a(255, 255, 255, 0.12), a(255, 255, 255, 0.12)),
    glass_fill_accent_hover: (a(255, 255, 255, 0.18), a(255, 255, 255, 0.18)),
    glass_edge_accent: NONE,
    sheen: NONE,
    sheen_hover: NONE,
    seat_in: NONE,
    seat: NONE,
    seat_hover: NONE,
};

impl Tokens {
    pub fn get(cx: &App) -> Tokens {
        *cx.global::<Tokens>()
    }

    /// 글자색을 alpha 만큼 — CSS 의 color-mix(in srgb, var(--text) N%, transparent)
    pub fn text_mix(&self, alpha: f32) -> Hsla {
        self.text.opacity(alpha)
    }

    pub fn row_hover(&self) -> Hsla {
        self.text_mix(0.03)
    }

    /// 선택은 채움, 오늘은 링이다. 휴가 라벨이 있는 날은 링으로만 선택을 표시한다.
    pub fn date_mark(
        &self,
        today: bool,
        selected: bool,
        vacation: bool,
    ) -> (Option<Hsla>, Vec<BoxShadow>) {
        let vacation_ring = selected && vacation && !today;
        let fill = (selected && !vacation_ring).then_some(self.glass_fill_accent.0);
        let ring = if today {
            vec![Self::ring(self.text_mix(0.3), 1.5)]
        } else if vacation_ring {
            vec![Self::ring(self.text_3, 1.5)]
        } else {
            Vec::new()
        };
        (fill, ring)
    }

    /// 바깥 테 — CSS 의 0 0 0 Npx color
    pub fn outer_ring(color: Hsla, width: f32) -> BoxShadow {
        BoxShadow {
            color,
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(width),
            inset: false,
        }
    }

    /// 안쪽 테 — CSS 의 inset 0 0 0 Npx color
    pub fn ring(color: Hsla, width: f32) -> BoxShadow {
        BoxShadow {
            color,
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(width),
            inset: true,
        }
    }

    /// 손이 닿은 유리의 겹: 빛줄기(hover) + 두께 + 한 단 들린 그림자(--glass-seat-hover)
    pub fn glass_shadow_hover(&self) -> Vec<BoxShadow> {
        let mut v = self.glass_shadow(true);
        v[2] = BoxShadow {
            color: self.seat_hover,
            offset: point(px(0.), px(2.)),
            blur_radius: px(6.),
            spread_radius: px(0.),
            inset: false,
        };
        v
    }

    /// --shadow: 떠 있는 것(끌고 있는 줄, 메뉴)
    pub fn shadow(&self) -> Vec<BoxShadow> {
        let (far, near) = if self.dark {
            (a(0, 0, 0, 0.6), a(0, 0, 0, 0.45))
        } else {
            (a(24, 24, 27, 0.12), a(24, 24, 27, 0.07))
        };
        let layer = |color, y: f32, blur: f32, spread: f32| BoxShadow {
            color,
            offset: point(px(0.), px(y)),
            blur_radius: px(blur),
            spread_radius: px(spread),
            inset: false,
        };
        vec![layer(far, 10., 30., -8.), layer(near, 4., 10., -4.)]
    }

    /// 유리의 그림자 겹: 빛줄기(sheen 또는 sheen-hover) + 두께(seat). CSS 의 box-shadow 와 같은 순서
    pub fn glass_shadow(&self, bright: bool) -> Vec<BoxShadow> {
        let line = |color, y: f32| BoxShadow {
            color,
            offset: point(px(0.), px(y)),
            blur_radius: px(0.),
            spread_radius: px(0.),
            inset: true,
        };
        vec![
            line(if bright { self.sheen_hover } else { self.sheen }, 0.5),
            line(self.seat_in, -0.5),
            BoxShadow {
                color: self.seat,
                offset: point(px(0.), px(1.)),
                blur_radius: px(2.),
                spread_radius: px(0.),
                inset: false,
            },
        ]
    }
}

/// 자릿수 정렬이 필요한 숫자(개수, 시각, 퍼센트) — 앱 글꼴(Apple SD Gothic Neo)엔 고정폭 숫자가 없어
/// 숫자 자리만 시스템 글꼴의 tnum 으로 그린다(DESIGN §2.5)
pub trait TabularNums: Styled + Sized {
    fn tabular_nums(self) -> Self {
        self.font_family(".SystemUIFont")
            .font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
    }
}

impl<E: Styled> TabularNums for E {}

/// 토큰을 바꾸고 gpui-component 테마에도 옮긴다. pref 는 지금 앱의 til.theme — "light", "dark", 없으면 macOS 화면 모드
pub fn apply(pref: Option<&str>, appearance: WindowAppearance, cx: &mut App) {
    let dark = match pref {
        Some("dark") => true,
        Some("light") => false,
        _ => matches!(
            appearance,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    };
    let t = if dark { DARK() } else { LIGHT() };
    cx.set_global(t);
    Theme::change(
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        None,
        cx,
    );
    Theme::update(cx, |theme| {
        // --font 의 첫 두 칸(Pretendard)은 깔려 있지 않으면 건너뛴다 — 지금 앱이 실제로 그리는 글꼴이 이것이다
        theme.font_family = "Apple SD Gothic Neo".into();
        let k = &mut theme.colors;
        k.background = t.surface;
        k.foreground = t.text;
        k.border = t.border;
        k.input = t.border_strong;
        k.ring = t.text_3;
        k.muted = t.surface_2;
        k.muted_foreground = t.text_3;
        k.accent = t.surface_2;
        k.accent_foreground = t.text;
        k.secondary = t.surface_2;
        k.secondary_foreground = t.text;
        k.popover = t.surface;
        k.popover_foreground = t.text;
        k.primary = t.primary_bg;
        k.primary_foreground = t.primary_fg;
        k.primary_hover = t.primary_bg_hover;
        k.danger = t.danger;
        k.success = t.success;
        k.warning = t.warning;
        k.link = t.text;
        k.caret = t.text;
        k.selection = a(128, 128, 140, 0.28);
    });
}

#[test]
fn today_and_selection_are_independent_in_both_themes() {
    for k in [LIGHT(), DARK()] {
        let (today, ring) = k.date_mark(true, false, false);
        assert!(today.is_none());
        assert_eq!(ring.len(), 1);
        let (selected, plain) = k.date_mark(false, true, false);
        assert!(selected.is_some() && plain.is_empty());
        for vacation in [true, false] {
            let (fill, outline) = k.date_mark(true, true, vacation);
            assert_eq!(fill, selected);
            assert_eq!(outline.len(), 1);
            assert_eq!(outline[0].color, ring[0].color);
        }
        let (fill, outline) = k.date_mark(false, true, true);
        assert!(fill.is_none() && outline.len() == 1);
        assert!(k.row_hover().a < k.glass_fill.0.a);
        assert!(k.glass_fill.0.a < k.glass_fill_accent.0.a);
    }
}
