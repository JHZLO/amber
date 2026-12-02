//! Amber seq — 다이어그램 탭의 시퀀스 다이어그램. `.seq` 파일 하나가 참여자 순서와 줄 순서를 든다.
//! 순서가 곧 자리다: 참여자는 왼쪽에서 오른쪽, 줄은 위에서 아래.
//!
//! ```text
//! seq autonumber
//!
//! actor user  "고객"
//! box   web   "웹 화면"
//! db    odb   "주문 DB"
//!
//! note over user..web "장바구니에서 결제를 누른다"
//! user -> web "결제 누름"        # -> 호출, ..> 응답, ~> 비동기
//! alt "재고 있음" {
//!   web ..> user "주문 번호"
//! } else "재고 없음" {
//!   web ..> user "품절"
//! }
//! ```
//!
//! 그룹(opt, alt …)은 줄 목록 안의 여닫는 줄 한 쌍이다 — 줄을 경계 너머로 옮기면 그 그룹에 들어가고 나온다.
//! Mermaid sequenceDiagram 은 넣고 꺼내는 통로다(꺼내면 데이터베이스 모양은 일반 참여자로 나간다).

use std::sync::LazyLock;

use regex::Regex;

use crate::flow::{quote, unquote};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Box,
    Actor,
    Db,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Box => "box",
            Kind::Actor => "actor",
            Kind::Db => "db",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Call,
    Reply,
    Async,
}

