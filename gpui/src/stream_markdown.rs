// 일간 리포트와 필기노트의 작성 중 미리보기. 완성본은 기존 마크다운 보기와 저장 경로가 맡는다.
use std::ops::Range;
use std::time::{Duration, Instant};

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use pulldown_cmark::{Event, HeadingLevel, Parser, Tag as MdTag, TagEnd};

use crate::assets::icon;
use crate::motion;
use crate::theme::Tokens;

#[derive(Default)]
pub(super) struct Draft {
    source: String,
    fence: Option<(char, usize, Kind)>,
    open: usize,
    lines: Vec<Line>,
}

#[derive(Clone, Copy)]
enum Document {
    Note,
    Report,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Section,
    Subheading,
    Code,
    Figure,
    Task,
    Quote,
    Bullet,
    Body,
}

struct Line {
    start: usize,
    kind: Kind,
    label: Option<SharedString>,
    text: SharedString,
    bold: Vec<Range<usize>>,
    // 같은 시각에 나타나는 글자들은 한 번에 칠한다. 바이트는 마크다운을 걷어낸 본문 기준이다.
    arrivals: Vec<(usize, Instant)>,
}

const FADE: f32 = 0.355;

impl Draft {
    pub(super) fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub(super) fn update_report(&mut self, raw: &str, now: Instant) {
        if raw.len() == self.source.len() {
            return;
        }
        if !raw.starts_with(&self.source) {
            *self = Self::default();
        }
        // 도구를 호출하기 전의 설명은 보고서가 아니다. CLI 가 줄바꿈 없이 첫 제목을 붙이기도 한다.
        if self.lines.is_empty() {
            let Some(i) = raw.find("# ") else { return };
            self.open = raw[..i].trim_end_matches('#').len();
        }
        self.parse(raw, now, Document::Report);
    }

    pub(super) fn update_note(&mut self, raw: &str, now: Instant) -> bool {
        if raw == self.source {
            return false;
        }
        // 노트는 절 파일들을 합친 전체 본문이 온다. 같은 길이의 교체나 앞 절의 삽입도 반영한다.
        if !raw.starts_with(&self.source) {
            self.source.clear();
            self.open = 0;
            self.fence = None;
        }
        self.parse(raw, now, Document::Note);
        true
    }

    fn parse(&mut self, raw: &str, now: Instant, document: Document) {
        let batch = &raw[self.source.len()..];
        let batch_len = batch.chars().count();
        self.source.push_str(batch);
        let kept = self.lines.partition_point(|line| line.start < self.open);
        let mut previous = self.lines.split_off(kept).into_iter();
        // 받은 양에 맞춰 간격을 줄이고, 같은 프레임에 보일 글자는 한 구간으로 묶는다.
        let step = (0.095 / batch_len.max(1) as f32).min(0.039);
        let mut delay = 0.;
        for chunk in raw[self.open..].split_inclusive('\n') {
            let start = self.open;
            let mut fence = self.fence;
            let line = match document {
                Document::Note => Line::note(start, chunk.trim_end(), &mut fence),
                Document::Report => Line::parse(start, chunk.trim(), Kind::Task),
            };
            if chunk.ends_with('\n') {
                self.open += chunk.len();
                self.fence = fence;
            }
            let Some(mut line) = line else { continue };
            let mut known = 0;
            if let Some(old) = previous.next() {
                known = old
                    .text
                    .chars()
                    .zip(line.text.chars())
                    .take_while(|(a, b)| a == b)
                    .map(|(ch, _)| ch.len_utf8())
                    .sum();
                line.arrivals = old.arrivals;
                line.arrivals.retain(|(byte, _)| *byte < known);
            }
            for (offset, ch) in line.text[known..].char_indices() {
                let at = now + Duration::from_secs_f32(delay);
                if line.arrivals.last().is_none_or(|(_, last)| {
                    at.saturating_duration_since(*last) >= Duration::from_millis(8)
                }) {
                    line.arrivals.push((known + offset, at));
                }
                delay = (delay
                    + if ch.is_whitespace() {
                        step.min(0.016)
                    } else {
                        step
                    })
                .min(0.095);
            }
            self.lines.push(line);
        }
    }

