// 녹아 바뀌는 제목 — 탭을 바꾸면 왼쪽 위 제목이 다음 이름으로 녹아 넘어간다(.claude/DESIGN.md §8.24). designbookmark 의
// Goo morph 를 GPUI 로 옮겼다: 나가는 글자는 점점 흐려지고 들어오는 글자는 선명해지며, 두 흐림이 겹친 자리에 알파 문턱을
// 걸어 하나의 액체 모양으로 붙는다. 문턱은 녹는 동안에만 건다(쉬는 글자는 부드러운 가장자리 그대로).
// GPUI 엔 글자 흐림, 알파 문턱 필터가 없어 녹는 프레임만 resvg 로 굽는다(feGaussianBlur + feColorMatrix — 원본과 같은 식).
// 시간은 원본 그대로 1.05초, smoothstep. 흐림 = min(8/f - 8, …), 불투명도 = f^0.4. 내용은 탭을 누르는 즉시 바뀌고
// 제목만 녹는다(기다리게 하지 않는다). 움직임 줄이기면 바로 바뀐다.
//
//   self.goo.start(old_title, new_title);              // 탭을 바꿀 때
//   self.goo.title("app-title", title, k, reduce)      // 그릴 때 — 쉬면 그냥 글자

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::theme::Tokens;

pub const MELT: f32 = 1.05;
/// 흐림이 번질 여백(굽는 판이 글자 상자보다 이만큼 넓다)
const PAD: f32 = 28.;
/// 이보다 크게 흐린 글자는 문턱에 다 걸려 안 보인다 — 굽는 비용만 는다
const BLUR_MAX: f32 = 24.;
/// 원본의 흐림 값은 64px 글자에 맞춘 것 — 글자 크기에 비례해 줄인다(안 줄이면 문턱에 다 걸려 녹는 동안 비어 보인다).
/// 15px 제목은 획이 얇아 같은 비율이면 한가운데서 거의 다 사라진다 — 흐림을 1.5 배로 키우고 문턱을 110 으로 낮춰
/// 글자가 덩어리로 녹았다가 붙는 모양이 15px 에서도 보이게 한다(원본 64px 은 140)
const DESIGN_SIZE: f32 = 64.;
const SMALL_TEXT: f32 = 1.5;
/// 문턱: A' = 255 * A − 110 (원본은 140 — 위 SMALL_TEXT 참고)
const THRESHOLD: &str = "1 0 0 0 0  0 1 0 0 0  0 0 1 0 0  0 0 0 255 -110";
const FONT: &str = "Apple SD Gothic Neo";

#[derive(Default)]
pub struct Goo {
    morph: Option<(String, String, Instant)>,
    /// 지난 프레임에 그린 그림 — 다음 프레임에 아틀라스에서 내린다(그린 그 프레임엔 아직 쓰인다)
    shown: Rc<RefCell<Option<Arc<RenderImage>>>>,
}

fn smoothstep(x: f32) -> f32 {
    x * x * (3. - 2. * x)
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn hex(c: Hsla) -> String {
    let r = Rgba::from(c);
    let b = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    format!("#{:02x}{:02x}{:02x}", b(r.r), b(r.g), b(r.b))
}

/// 한 글자(나가는 쪽 1−f, 들어오는 쪽 f)의 흐림, 불투명도 — 원본 look() 을 글자 크기에 맞춘 것
fn look(f: f32, size: f32) -> (f32, f32) {
    let blur = if f >= 1. {
        0.
    } else {
        let scale = size / DESIGN_SIZE;
        let scale = if size < DESIGN_SIZE {
            scale * SMALL_TEXT
        } else {
            scale
        };
        ((8. / f.max(1e-3) - 8.) * scale).min(BLUR_MAX)
    };
    (blur, f.max(0.).powf(0.4))
}

/// 녹는 한 장면(f = 0..1, smoothstep 뒤)의 SVG — 판 크기 w×h, 글자 기준선 y
pub fn frame_svg(
    from: &str,
    to: &str,
    f: f32,
    w: f32,
    h: f32,
    baseline: f32,
    size: f32,
    color: &str,
) -> String {
    let text = |id: &str, s: &str, g: f32| {
        let (blur, op) = look(g, size);
        let filter = if blur > 0.01 {
            format!(" filter=\"url(#{id})\"")
        } else {
            String::new()
        };
        format!(
            "<filter id=\"{id}\" filterUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\">\
             <feGaussianBlur stdDeviation=\"{blur:.2}\"/></filter>\
             <text x=\"{PAD}\" y=\"{baseline:.2}\" font-family=\"{FONT}\" font-weight=\"700\" font-size=\"{size}\" \
             fill=\"{color}\" opacity=\"{op:.3}\"{filter}>{}</text>",
            escape(s)
        )
    };
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\
         <filter id=\"melt\" filterUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\">\
         <feColorMatrix type=\"matrix\" values=\"{THRESHOLD}\"/></filter>\
         <g filter=\"url(#melt)\">{}{}</g></svg>",
        text("a", from, 1. - f),
        text("b", to, f)
    )
}