impl Style {
    fn op(self) -> &'static str {
        match self {
            Style::Call => "->",
            Style::Reply => "..>",
            Style::Async => "~>",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Over,
    Left,
    Right,
}

impl Side {
    fn name(self) -> &'static str {
        match self {
            Side::Over => "over",
            Side::Left => "left",
            Side::Right => "right",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Opt,
    Loop,
    Alt,
    Par,
    Critical,
    Break,
}

pub const GROUPS: [Group; 6] = [
    Group::Opt,
    Group::Loop,
    Group::Alt,
    Group::Par,
    Group::Critical,
    Group::Break,
];

impl Group {
    pub fn name(self) -> &'static str {
        match self {
            Group::Opt => "opt",
            Group::Loop => "loop",
            Group::Alt => "alt",
            Group::Par => "par",
            Group::Critical => "critical",
            Group::Break => "break",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        GROUPS.into_iter().find(|g| g.name() == s)
    }
    /// 갈래(else)를 둘 수 있는 그룹 — Mermaid 의 else, and, option
    pub fn takes_else(self) -> bool {
        matches!(self, Group::Alt | Group::Par | Group::Critical)
    }
    fn mermaid_else(self) -> &'static str {
        match self {
            Group::Par => "and",
            Group::Critical => "option",
            _ => "else",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub id: String,
    pub label: String,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Msg {
        from: String,
        to: String,
        text: String,
        style: Style,
    },
    Note {
        side: Side,
        a: String,
        b: Option<String>,
        text: String,
    },
    Open {
        kind: Group,
        text: String,
    },
    Else {
        text: String,
    },
    Close,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Seq {
    pub autonumber: bool,
    pub parts: Vec<Part>,
    pub rows: Vec<Row>,
}

impl Seq {
    pub fn part(&self, id: &str) -> Option<&Part> {
        self.parts.iter().find(|p| p.id == id)
    }
    pub fn col(&self, id: &str) -> Option<usize> {
        self.parts.iter().position(|p| p.id == id)
    }
    /// 처음 보는 이름이면 일반 참여자로 더한다(Mermaid 처럼 메시지에서 바로 쓴 이름)
    fn ensure(&mut self, id: &str) {
        if self.part(id).is_none() {
            self.parts.push(Part {
                id: id.into(),
                label: id.into(),
                kind: Kind::Box,
            });
        }
    }
    /// 글자에서 고유한 id — 'New participant' → new_participant
    pub fn fresh_id(&self, label: &str) -> String {
        let mut base: String = label
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        base = base.trim_matches('_').to_string();
        while base.contains("__") {
            base = base.replace("__", "_");
        }
        if base.is_empty() {
            base = "p".into();
        }
        if base.starts_with(|c: char| c.is_ascii_digit()) {
            base = format!("p_{base}");
        }
        let mut id = base.clone();
        let mut i = 2;
        while self.part(&id).is_some() {
            id = format!("{base}{i}");
            i += 1;
        }
        id
    }
    /// 참여자와 그 참여자에 닿은 메시지, 노트를 지운다
    pub fn remove_part(&mut self, id: &str) {
        self.parts.retain(|p| p.id != id);
        self.rows.retain(|r| match r {
            Row::Msg { from, to, .. } => from != id && to != id,
            Row::Note { a, b, .. } => a != id && b.as_deref() != Some(id),
            _ => true,
        });
    }
    /// 그룹 틀만 걷어낸다(여는 줄, 갈래, 닫는 줄) — 안의 메시지는 남는다
    pub fn ungroup(&mut self, open: usize) {
        let close = group_close(&self.rows, open);
        let drop: Vec<usize> = (open..=close)
            .filter(|&i| {
                i == open
                    || i == close
                    || (matches!(self.rows[i], Row::Else { .. })
                        && owner(&self.rows, i) == Some(open))
            })
            .collect();
        for i in drop.into_iter().rev() {
            self.rows.remove(i);
        }
    }
}

/// 여닫이가 맞는가 — 갈래는 alt, par, critical 바로 안에만, 닫는 줄은 여는 줄 뒤에만
pub fn valid(rows: &[Row]) -> bool {
    let mut stack: Vec<Group> = Vec::new();
    for r in rows {
        match r {
            Row::Open { kind, .. } => stack.push(*kind),
            Row::Else { .. } => {
                if !stack.last().is_some_and(|g| g.takes_else()) {
                    return false;
                }
            }
            Row::Close => {
                if stack.pop().is_none() {
                    return false;
                }
            }
            _ => {}
        }
    }
    stack.is_empty()
}

/// open 번째 여는 줄의 닫는 줄
pub fn group_close(rows: &[Row], open: usize) -> usize {
    let mut depth = 0;
    for (j, r) in rows.iter().enumerate().skip(open) {
        match r {
            Row::Open { .. } => depth += 1,
            Row::Close => {
                depth -= 1;
                if depth == 0 {
                    return j;
                }
            }
            _ => {}
        }
    }
    open
}

/// i 번째 줄(갈래, 닫는 줄, 그 밖의 줄)을 품은 가장 안쪽 여는 줄 — 닫는 줄이면 그것이 닫는 그룹
pub fn owner(rows: &[Row], i: usize) -> Option<usize> {
    let mut depth = 0;
    for j in (0..i.min(rows.len())).rev() {
        match rows[j] {
            Row::Close => depth += 1,
            Row::Open { .. } => {
                if depth == 0 {
                    return Some(j);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

/* ---------------- Amber seq 글 ---------------- */

const STR: &str = r#""((?:[^"\\]|\\.)*)""#;
const ID: &str = r"([A-Za-z_][\w-]*)";

static PART: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^(box|actor|db)\s+{ID}\s+{STR}$")).unwrap());
static MSG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^{ID}\s+(->|\.\.>|~>)\s+{ID}(?:\s+{STR})?$")).unwrap());
static NOTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^note\s+(over|left|right)\s+{ID}(?:\.\.{ID})?\s+{STR}$"
    ))
    .unwrap()
});
static OPEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^(opt|loop|alt|par|critical|break)(?:\s+{STR})?\s*\{{$"
    ))
    .unwrap()
});
static ELSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^\}}\s*else(?:\s+{STR})?\s*\{{$")).unwrap());

fn short(s: &str) -> String {
    s.chars().take(40).collect()
}

/// `.seq` 글 → 다이어그램. 틀린 줄은 몇째 줄인지 말한다. `#` 로 시작하는 줄은 주석
pub fn parse(text: &str) -> Result<Seq, String> {
    let mut lines = text
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l.trim()))
        .filter(|(_, l)| !l.is_empty() && !l.starts_with('#'));
    let autonumber = match lines.next() {
        Some((_, "seq")) => false,
        Some((_, h)) if h.split_whitespace().collect::<Vec<_>>() == ["seq", "autonumber"] => true,
        _ => return Err("Start with \"seq\" or \"seq autonumber\"".into()),
    };
    let mut s = Seq {
        autonumber,
        ..Seq::default()
    };
    let opt = |m: Option<regex::Match>| m.map(|x| unquote(x.as_str())).unwrap_or_default();
    for (no, ln) in lines {
        if let Some(m) = PART.captures(ln) {
            let kind = match &m[1] {
                "actor" => Kind::Actor,
                "db" => Kind::Db,
                _ => Kind::Box,
            };
            let (id, label) = (m[2].to_string(), unquote(&m[3]));
            match s.parts.iter_mut().find(|p| p.id == id) {
                Some(p) => {
                    p.kind = kind;
                    p.label = label;
                }
                None => s.parts.push(Part { id, label, kind }),
            }
        } else if let Some(m) = MSG.captures(ln) {
            s.ensure(&m[1]);
            s.ensure(&m[3]);
            s.rows.push(Row::Msg {
                from: m[1].into(),
                to: m[3].into(),
                style: match &m[2] {
                    "..>" => Style::Reply,
                    "~>" => Style::Async,
                    _ => Style::Call,
                },
                text: opt(m.get(4)),
            });
        } else if let Some(m) = NOTE.captures(ln) {
            s.ensure(&m[2]);
            if let Some(b) = m.get(3) {
                s.ensure(b.as_str());
            }
            s.rows.push(Row::Note {
                side: match &m[1] {
                    "left" => Side::Left,
                    "right" => Side::Right,
                    _ => Side::Over,
                },
                a: m[2].into(),
                b: m.get(3).map(|b| b.as_str().into()),
                text: unquote(&m[4]),
            });
        } else if let Some(m) = OPEN.captures(ln) {
            s.rows.push(Row::Open {
                kind: Group::parse(&m[1]).unwrap_or(Group::Opt),
                text: opt(m.get(2)),
            });
        } else if let Some(m) = ELSE.captures(ln) {
            s.rows.push(Row::Else {
                text: opt(m.get(1)),
            });
        } else if ln == "}" {
            s.rows.push(Row::Close);
        } else {
            return Err(format!("Line {no}: can't read \"{}\"", short(ln)));
        }
    }
    if !valid(&s.rows) {
        return Err("A group is not closed, or else sits outside alt, par or critical".into());
    }
    Ok(s)
}

/// 다이어그램 → `.seq` 글. 칸을 맞추고 그룹 안은 두 칸씩 들인다
pub fn to_text(s: &Seq) -> String {
    let w_id = s.parts.iter().map(|p| p.id.len()).max().unwrap_or(4).max(4) + 1;
    let pad = |t: &str, n: usize| {
        format!(
            "{t}{}",
            " ".repeat(n.saturating_sub(t.chars().count()).max(1))
        )
    };
    let mut out = String::from(if s.autonumber {
        "seq autonumber\n\n"
    } else {
        "seq\n\n"
    });
    for p in &s.parts {
        out.push_str(&format!(
            "{}{}{}\n",
            pad(p.kind.name(), 6),
            pad(&p.id, w_id),
            quote(&p.label)
        ));
    }
    if !s.rows.is_empty() {
        out.push('\n');
    }
    let mut depth = 0usize;
    for r in &s.rows {
        let ind = "  ".repeat(depth);
        let line = match r {
            Row::Msg {
                from,
                to,
                text,
                style,
            } => format!(
                "{ind}{}{}{}{}",
                pad(from, w_id),
                pad(style.op(), 4),
                pad(to, w_id),
                quote(text)
            ),
            Row::Note { side, a, b, text } => {
                let span = match b.as_deref().filter(|b| *b != a) {
                    Some(b) => format!("{a}..{b}"),
                    None => a.clone(),
                };
                format!("{ind}note {} {span} {}", side.name(), quote(text))
            }
            Row::Open { kind, text } => {
                depth += 1;
                format!("{ind}{} {} {{", kind.name(), quote(text))
            }
            Row::Else { text } => format!(
                "{}}} else {} {{",
                "  ".repeat(depth.saturating_sub(1)),
                quote(text)
            ),
            Row::Close => {
                depth = depth.saturating_sub(1);
                format!("{}}}", "  ".repeat(depth))
            }
        };
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/* ---------------- Mermaid sequenceDiagram ---------------- */

static MM_PART: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(participant|actor)\s+([^\s@]+)(@\{[^}]*\})?(?:\s+as\s+(.+))?$").unwrap()
});
static MM_NOTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^note\s+(over|left of|right of)\s+([^,:]+?)(?:\s*,\s*([^:]+?))?\s*:\s*(.*)$")
        .unwrap()
});
static MM_OPEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(opt|loop|alt|par|critical|break|rect)\b\s*(.*)$").unwrap());
static MM_ELSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(else|and|option)\b\s*(.*)$").unwrap());
static MM_MSG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^([^\s:+\-]+?)\s*(-->>|->>|--x|-x|--\)|-\)|-->|->)\s*[+\-]?\s*([^\s:+\-]+?)\s*:\s*(.*)$",
    )
    .unwrap()
});
static MM_BR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<br\s*/?>").unwrap());