    pub(super) fn view(&self, k: &Tokens, reduce: bool) -> Div {
        let now = Instant::now();
        let mut moving = false;
        let mut body = div().flex().flex_col().flex_none().w_full();
        for (i, line) in self.lines.iter().enumerate() {
            let section = line.kind == Kind::Section;
            let normal = if section {
                k.text
            } else if line.kind == Kind::Quote {
                k.text_2
            } else {
                k.text_mix(0.84)
            };
            let bold = line.bold.iter().map(|range| {
                (
                    range.clone(),
                    HighlightStyle {
                        font_weight: Some(FontWeight::SEMIBOLD),
                        color: Some(k.text),
                        ..Default::default()
                    },
                )
            });
            let text = StyledText::new(line.text.clone());
            let active = !reduce
                && line
                    .arrivals
                    .last()
                    .is_some_and(|(_, at)| now.saturating_duration_since(*at).as_secs_f32() < FADE);
            let text = if active {
                moving = true;
                text.with_highlights(combine_highlights(bold, line.fades(now, k.text)))
            } else {
                text.with_highlights(bold)
            };
            let mut row = div()
                .flex()
                .flex_none()
                .w_full()
                .items_start()
                .text_color(normal)
                .text_size(px(13.5))
                .font_weight(FontWeight::NORMAL)
                .line_height(relative(1.76))
                .when(i > 0, |d| d.mt(px(if section { 20. } else { 6. })));
            row = match line.kind {
                Kind::Section => row
                    .text_size(px(14.5))
                    .font_weight(FontWeight::BOLD)
                    .line_height(relative(1.48))
                    .gap(px(9.))
                    .child(
                        div()
                            .flex_none()
                            .mt(px(4.))
                            .h(px(14.))
                            .w(px(3.))
                            .rounded_full()
                            .bg(k.text),
                    ),
                Kind::Subheading => row
                    .mt(px(if i == 0 { 0. } else { 12. }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(k.text),
                Kind::Code => row
                    .mt_0()
                    .font_family(crate::markdown::MONO)
                    .text_size(px(12.5))
                    .line_height(relative(1.55)),
                Kind::Figure => row
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(12.))
                    .text_color(k.text_2)
                    .child(icon("workflow", 13.).text_color(k.text_2)),
                Kind::Task => row.gap(px(9.)).child(
                    div()
                        .flex_none()
                        .mt(px(4.))
                        .size(px(15.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .border_1()
                        .border_color(k.text_2)
                        .child(icon("check", 10.).text_color(k.text_2)),
                ),
                Kind::Quote => row
                    .ml(px(1.))
                    .border_l(px(2.))
                    .border_color(k.border_strong)
                    .pl(px(12.)),
                Kind::Bullet => row.gap(px(9.)).pl(px(3.)).child(
                    div()
                        .flex_none()
                        .mt(px(10.))
                        .size(px(4.))
                        .rounded_full()
                        .bg(k.text_2),
                ),
                Kind::Body => row,
            };
            let row = row.when_some(line.label.clone(), |d, label| {
                d.child(
                    div()
                        .flex_none()
                        .min_w(px(50.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(k.text)
                        .child(label),
                )
            });
            body = body.child(row.child(div().flex_1().min_w_0().child(text)));
        }
        body.children(motion::frames(moving))
    }
}

impl Line {
    fn note(start: usize, raw: &str, fence: &mut Option<(char, usize, Kind)>) -> Option<Self> {
        let marker = crate::note::fence(raw);
        let (kind, text) = if let Some((ch, len, kind)) = *fence {
            if marker.is_some_and(|(c, n, info)| c == ch && n >= len && info.is_empty()) {
                *fence = None;
                return None;
            }
            if kind == Kind::Figure {
                return None;
            }
            (Kind::Code, raw)
        } else if let Some((ch, len, info)) = marker {
            // 그림 원문은 수천 자일 수 있다. 실제 그림은 작성이 끝나면 검토 화면에서 그린다.
            let name = match info {
                "svg" => "SVG",
                "mermaid" => "Mermaid",
                _ => {
                    *fence = Some((ch, len, Kind::Code));
                    return None;
                }
            };
            *fence = Some((ch, len, Kind::Figure));
            (Kind::Figure, name)
        } else {
            return Self::parse(start, raw.trim(), Kind::Subheading);
        };
        Some(Self {
            start,
            kind,
            label: None,
            text: text.to_owned().into(),
            bold: Vec::new(),
            arrivals: Vec::new(),
        })
    }

    fn parse(start: usize, raw: &str, subheading: Kind) -> Option<Self> {
        if raw.is_empty() {
            return None;
        }
        let mut kind = Kind::Body;
        let mut label = None;
        let mut text = String::new();
        let mut bold = Vec::new();
        let mut strong = None;
        // 아직 닫히지 않은 강조나 링크 주소가 다음 조각이 올 때까지 보이지 않도록 한다.
        let partial;
        let raw = if raw
            .rsplit_once("](")
            .is_some_and(|(_, url)| !url.contains(')'))
        {
            partial = format!("{raw})");
            &partial
        } else {
            raw
        };
        let closed;
        let raw = if let Some(prefix) = raw
            .strip_suffix("**")
            .filter(|p| p.matches("**").count() % 2 == 0)
        {
            prefix
        } else if raw.matches("**").count() % 2 == 1 {
            closed = format!("{raw}**");
            &closed
        } else {
            raw
        };
        for event in Parser::new(raw) {
            match event {
                Event::Start(MdTag::Heading { level, .. }) => {
                    kind = if level == HeadingLevel::H1 {
                        Kind::Section
                    } else {
                        subheading
                    };
                }
                Event::Start(MdTag::BlockQuote(_)) => kind = Kind::Quote,
                Event::Start(MdTag::Item) => kind = Kind::Bullet,
                Event::Start(MdTag::Strong) => strong = Some(text.len()),
                Event::End(TagEnd::Strong) => {
                    if let Some(from) = strong.take() {
                        bold.push(from..text.len());
                    }
                }
                Event::Text(s) | Event::Code(s) => text.push_str(&s),
                _ => {}
            }
        }
        if text.is_empty() {
            return None;
        }
        if kind == Kind::Task && bold.is_empty() {
            // 짧은 분류명이 실제로 있을 때만 설명의 시작 위치를 맞춘다.
            if let Some((name, detail)) = text
                .split_once(" — ")
                .filter(|(name, _)| name.chars().count() <= 6)
            {
                label = Some(SharedString::from(name.to_owned()));
                text = detail.to_owned();
            } else {
                bold.push(0..text.len());
            }
        }
        Some(Self {
            start,
            kind,
            label,
            text: text.into(),
            bold,
            arrivals: Vec::new(),
        })
    }

    fn fades(
        &self,
        now: Instant,
        ink: Hsla,
    ) -> impl Iterator<Item = (Range<usize>, HighlightStyle)> + '_ {
        let first = self
            .arrivals
            .partition_point(|(_, at)| now.saturating_duration_since(*at).as_secs_f32() >= FADE);
        self.arrivals
            .iter()
            .enumerate()
            .skip(first)
            .map(move |(i, &(start, at))| {
                let end = self
                    .arrivals
                    .get(i + 1)
                    .map_or(self.text.len(), |&(b, _)| b);
                let t = now.saturating_duration_since(at).as_secs_f32() / FADE;
                // GPUI 는 강조색을 원래 글자색과 섞는다. 투명도는 fade_out 으로 따로 준다.
                let appear = (t / 0.65).min(1.);
                let settle = ((t - 0.65) / 0.35).max(0.);
                (
                    start..end,
                    HighlightStyle {
                        color: Some(ink.opacity(1. - settle)),
                        fade_out: Some(1. - appear * appear * (3. - 2. * appear)),
                        ..Default::default()
                    },
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{Draft, Kind};
    use std::time::{Duration, Instant};

    #[test]
    fn notes_keep_the_intro_and_refresh_changed_sections_of_the_same_size() {
        let mut draft = Draft::default();
        let now = Instant::now();
        let first = "서문\n\n# 큰 제목\n## 작은 제목\n옛 문장";
        assert!(draft.update_note(first, now));
        let before = draft.lines[0].arrivals.clone();
        assert!(!draft.update_note(first, now));
        let later = now + Duration::from_secs(1);
        let changed = first.replace("옛", "새");
        assert!(draft.update_note(&changed, later));
        assert_eq!(draft.lines[0].text.as_ref(), "서문");
        assert_eq!(draft.lines[0].arrivals, before);
        assert_eq!(draft.lines[1].kind, Kind::Section);
        assert_eq!(draft.lines[2].kind, Kind::Subheading);
        assert_eq!(draft.lines[3].text.as_ref(), "새 문장");
        assert_eq!(draft.lines[3].arrivals[0].1, later);
        draft.update_note("서문", later);
        assert_eq!(draft.lines.len(), 1);
        draft.update_note("", later);
        assert!(draft.is_empty());
    }

    #[test]
    fn note_fences_keep_code_literal_and_hide_diagram_source() {
        let mut draft = Draft::default();
        let now = Instant::now();
        draft.update_note("```sv", now);
        let raw = "```svg\n<svg>\n  ...\n</svg>\n```\n~~~sh\n  # comment\n~~~\n글";
        draft.update_note(raw, now);
        let lines: Vec<_> = draft
            .lines
            .iter()
            .map(|l| (l.kind, l.text.as_ref()))
            .collect();
        assert_eq!(
            lines,
            [
                (Kind::Figure, "SVG"),
                (Kind::Code, "  # comment"),
                (Kind::Body, "글"),
            ]
        );
    }

    #[test]
    fn a_tool_preamble_never_becomes_a_report_paragraph() {
        let mut draft = Draft::default();
        let now = Instant::now();
        draft.update_report("Slack, Notion 확인 중#", now);
        assert!(draft.is_empty());
        draft.update_report("Slack, Notion 확인 중# 오늘 요약\n\n**예약**을 확인했다.\n# 완료한 것\n## ERD — 정리\n> 배경\n- [작업](https://example.org)", now);
        let lines: Vec<_> = draft
            .lines
            .iter()
            .map(|l| (l.kind, l.text.as_ref()))
            .collect();
        assert_eq!(
            lines,
            [
                (Kind::Section, "오늘 요약"),
                (Kind::Body, "예약을 확인했다."),
                (Kind::Section, "완료한 것"),
                (Kind::Task, "정리"),
                (Kind::Quote, "배경"),
                (Kind::Bullet, "작업"),
            ]
        );
        assert_eq!(draft.lines[3].label.as_deref(), Some("ERD"));
        assert_eq!(draft.lines[1].bold, vec![0.."예약".len()]);
    }

    #[test]
    fn extending_a_partial_line_preserves_the_old_text_and_its_clock() {
        let mut draft = Draft::default();
        let now = Instant::now();
        draft.update_report("# Summary\n새 **노트", now);
        let partial = &draft.lines[1];
        assert_eq!(partial.text.as_ref(), "새 노트");
        let first = partial.arrivals.clone();
        let next = now + Duration::from_secs(1);
        draft.update_report("# Summary\n새 **노트**로 이동\n\n## 두 번째", next);
        let line = &draft.lines[1];
        assert_eq!(&line.arrivals[..first.len()], first.as_slice());
        assert_eq!(line.text.as_ref(), "새 노트로 이동");
        assert_eq!(draft.lines[2].text.as_ref(), "두 번째");
        assert!(
            line.fades(next, gpui_kit::black())
                .all(|(r, _)| r.start >= "새 노트".len()
                    && line.text.is_char_boundary(r.start)
                    && line.text.is_char_boundary(r.end))
        );
    }

    #[test]
    fn a_large_batch_finishes_without_a_typing_backlog() {
        let mut draft = Draft::default();
        let now = Instant::now();
        draft.update_report(&format!("# Summary\n{}", "한글 abc ".repeat(400)), now);
        let line = &draft.lines[1];
        assert!(line.arrivals.last().unwrap().1 <= now + Duration::from_millis(100));
        assert!(line.arrivals.len() <= 12);
        assert_eq!(
            line.fades(now + Duration::from_millis(460), gpui_kit::black())
                .count(),
            0
        );
    }
}
