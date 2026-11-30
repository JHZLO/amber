// 늘어나는 알약(Tab pill) — designbookmark Tab pill(.claude/DESIGN.md §9.10). 고른 칸 표시가 두 모서리 스프링으로
// 옮겨 간다: 가는 쪽 모서리는 단단하게(620/40), 뒤 모서리는 무르게(170/19) — 새 칸 쪽으로 늘어났다가 꼬리를 당긴다.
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
                (620., 40.),
                (170., 19.),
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