fn mm_text(s: &str) -> String {
    MM_BR.replace_all(s, "\n").trim().to_string()
}

/// Mermaid sequenceDiagram → 다이어그램. 활성 막대(activate, +/-), 제목, 링크 같은 꾸밈은 건너뛴다
pub fn parse_mermaid(text: &str) -> Result<Seq, String> {
    let lines: Vec<(usize, &str)> = text
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l.split("%%").next().unwrap_or("").trim()))
        .filter(|(_, l)| !l.is_empty())
        .collect();
    if !lines
        .first()
        .is_some_and(|(_, l)| l.eq_ignore_ascii_case("sequenceDiagram"))
    {
        return Err("Start with \"sequenceDiagram\"".into());
    }
    let mut s = Seq::default();
    // 참여자 묶음(box … end)과 그룹(opt … end)이 같은 end 로 닫힌다
    let mut stack: Vec<bool> = Vec::new();
    for &(no, ln) in &lines[1..] {
        let first = ln.split_whitespace().next().unwrap_or("").to_lowercase();
        match first.as_str() {
            "autonumber" => {
                s.autonumber = !ln.to_lowercase().contains("off");
                continue;
            }
            "activate" | "deactivate" | "title" | "link" | "links" | "properties" | "details"
            | "create" | "destroy" => continue,
            "box" => {
                stack.push(false);
                continue;
            }
            "end" if ln.eq_ignore_ascii_case("end") => {
                if stack.pop() == Some(true) {
                    s.rows.push(Row::Close);
                }
                continue;
            }
            _ => {}
        }
        if let Some(m) = MM_PART.captures(ln) {
            let kind = if m[1].eq_ignore_ascii_case("actor") {
                Kind::Actor
            } else if m
                .get(3)
                .is_some_and(|t| t.as_str().to_lowercase().contains("database"))
            {
                Kind::Db
            } else {
                Kind::Box
            };
            let id = m[2].to_string();
            let label = m
                .get(4)
                .map(|l| mm_text(l.as_str()))
                .unwrap_or_else(|| id.clone());
            match s.parts.iter_mut().find(|p| p.id == id) {
                Some(p) => {
                    p.kind = kind;
                    p.label = label;
                }
                None => s.parts.push(Part { id, label, kind }),
            }
        } else if let Some(m) = MM_NOTE.captures(ln) {
            let (a, b) = (
                m[2].trim().to_string(),
                m.get(3).map(|b| b.as_str().trim().to_string()),
            );
            s.ensure(&a);
            if let Some(b) = &b {
                s.ensure(b);
            }
            let side = match m[1].to_lowercase().split_whitespace().next() {
                Some("left") => Side::Left,
                Some("right") => Side::Right,
                _ => Side::Over,
            };
            s.rows.push(Row::Note {
                side,
                a,
                b,
                text: mm_text(&m[4]),
            });
        } else if let Some(m) = MM_OPEN.captures(ln) {
            let word = m[1].to_lowercase();
            // rect 는 색칠한 띠라 이름이 없다 — 이름 없는 opt 로 받는다
            let (kind, text) = match Group::parse(&word) {
                Some(g) => (g, mm_text(&m[2])),
                None => (Group::Opt, String::new()),
            };
            s.rows.push(Row::Open { kind, text });
            stack.push(true);
        } else if let Some(m) = MM_ELSE.captures(ln) {
            s.rows.push(Row::Else {
                text: mm_text(&m[2]),
            });
        } else if let Some(m) = MM_MSG.captures(ln) {
            s.ensure(&m[1]);
            s.ensure(&m[3]);
            let op = &m[2];
            let style = if op.contains(')') {
                Style::Async
            } else if op.starts_with("--") {
                Style::Reply
            } else {
                Style::Call
            };
            s.rows.push(Row::Msg {
                from: m[1].into(),
                to: m[3].into(),
                text: mm_text(&m[4]),
                style,
            });
        } else {
            return Err(format!("Line {no}: can't read \"{}\"", short(ln)));
        }
    }
    if !valid(&s.rows) {
        return Err("A block is not closed with end".into());
    }
    Ok(s)
}

