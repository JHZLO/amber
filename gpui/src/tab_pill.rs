// 늘어나는 알약(Tab pill) — designbookmark Tab pill(.claude/DESIGN.md §8.10). 고른 칸 표시가 두 모서리 스프링으로
// 옮겨 간다: 가는 쪽 모서리는 단단하게(900/48), 뒤 모서리는 무르게(420/32) — 새 칸 쪽으로 늘어났다가 꼬리를 당긴다.
// 원본(620/40 + 170/19)은 짧은 가로 탭 값이라 세로 레일을 길게 옮기면 꼬리가 늦어 "탭 이동이 느리다"(2026-12-01)는
// 말을 들었다 — 같은 감쇠비(약 0.8)로 강성만 올려 늘어나는 모양은 두고 빨리 가라앉게 했다.
// 세로 목록(왼쪽 레일, 설정 목록)에 쓴다. 칸은 motion::measure(key, i) 로 자리를 적고 바탕을 칠하지 않는다.
//
//   div().relative().child(tab_pill::pill("rail", active, skin, reduce))
//       .children(items.map(|(i, ..)| div().relative().child(motion::measure("rail", i)) ...))

use gpui_kit::*;

use crate::motion::{self, Skin};

/// 알약 — 부모(relative)를 덮는 빈 캔버스. 칸들보다 먼저(뒤에) 놓는다
pub fn pill(key: &'static str, active: usize, skin: Skin, reduce: bool) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let Some(item) = motion::bounds(key, active) else {
                return;
            };
            let base = b.origin.y;
            let (top, bottom) = motion::edges(
                key,
                f32::from(item.top() - base),
                f32::from(item.bottom() - base),
                (900., 48.),
                (420., 32.),
                reduce,
            );
            skin.paint(
                Bounds::new(
                    point(item.left(), base + px(top.x)),
                    size(item.size.width, px((bottom.x - top.x).max(0.))),
                ),
                window,
            );
            if top.moving || bottom.moving {
                window.request_animation_frame();
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
