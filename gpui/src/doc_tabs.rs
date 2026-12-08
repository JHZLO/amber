// 열린 문서 탭 — 노트, 다이어그램, ERD 에서 왼쪽 트리로 연 것이 판 위에 탭으로 쌓인다.
// 탭을 누르면 트리를 누른 것과 같은 길로 연다(저장 안 한 편집은 그 길이 먼저 묻는다). X 는 닫기.
// 고른 탭은 글자색과 아래 밑줄로만 말한다(채움, 왼쪽 막대 없이). 고르지 않은 탭의 X 는 손이 닿을 때만.
// 탭을 끌면 복제본이 잡은 자리 그대로 커서를 따라오고, 다른 탭 위에 놓으면 그 자리로 옮긴다.

use std::rc::Rc;

use amber_gpui::i18n::t;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::assets::icon;
use crate::day_card::Tag;
use crate::theme::Tokens;
use crate::tip::tip;

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// 끌고 있는 탭 — 같은 줄(key) 안에서만 놓인다
#[derive(Clone)]
pub(crate) struct TabGrab {
    key: &'static str,
    from: usize,
}

/// 커서를 따라오는 탭 복제본
struct TabGhost {
    label: String,
    bg: Hsla,
    text: Hsla,
}

impl Render for TabGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .h(px(38.))
            .px(px(14.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .bg(self.bg)
            .shadow(vec![BoxShadow {
                color: hsla(0., 0., 0., 0.18),
                offset: point(px(0.), px(6.)),
                blur_radius: px(18.),
                spread_radius: px(0.),
                inset: false,
            }])
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.text)
            .whitespace_nowrap()
            .child(self.label.clone())
    }
}

pub(crate) struct Tab {
    pub label: String,
    pub tip: String,
    pub active: bool,
    pub open: Click,
    pub close: Click,
}

/// 연 문서를 탭 끝에 붙인다(이미 있으면 그 자리 그대로)
pub(crate) fn remember<T: PartialEq>(tabs: &mut Vec<T>, item: T) {
    if !tabs.contains(&item) {
        tabs.push(item);
    }
}

/// 닫은 탭 자리에서 다음에 열 것 — 오른쪽, 없으면 왼쪽(지운 뒤의 목록과 지운 자리)
pub(crate) fn neighbor<T: Clone>(tabs: &[T], removed_at: usize) -> Option<T> {
    tabs.get(removed_at).or(tabs.last()).cloned()
}

/// 끌어 놓은 탭을 놓인 탭 자리로 — 사이 탭은 한 칸씩 비켜난다
pub(crate) fn move_tab<T>(tabs: &mut Vec<T>, from: usize, to: usize) {
    if from != to && from < tabs.len() && to < tabs.len() {
        let tab = tabs.remove(from);
        tabs.insert(to, tab);
    }
}

/// 탭 줄 — key 는 줄의 태그, 탭은 `{key}-{i}`, X 는 `{key}-x-{i}`. 넘치면 옆으로 굴린다.
/// on_move 는 끌어 놓은 (원래 자리, 놓인 자리)
pub(crate) fn strip(
    key: &'static str,
    tabs: Vec<Tab>,
    on_move: impl Fn(&(usize, usize), &mut Window, &mut App) + 'static,
    k: &Tokens,
) -> Stateful<Div> {
    let (text, text_2, hover_bg, ghost_bg) = (k.text, k.text_2, k.text_mix(0.07), k.surface);
    let on_move = Rc::new(on_move);
    div()
        .id(key)
        .tag(key)
        .flex_none()
        .h(px(38.))
        .px(px(6.))
        .flex()
        .items_center()
        .overflow_x_scroll()
        .border_b_1()
        .border_color(k.border)
        .children(tabs.into_iter().enumerate().map(move |(i, tab)| {
            let group = SharedString::from(format!("{key}-{i}"));
            let Tab {
                label,
                tip: full,
                active,
                open,
                close,
            } = tab;
            div()
                .id(group.clone())
                .tag(format!("{key}-{i}"))
                .group(group.clone())
                .relative()
                .flex_none()
                .h_full()
                .flex()
                .items_center()
                .gap(px(6.))
                .pl(px(14.))
                .pr(px(8.))
                .text_size(px(13.))
                .cursor_pointer()
                .tooltip(tip(full))
                .on_drag(TabGrab { key, from: i }, {
                    let label = label.clone();
                    move |_, _, _, cx| {
                        cx.new(|_| TabGhost {
                            label: label.clone(),
                            bg: ghost_bg,
                            text,
                        })
                    }
                })
                .drag_over::<TabGrab>(move |s, g, _, _| {
                    if g.key == key && g.from != i {
                        s.bg(hover_bg)
                    } else {
                        s
                    }
                })
                .on_drop({
                    let on_move = on_move.clone();
                    move |g: &TabGrab, window, cx| {
                        if g.key == key {
                            on_move(&(g.from, i), window, cx);
                        }
                    }
                })
                .map(|d| {
                    if active {
                        d.text_color(text).font_weight(FontWeight::SEMIBOLD)
                    } else {
                        d.text_color(text_2).hover(move |s| s.text_color(text))
                    }
                })
                .child(
                    div()
                        .max_w(px(200.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(label),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("{key}-x-{i}")))
                        .tag(format!("{key}-x-{i}"))
                        .size(px(18.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .when(!active, |d| {
                            d.opacity(0.).group_hover(group.clone(), |s| s.opacity(1.))
                        })
                        .hover(move |s| s.bg(hover_bg))
                        .tooltip(tip(t("common.close")))
                        .child(icon("x", 12.).text_color(text_2))
                        .on_click(move |e, window, cx| {
                            cx.stop_propagation();
                            close(e, window, cx);
                        }),
                )
                .when(active, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(10.))
                            .right(px(10.))
                            .bottom_0()
                            .h(px(2.))
                            .rounded(px(1.))
                            .bg(text),
                    )
                })
                .on_click(move |e, window, cx| open(e, window, cx))
        }))
}

#[cfg(test)]
mod tests {
    use super::{move_tab, neighbor, remember};

    #[test]
    fn a_dragged_tab_takes_the_slot_it_lands_on() {
        let mut tabs = vec!["a", "b", "c"];
        move_tab(&mut tabs, 0, 2);
        assert_eq!(tabs, ["b", "c", "a"]);
        move_tab(&mut tabs, 2, 0);
        assert_eq!(tabs, ["a", "b", "c"]);
        move_tab(&mut tabs, 1, 5);
        assert_eq!(tabs, ["a", "b", "c"], "없는 자리는 그대로");
    }

    #[test]
    fn closing_moves_to_the_right_tab_then_the_left() {
        let mut tabs = vec!["a", "b", "c"];
        remember(&mut tabs, "b");
        assert_eq!(tabs, ["a", "b", "c"], "있는 것은 다시 붙이지 않는다");
        tabs.remove(1);
        assert_eq!(neighbor(&tabs, 1), Some("c"));
        tabs.remove(1);
        assert_eq!(neighbor(&tabs, 1), Some("a"), "끝 탭이면 왼쪽");
        tabs.remove(0);
        assert_eq!(neighbor(&tabs, 0), None);
    }
}