/// 다이어그램 → Mermaid sequenceDiagram(데이터베이스 모양은 일반 참여자로)
pub fn to_mermaid(s: &Seq) -> String {
    let mut out = String::from("sequenceDiagram\n");
    if s.autonumber {
        out.push_str("  autonumber\n");
    }
    for p in &s.parts {
        let word = if p.kind == Kind::Actor {
            "actor"
        } else {
            "participant"
        };
        let alias = if p.label != p.id {
            format!(" as {}", p.label.replace('\n', "<br/>"))
        } else {
            String::new()
        };
        out.push_str(&format!("  {word} {}{alias}\n", p.id));
    }
    let br = |t: &str| t.replace('\n', "<br/>");
    let mut stack: Vec<Group> = Vec::new();
    for r in &s.rows {
        let ind = "  ".repeat(stack.len() + 1);
        match r {
            Row::Msg {
                from,
                to,
                text,
                style,
            } => {
                let op = match style {
                    Style::Call => "->>",
                    Style::Reply => "-->>",
                    Style::Async => "-)",
                };
                out.push_str(&format!("{ind}{from}{op}{to}: {}\n", br(text)));
            }
            Row::Note { side, a, b, text } => {
                let at = match side {
                    Side::Over => "over",
                    Side::Left => "left of",
                    Side::Right => "right of",
                };
                let span = match (side, b.as_deref().filter(|b| *b != a)) {
                    (Side::Over, Some(b)) => format!("{a},{b}"),
                    _ => a.clone(),
                };
                out.push_str(&format!("{ind}Note {at} {span}: {}\n", br(text)));
            }
            Row::Open { kind, text } => {
                let label = if text.is_empty() {
                    String::new()
                } else {
                    format!(" {}", br(text))
                };
                out.push_str(&format!("{ind}{}{label}\n", kind.name()));
                stack.push(*kind);
            }
            Row::Else { text } => {
                let word = stack.last().map_or("else", |g| g.mermaid_else());
                let label = if text.is_empty() {
                    String::new()
                } else {
                    format!(" {}", br(text))
                };
                out.push_str(&format!("{}{word}{label}\n", "  ".repeat(stack.len())));
            }
            Row::Close => {
                stack.pop();
                out.push_str(&format!("{}end\n", "  ".repeat(stack.len() + 1)));
            }
        }
    }
    out
}