impl Goo {
    /// 탭을 바꿀 때 — 같은 이름이면 녹이지 않는다. 녹는 중이면 지금 보이는 쪽(가던 이름)에서 다시 시작한다
    pub fn start(&mut self, from: String, to: String) {
        if from != to {
            self.morph = Some((from, to, Instant::now()));
        }
    }

    fn melting(&self, reduce: bool) -> Option<(String, String, f32)> {
        let (from, to, at) = self.morph.as_ref()?;
        let t = at.elapsed().as_secs_f32() / MELT;
        (!reduce && t < 1.).then(|| (from.clone(), to.clone(), smoothstep(t.clamp(0., 1.))))
    }

    /// 제목 — 쉬면 글자 그대로, 녹는 중이면 같은 자리에 구운 장면을 덮는다(글자는 자리만 잡고 투명하게)
    pub fn title(
        &self,
        id: &'static str,
        title: String,
        k: &Tokens,
        size: f32,
        reduce: bool,
    ) -> Div {
        let melting = self.melting(reduce);
        let shown = self.shown.clone();
        let color = hex(k.text);
        let el = div()
            .id(id)
            .when(melting.is_some(), |d| d.text_color(transparent_black()))
            .child(title)
            .into_any_element();
        let overlay = match melting {
            Some((from, to, f)) => canvas(
                |_, _, _| {},
                move |b, _, window, _| {
                    let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                    // 기준선은 GPUI 가 이 자리에 글자를 놓는 식 그대로 — 녹기 전후에 글자가 튀지 않게
                    let style = window.text_style();
                    let run = style.to_run(to.len());
                    let line =
                        window
                            .text_system()
                            .shape_line(to.clone().into(), px(size), &[run], None);
                    let inner = h - 2. * PAD;
                    let (asc, desc) = (f32::from(line.ascent), f32::from(line.descent));
                    let baseline = PAD + (inner - asc - desc) / 2. + asc;
                    let svg = frame_svg(&from, &to, f, w, h, baseline, size, &color);
                    let image = crate::figure::parse(&svg, &color)
                        .and_then(|tree| crate::figure::raster(&tree, (0., 0., w, h), 2., false));
                    if let Ok(image) = image {
                        let _ =
                            window.paint_image(b, b, Corners::default(), image.clone(), 0, false);
                        if let Some(old) = shown.borrow_mut().replace(image) {
                            let _ = window.drop_image(old);
                        }
                    }
                    window.request_animation_frame();
                },
            )
            .absolute()
            .top(px(-PAD))
            .bottom(px(-PAD))
            .left(px(-PAD))
            .w(px(320.))
            .into_any_element(),
            // 다 녹았으면 마지막 장면을 아틀라스에서 내린다
            None => canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    if let Some(old) = shown.borrow_mut().take() {
                        let _ = window.drop_image(old);
                    }
                },
            )
            .absolute()
            .size_0()
            .into_any_element(),
        };
        div()
            .relative()
            .text_size(px(size))
            .font_weight(FontWeight::BOLD)
            .child(el)
            .child(overlay)
    }
}

#[cfg(test)]
mod tests {
    // super::* 는 gpui_kit 의 test 매크로까지 끌어와 #[test] 를 가린다
    use super::{frame_svg, look, smoothstep};

    #[test]
    fn the_outgoing_word_blurs_away_as_the_incoming_one_sharpens() {
        assert_eq!(look(1., 64.), (0., 1.));
        let (blur, op) = look(0.5, 64.);
        assert!(
            (blur - 8.).abs() < 1e-4 && op < 1. && op > 0.5,
            "원본 크기에선 원본 값"
        );
        assert!(
            (look(0.5, 16.).0 - 2. * 1.5).abs() < 1e-4,
            "작은 글자엔 비례해 작게(얇은 획이 사라지지 않게 1.5 배)"
        );
        assert!(look(0.01, 64.).0 <= 24., "흐림은 상한까지만");
        assert_eq!(smoothstep(0.), 0.);
        assert_eq!(smoothstep(1.), 1.);
    }

    #[test]
    fn a_frame_fuses_both_words_under_one_threshold() {
        let svg = frame_svg(
            "To-dos",
            "Notes & <ERD>",
            0.4,
            320.,
            70.,
            40.,
            15.,
            "#ffffff",
        );
        assert!(svg.contains("0 0 0 255 -110"));
        assert!(svg.contains("Notes &amp; &lt;ERD&gt;"));
        assert_eq!(svg.matches("<text").count(), 2);
        assert!(svg.contains("filter=\"url(#melt)\""));
        assert!(
            crate::figure::parse(&svg, "#ffffff").is_ok(),
            "resvg 가 읽는다"
        );
    }
}
