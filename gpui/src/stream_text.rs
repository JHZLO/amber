// 흐르는 답(Streaming reply) — designbookmark Streaming reply(.claude/DESIGN.md §9.22). AI 글이 흘러 들어올 때 새 단어가
// 하나씩 제 스프링(340/26)으로 드러난다. 한 덩어리에 여러 단어가 오면 0.07초씩(원본의 단어 간격) 늦게, 다만 덩어리
// 하나가 0.35초 넘게 밀리지 않게 한다(실제 흐름보다 글이 늦어 보이면 안 된다).
// GPUI 엔 글자마다 옮기기와 흐림이 없어 원본의 6px 떠오름과 흐림 4px 은 빼고 드러남(불투명도)만 옮겼다.
//
//   div().child(stream_text::text("report-stream", &stream, k.text, reduce))

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::time::Instant;

use gpui_kit::*;

use crate::motion;

const STEP: f32 = 0.07;
const MAX_LAG: f32 = 0.35;

struct State {
    seen: usize,
    words: Vec<(Range<usize>, Instant)>,
}

thread_local! {
    static STATES: RefCell<HashMap<String, State>> = RefCell::default();
}

/// 새로 온 부분의 단어 범위(공백으로 나눈다)
fn words_in(text: &str, from: usize) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, ch) in text[from..].char_indices() {
        let i = from + i;
        match (ch.is_whitespace(), start) {
            (false, None) => start = Some(i),
            (true, Some(s)) => {
                out.push(s..i);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push(s..text.len());
    }
    out
}

pub fn text(key: &str, text: &str, color: Hsla, reduce: bool) -> AnyElement {
    if reduce {
        return text.to_string().into_any_element();
    }
    let now = Instant::now();
    let highlights: Vec<(Range<usize>, HighlightStyle)> = STATES.with(|m| {
        let mut m = m.borrow_mut();
        let st = m.entry(key.to_string()).or_insert(State {
            seen: text.len(),
            words: Vec::new(),
        });
        // 새 실행(글이 줄었다) — 처음부터
        if text.len() < st.seen || !text.is_char_boundary(st.seen) {
            st.seen = 0;
            st.words.clear();
        }
        if text.len() > st.seen {
            for (j, w) in words_in(text, st.seen).into_iter().enumerate() {
                let lag = (j as f32 * STEP).min(MAX_LAG);
                st.words
                    .push((w, now + std::time::Duration::from_secs_f32(lag)));
            }
            st.seen = text.len();
        }
        st.words
            .retain(|(_, at)| now.saturating_duration_since(*at).as_secs_f32() < 0.6 || *at > now);
        st.words
            .iter()
            .filter_map(|(r, at)| {
                let t = if *at > now {
                    0.
                } else {
                    now.duration_since(*at).as_secs_f32()
                };
                let v = motion::spring_at(t, 340., 26.).clamp(0., 1.);
                (v < 0.999).then(|| {
                    (
                        r.clone(),
                        HighlightStyle {
                            color: Some(color.opacity(v)),
                            ..Default::default()
                        },
                    )
                })
            })
            .collect()
    });
    let moving = !highlights.is_empty();
    div()
        .child(StyledText::new(text.to_string()).with_highlights(highlights))
        .children(motion::frames(moving))
        .into_any_element()
}