/// Mermaid 를 지금 다이어그램에 얹는다 — Mermaid 가 모르는 데이터베이스 모양은 같은 id 면 지킨다
pub fn merge_mermaid(current: &Seq, mut parsed: Seq) -> Seq {
    for p in &mut parsed.parts {
        if p.kind == Kind::Box && current.part(&p.id).is_some_and(|o| o.kind == Kind::Db) {
            p.kind = Kind::Db;
        }
    }
    parsed
}

/* ---------------- 배치: 순서가 곧 자리 ---------------- */

/// 참여자 머리 상자의 높이, 첫 줄이 시작하는 자리
pub const HEAD_H: f32 = 44.;
pub const TOP: f32 = 70.;

/// 글자 폭 어림 — 한글은 글자 크기만큼, 라틴은 그 0.58
pub fn text_w(s: &str, size: f32) -> f32 {
    s.chars()
        .map(|c| {
            if (c as u32) >= 0x1100 {
                size
            } else {
                size * 0.58
            }
        })
        .sum()
}

pub fn widest(s: &str, size: f32) -> f32 {
    s.split('\n').map(|l| text_w(l, size)).fold(0., f32::max)
}

pub fn line_count(s: &str) -> usize {
    s.split('\n').count()
}

#[derive(Clone, Debug, PartialEq)]
pub struct RowBox {
    pub y: f32,
    pub h: f32,
    /// 자동 번호(메시지만)
    pub num: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GroupBox {
    pub open: usize,
    pub close: usize,
    pub x0: f32,
    pub x1: f32,
    pub y0: f32,
    pub y1: f32,
    /// 갈래 줄과 그 위치
    pub elses: Vec<(usize, f32)>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Layout {
    /// 참여자마다 가운데 x 와 머리 상자 폭(parts 와 같은 순서)
    pub xs: Vec<f32>,
    pub ws: Vec<f32>,
    pub rows: Vec<RowBox>,
    pub groups: Vec<GroupBox>,
    pub height: f32,
}

/// 열은 글자가 들어가게 벌리고(메시지 글자가 길면 그 사이를 넓힌다), 줄은 내용만큼의 높이로 쌓는다
pub fn layout(s: &Seq) -> Layout {
    let n = s.parts.len();
    let ws: Vec<f32> = s
        .parts
        .iter()
        .map(|p| (text_w(&p.label, 13.) + if p.kind == Kind::Box { 34. } else { 50. }).max(104.))
        .collect();
    let mut gap: Vec<f32> = (0..n)
        .map(|i| {
            if i + 1 < n {
                ((ws[i] + ws[i + 1]) / 2. + 40.).max(150.)
            } else {
                0.
            }
        })
        .collect();
    let widen = |gap: &mut Vec<f32>, i: usize, j: usize, need: f32| {
        let span: f32 = gap[i..j].iter().sum();
        if span < need {
            let add = (need - span) / (j - i) as f32;
            gap[i..j].iter_mut().for_each(|g| *g += add);
        }
    };
    for r in &s.rows {
        match r {
            Row::Msg { from, to, text, .. } => {
                let (Some(a), Some(b)) = (s.col(from), s.col(to)) else {
                    continue;
                };
                let need = widest(text, 12.) + 60.;
                if a == b {
                    if a + 1 < n {
                        widen(&mut gap, a, a + 1, need + 20.);
                    }
                } else {
                    widen(&mut gap, a.min(b), a.max(b), need);
                }
            }
            Row::Note { side, a, text, .. } if *side != Side::Over => {
                let Some(a) = s.col(a) else { continue };
                let need = widest(text, 12.) + 70.;
                if *side == Side::Right && a + 1 < n {
                    widen(&mut gap, a, a + 1, need);
                }
                if *side == Side::Left && a > 0 {
                    widen(&mut gap, a - 1, a, need);
                }
            }
            _ => {}
        }
    }
    let mut xs = Vec::with_capacity(n);
    let mut x = 60. + ws.first().copied().unwrap_or(0.) / 2.;
    for g in &gap {
        xs.push(x);
        x += g;
    }

    struct Open {
        open: usize,
        y0: f32,
        elses: Vec<(usize, f32)>,
        inner: usize,
        cols: Vec<usize>,
        has_self: bool,
    }
    let mut rows = Vec::with_capacity(s.rows.len());
    let mut groups = Vec::new();
    let mut stack: Vec<Open> = Vec::new();
    let (mut y, mut num) = (TOP, 0);
    for (i, r) in s.rows.iter().enumerate() {
        let (h, n_) = match r {
            Row::Msg { from, to, text, .. } => {
                num += 1;
                let self_ = if from == to { 24. } else { 0. };
                (30. + line_count(text) as f32 * 15. + self_, Some(num))
            }
            Row::Note { text, .. } => (26. + line_count(text) as f32 * 16., None),
            Row::Open { .. } => (36., None),
            Row::Else { .. } => (30., None),
            Row::Close => (14., None),
        };
        rows.push(RowBox { y, h, num: n_ });
        match r {
            Row::Open { .. } => stack.push(Open {
                open: i,
                y0: y,
                elses: Vec::new(),
                inner: 0,
                cols: Vec::new(),
                has_self: false,
            }),
            Row::Else { .. } => {
                if let Some(g) = stack.last_mut() {
                    g.elses.push((i, y));
                }
            }
            Row::Close => {
                if let Some(g) = stack.pop() {
                    if let Some(up) = stack.last_mut() {
                        up.inner = up.inner.max(g.inner + 1);
                        up.cols.extend(&g.cols);
                        up.has_self |= g.has_self;
                    }
                    let lo = g.cols.iter().map(|&c| xs[c]).fold(f32::MAX, f32::min);
                    let hi = g.cols.iter().map(|&c| xs[c]).fold(f32::MIN, f32::max);
                    let (lo, hi) = if g.cols.is_empty() {
                        let x0 = xs.first().copied().unwrap_or(100.);
                        (x0, x0)
                    } else {
                        (lo, hi)
                    };
                    let pad = 28. + g.inner as f32 * 12.;
                    groups.push(GroupBox {
                        open: g.open,
                        close: i,
                        x0: lo - pad - 30.,
                        x1: hi + pad + 30. + if g.has_self { 50. } else { 0. },
                        y0: g.y0,
                        y1: y + h,
                        elses: g.elses,
                    });
                }
            }
            Row::Msg { from, to, .. } => {
                let cols: Vec<usize> = [s.col(from), s.col(to)].into_iter().flatten().collect();
                for g in &mut stack {
                    g.cols.extend(&cols);
                    g.has_self |= from == to;
                }
            }
            Row::Note { a, b, .. } => {
                let cols: Vec<usize> = [s.col(a), b.as_deref().and_then(|b| s.col(b))]
                    .into_iter()
                    .flatten()
                    .collect();
                for g in &mut stack {
                    g.cols.extend(&cols);
                }
            }
        }
        y += h;
    }
    Layout {
        xs,
        ws,
        rows,
        groups,
        height: y + 34.,
    }
}

/// 노트 상자의 왼쪽 x 와 폭 — 위(over)는 두 수명선을 덮고, 옆은 수명선에서 12 떨어진다
pub fn note_span(
    s: &Seq,
    l: &Layout,
    side: Side,
    a: &str,
    b: Option<&str>,
    text: &str,
) -> (f32, f32) {
    let xa = s.col(a).map_or(0., |i| l.xs[i]);
    let xb = b.and_then(|b| s.col(b)).map_or(xa, |i| l.xs[i]);
    let tw = widest(text, 12.) + 26.;
    match side {
        Side::Over => {
            let (lo, hi) = (xa.min(xb), xa.max(xb));
            let w = tw.max(hi - lo + 80.).max(110.);
            ((lo + hi) / 2. - w / 2., w)
        }
        Side::Right => (xa + 12., tw.max(90.)),
        Side::Left => {
            let w = tw.max(90.);
            (xa - 12. - w, w)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"seq autonumber

actor user  "고객"
box   web   "웹 화면"
db    odb   "주문 DB"

note over user..web "장바구니에서\n결제를 누른다"
user -> web "결제 누름"
web  -> odb "재고 확인"
alt "재고 있음" {
  odb ..> web "있음"
  opt "쿠폰" {
    web ~> web "쿠폰 기록"
  }
} else "재고 없음" {
  odb ..> web "품절"
}
web ..> user "결과"
"#;

    #[test]
    fn amber_seq_round_trips() {
        let s = parse(SAMPLE).unwrap();
        assert!(s.autonumber);
        assert_eq!(s.parts.len(), 3);
        assert_eq!(s.parts[2].kind, Kind::Db);
        assert_eq!(s.rows.len(), 12);
        assert!(
            matches!(&s.rows[0], Row::Note { b: Some(b), text, .. } if b == "web" && text.contains('\n'))
        );
        assert!(matches!(&s.rows[6], Row::Msg { style: Style::Async, from, to, .. } if from == to));
        assert_eq!(parse(&to_text(&s)).unwrap(), s);
    }

    #[test]
    fn amber_seq_errors_name_the_line_and_bad_nesting() {
        assert!(parse("flow LR").is_err());
        assert!(parse("seq\nwho knows").unwrap_err().contains("Line 2"));
        assert!(parse("seq\nopt \"x\" {\n").is_err(), "닫히지 않은 그룹");
        assert!(
            parse("seq\nopt \"x\" {\n} else \"y\" {\n}").is_err(),
            "opt 에는 갈래가 없다"
        );
        // 선언 없이 쓴 이름은 일반 참여자가 된다
        let s = parse("seq\na -> b \"hi\"").unwrap();
        assert_eq!(
            s.parts.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
    }

    #[test]
    fn mermaid_reads_blocks_notes_activation_and_boxes() {
        let s = parse_mermaid(
            "sequenceDiagram
  autonumber
  box Aqua Front
    actor U as 고객
    participant W as 웹<br/>화면
  end
  participant D@{ \"type\": \"database\" } as DB
  Note over U,W: 시작
  U->>+W: 결제
  W-->>-U: 결과 %% 꼬리 주석
  alt 있음
    W-)D: 기록
  else 없음
    W-xD: 실패
  end
  rect rgb(240,240,240)
    W->>W: 혼잣말
  end",
        )
        .unwrap();
        assert!(s.autonumber);
        assert_eq!(s.parts[0].kind, Kind::Actor);
        assert_eq!(s.parts[1].label, "웹\n화면");
        assert_eq!(s.parts[2].kind, Kind::Db);
        let styles: Vec<Style> = s
            .rows
            .iter()
            .filter_map(|r| match r {
                Row::Msg { style, .. } => Some(*style),
                _ => None,
            })
            .collect();
        assert_eq!(
            styles,
            [
                Style::Call,
                Style::Reply,
                Style::Async,
                Style::Call,
                Style::Call
            ]
        );
        assert!(valid(&s.rows));
        assert!(parse_mermaid("sequenceDiagram\n  opt x\n  A->>B: y").is_err());
        assert!(
            parse_mermaid("sequenceDiagram\n  A=>B")
                .unwrap_err()
                .contains("Line 2")
        );
    }

    #[test]
    fn mermaid_out_reads_back_and_merging_keeps_databases() {
        let s = parse(SAMPLE).unwrap();
        let mm = to_mermaid(&s);
        assert!(mm.starts_with("sequenceDiagram\n  autonumber\n  actor user as 고객\n"));
        assert!(mm.contains("  else 재고 없음\n"));
        assert!(mm.contains("Note over user,web: 장바구니에서<br/>결제를 누른다"));
        let back = parse_mermaid(&mm).unwrap();
        assert_eq!(back.rows, s.rows);
        assert_eq!(
            back.parts[2].kind,
            Kind::Box,
            "Mermaid 는 데이터베이스를 모른다"
        );
        assert_eq!(merge_mermaid(&s, back).parts[2].kind, Kind::Db);
    }

    #[test]
    fn group_helpers_find_their_pairs() {
        let s = parse(SAMPLE).unwrap();
        // 3: alt 여는 줄, 5: opt, 6: 혼잣말, 7: opt 닫힘, 8: else, 10: alt 닫힘
        assert_eq!(group_close(&s.rows, 3), 10);
        assert_eq!(group_close(&s.rows, 5), 7);
        assert_eq!(owner(&s.rows, 8), Some(3));
        assert_eq!(owner(&s.rows, 7), Some(5));
        assert_eq!(owner(&s.rows, 6), Some(5));
        assert_eq!(owner(&s.rows, 1), None);
        let mut t = s.clone();
        t.ungroup(3);
        assert!(valid(&t.rows));
        assert_eq!(t.rows.len(), s.rows.len() - 3, "여닫이와 갈래만 빠진다");
    }

    #[test]
    fn layout_widens_for_long_labels_and_nests_groups() {
        let mut s = parse(SAMPLE).unwrap();
        let l = layout(&s);
        assert_eq!(l.xs.len(), 3);
        assert!(l.xs[0] < l.xs[1] && l.xs[1] < l.xs[2]);
        assert_eq!(l.rows.iter().filter(|r| r.num.is_some()).count(), 6);
        let (alt, opt) = (
            l.groups.iter().find(|g| g.open == 3).unwrap(),
            l.groups.iter().find(|g| g.open == 5).unwrap(),
        );
        assert!(alt.x0 < opt.x0 && alt.x1 > opt.x1 && alt.y0 < opt.y0 && alt.y1 > opt.y1);
        assert_eq!(alt.elses.len(), 1);
        // 긴 메시지 글자는 두 수명선 사이를 벌린다
        let before = l.xs[1] - l.xs[0];
        if let Row::Msg { text, .. } = &mut s.rows[1] {
            *text = "아주 긴 메시지 글자가 여기에 들어간다 아주 길게".into();
        }
        let l2 = layout(&s);
        assert!(l2.xs[1] - l2.xs[0] > before);
    }

    #[test]
    fn removing_a_participant_drops_what_touched_it() {
        let mut s = parse(SAMPLE).unwrap();
        s.remove_part("odb");
        assert!(s.part("odb").is_none());
        assert!(
            s.rows
                .iter()
                .all(|r| !matches!(r, Row::Msg { from, to, .. } if from == "odb" || to == "odb"))
        );
        assert!(valid(&s.rows));
        assert_eq!(s.fresh_id("Web"), "web2");
    }
}
