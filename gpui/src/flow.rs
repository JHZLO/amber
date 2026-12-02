//! Amber flow — 다이어그램 탭의 손으로 그리는 흐름도. `.flow` 파일 하나가 그래프와 노드 자리를 함께 든다.
//!
//! ```text
//! flow LR
//!
//! node cart  "Cart"      rect     @ 120,260
//! node pay   "Payment?"  diamond  @ 540,260 160x70
//!
//! cart -> pay
//! pay  -> paid "yes"
//! retry ..> cart
//! ```
//!
//! Mermaid flowchart 는 넣고 꺼내는 통로다: 읽으면 자리가 없으니 이미 있는 노드는 제자리를 지키고 새 노드만
//! 층(rank)대로 놓는다. 꺼내면 자리와 크기는 버린다.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    LR,
    TD,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Rect,
    Round,
    Diamond,
    Circle,
    Db,
}

impl Shape {
    pub fn name(self) -> &'static str {
        match self {
            Shape::Rect => "rect",
            Shape::Round => "round",
            Shape::Diamond => "diamond",
            Shape::Circle => "circle",
            Shape::Db => "db",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "rect" => Shape::Rect,
            "round" => Shape::Round,
            "diamond" => Shape::Diamond,
            "circle" => Shape::Circle,
            "db" => Shape::Db,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Solid,
    Dotted,
    Thick,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub label: String,
    pub shape: Shape,
    /// 가운데 자리(월드 좌표)
    pub x: f32,
    pub y: f32,
    /// 손으로 정한 크기 — 없으면 글자에 맞춘다
    pub size: Option<(f32, f32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub label: String,
    pub style: Style,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flow {
    pub dir: Dir,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

impl Default for Flow {
    fn default() -> Self {
        Flow {
            dir: Dir::LR,
            nodes: Vec::new(),
            edges: Vec::new(),
        }
    }
}

impl Flow {
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
    pub fn node_mut(&mut self, id: &str) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }
    /// 글자에서 고유한 id — 'New step' → new_step, 겹치면 new_step2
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
            base = "node".into();
        }
        if base.starts_with(|c: char| c.is_ascii_digit()) {
            base = format!("n_{base}");
        }
        let mut id = base.clone();
        let mut i = 2;
        while self.node(&id).is_some() {
            id = format!("{base}{i}");
            i += 1;
        }
        id
    }
    /// 노드와 그 노드에 닿은 선을 지운다
    pub fn remove_node(&mut self, id: &str) {
        self.nodes.retain(|n| n.id != id);
        self.edges.retain(|e| e.from != id && e.to != id);
    }
}

/// 도형의 기본 크기 — 글자가 길면 넓어진다(한글은 라틴보다 넓게 센다)
pub fn measure(n: &Node) -> (f32, f32) {
    if let Some(s) = n.size {
        return s;
    }
    let text: f32 = n
        .label
        .chars()
        .map(|c| if (c as u32) >= 0x1100 { 13.0 } else { 7.4 })
        .sum();
    let (w0, h): (f32, f32) = match n.shape {
        Shape::Rect | Shape::Round => (128., 44.),
        Shape::Diamond => (124., 64.),
        Shape::Circle => (76., 76.),
        Shape::Db => (116., 58.),
    };
    let w = w0.max(34. + text);
    match n.shape {
        Shape::Circle => {
            let d = w0.max(w * 0.8);
            (d, d)
        }
        Shape::Diamond => (w + 40., h),
        _ => (w, h),
    }
}

/* ---------------- Amber flow 글 ---------------- */

static NODE_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^node\s+([A-Za-z_][\w-]*)\s+"((?:[^"\\]|\\.)*)"\s+(rect|round|diamond|circle|db)\s+@\s*(-?\d+(?:\.\d+)?)\s*,\s*(-?\d+(?:\.\d+)?)(?:\s+(\d+)x(\d+))?$"#).unwrap()
});
static EDGE_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^([A-Za-z_][\w-]*)\s+(->|\.\.>|=>)\s+([A-Za-z_][\w-]*)(?:\s+"((?:[^"\\]|\\.)*)")?$"#,
    )
    .unwrap()
});

pub(crate) fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\""))
}
pub(crate) fn unquote(s: &str) -> String {
    serde_json::from_str::<String>(&format!("\"{s}\"")).unwrap_or_else(|_| s.to_string())
}

/// `.flow` 글 → 그래프. 틀린 줄은 몇째 줄인지 말한다
pub fn parse(text: &str) -> Result<Flow, String> {
    let mut lines = text
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l.trim()))
        // 주석은 # 로 시작하는 줄만 — 줄 중간의 # 은 글자일 수 있다("Issue #12")
        .filter(|(_, l)| !l.is_empty() && !l.starts_with('#'));
    let dir = match lines.next() {
        Some((_, "flow LR")) => Dir::LR,
        Some((_, "flow TD")) => Dir::TD,
        _ => return Err("Start with \"flow LR\" or \"flow TD\"".into()),
    };
    let mut f = Flow {
        dir,
        ..Flow::default()
    };
    for (no, ln) in lines {
        if let Some(m) = NODE_LINE.captures(ln) {
            let size = match (m.get(6), m.get(7)) {
                (Some(w), Some(h)) => Some((
                    w.as_str().parse().unwrap_or(0.),
                    h.as_str().parse().unwrap_or(0.),
                )),
                _ => None,
            };
            f.nodes.push(Node {
                id: m[1].to_string(),
                label: unquote(&m[2]),
                shape: Shape::parse(&m[3]).unwrap_or(Shape::Rect),
                x: m[4].parse().unwrap_or(0.),
                y: m[5].parse().unwrap_or(0.),
                size,
            });
        } else if let Some(m) = EDGE_LINE.captures(ln) {
            f.edges.push(Edge {
                from: m[1].to_string(),
                to: m[3].to_string(),
                label: m.get(4).map(|l| unquote(l.as_str())).unwrap_or_default(),
                style: match &m[2] {
                    "..>" => Style::Dotted,
                    "=>" => Style::Thick,
                    _ => Style::Solid,
                },
            });
        } else {
            return Err(format!("Line {no}: can't read \"{}\"", short(ln)));
        }
    }
    for e in &f.edges {
        if f.node(&e.from).is_none() || f.node(&e.to).is_none() {
            return Err(format!(
                "Edge {} -> {} points at a missing node",
                e.from, e.to
            ));
        }
    }
    Ok(f)
}

fn short(s: &str) -> String {
    s.chars().take(40).collect()
}

/// 그래프 → `.flow` 글. 칸을 맞춰 git 비교가 읽기 쉽게
pub fn to_text(f: &Flow) -> String {
    let w_id = f.nodes.iter().map(|n| n.id.len()).max().unwrap_or(4).max(4);
    let w_label = f
        .nodes
        .iter()
        .map(|n| quote(&n.label).chars().count())
        .max()
        .unwrap_or(6)
        .max(6);
    let pad =
        |s: &str, n: usize| format!("{s}{}", " ".repeat(n.saturating_sub(s.chars().count()) + 1));
    let mut out = format!("flow {}\n\n", if f.dir == Dir::LR { "LR" } else { "TD" });
    for n in &f.nodes {
        let mut line = format!(
            "node {}{}{}@ {},{}",
            pad(&n.id, w_id),
            pad(&quote(&n.label), w_label),
            pad(n.shape.name(), 7),
            n.x.round() as i64,
            n.y.round() as i64
        );
        if let Some((w, h)) = n.size {
            line.push_str(&format!(" {}x{}", w.round() as i64, h.round() as i64));
        }
        out.push_str(&line);
        out.push('\n');
    }
    if !f.edges.is_empty() {
        out.push('\n');
    }
    for e in &f.edges {
        let op = match e.style {
            Style::Solid => "->",
            Style::Dotted => "..>",
            Style::Thick => "=>",
        };
        let mut line = format!("{}{} {}", pad(&e.from, w_id), op, e.to);
        if !e.label.is_empty() {
            line = format!(
                "{}{} {}{}",
                pad(&e.from, w_id),
                op,
                pad(&e.to, w_id),
                quote(&e.label)
            );
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/* ---------------- Mermaid flowchart ---------------- */

static MM_HEAD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(flowchart|graph)\s+(LR|RL|TD|TB|BT)\s*;?$").unwrap());
static MM_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([A-Za-z_][\w-]*)\s*(.*)$").unwrap());
/// 선 하나: `-->`, `-->|글|`, `-- 글 -->`, `-.->`, `-. 글 .->`, `==>`, `== 글 ==>`, `---`
static MM_EDGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\s*(-->|---|-\.->|-\.-|==>|===)\s*(?:\|([^|]*)\|\s*)?|\s*--\s+([^->][^>]*?)\s+-->\s*|\s*-\.\s+([^.]*?)\s+\.->\s*|\s*==\s+([^=]*?)\s+==>\s*").unwrap()
});

fn mm_shape(rest: &str) -> Option<(Shape, String)> {
    let r = rest.trim();
    let inner = |a: &str, b: &str| {
        r.strip_prefix(a)
            .and_then(|x| x.strip_suffix(b))
            .map(|x| x.trim().trim_matches('"').trim().to_string())
    };
    let pairs: [(&str, &str, Shape); 7] = [
        ("((", "))", Shape::Circle),
        ("[(", ")]", Shape::Db),
        ("([", "])", Shape::Round),
        ("[", "]", Shape::Rect),
        ("(", ")", Shape::Round),
        ("{", "}", Shape::Diamond),
        (">", "]", Shape::Rect),
    ];
    pairs
        .iter()
        .find_map(|(a, b, s)| inner(a, b).map(|l| (*s, l)))
}

/// Mermaid flowchart → 그래프(자리는 0). subgraph, classDef, style 같은 꾸밈 줄은 건너뛴다
pub fn parse_mermaid(text: &str) -> Result<Flow, String> {
    let lines: Vec<(usize, &str)> = text
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l.split("%%").next().unwrap_or("").trim()))
        .filter(|(_, l)| !l.is_empty())
        .collect();
    let Some((_, head)) = lines.first() else {
        return Err("Empty".into());
    };
    let Some(h) = MM_HEAD.captures(head) else {
        return Err("Start with \"flowchart LR\" or \"flowchart TD\"".into());
    };
    let dir = if matches!(h[2].to_uppercase().as_str(), "TD" | "TB" | "BT") {
        Dir::TD
    } else {
        Dir::LR
    };
    let mut nodes: Vec<Node> = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut touch = |tok: &str, no: usize| -> Result<String, String> {
        let m = MM_ID
            .captures(tok.trim().trim_end_matches(';'))
            .ok_or_else(|| format!("Line {no}: can't read node \"{}\"", short(tok)))?;
        let id = m[1].to_string();
        let shaped = if m[2].trim().is_empty() {
            None
        } else {
            Some(
                mm_shape(&m[2])
                    .ok_or_else(|| format!("Line {no}: unknown shape in \"{}\"", short(tok)))?,
            )
        };
        match nodes.iter_mut().find(|n| n.id == id) {
            Some(n) => {
                if let Some((s, l)) = shaped {
                    n.shape = s;
                    n.label = l;
                }
            }
            None => {
                let (shape, label) = shaped.unwrap_or((Shape::Rect, id.clone()));
                nodes.push(Node {
                    id: id.clone(),
                    label,
                    shape,
                    x: 0.,
                    y: 0.,
                    size: None,
                });
            }
        }
        Ok(id)
    };
    for &(no, ln) in &lines[1..] {
        let first = ln.split_whitespace().next().unwrap_or("");
        if matches!(
            first,
            "subgraph"
                | "end"
                | "classDef"
                | "class"
                | "style"
                | "linkStyle"
                | "click"
                | "direction"
        ) {
            continue;
        }
        let mut rest = ln.trim_end_matches(';');
        let mut pending: Option<(String, String, Style)> = None;
        loop {
            let m = MM_EDGE.captures(rest);
            let cut = m.as_ref().map_or(rest.len(), |c| c.get(0).unwrap().start());
            let tok = rest[..cut].trim();
            if tok.is_empty() {
                return Err(format!("Line {no}: missing node"));
            }
            let id = touch(tok, no)?;
            if let Some((from, label, style)) = pending.take() {
                edges.push(Edge {
                    from,
                    to: id.clone(),
                    label,
                    style,
                });
            }
            let Some(c) = m else { break };
            let op = c
                .get(1)
                .map(|x| x.as_str())
                .unwrap_or(if c.get(3).is_some() {
                    "-->"
                } else if c.get(4).is_some() {
                    "-.->"
                } else {
                    "==>"
                });
            let label = [2, 3, 4, 5]
                .iter()
                .find_map(|i| c.get(*i))
                .map(|x| x.as_str().trim().to_string())
                .unwrap_or_default();
            let style = if op.starts_with("-.") {
                Style::Dotted
            } else if op.starts_with("==") {
                Style::Thick
            } else {
                Style::Solid
            };
            pending = Some((id, label, style));
            rest = &rest[c.get(0).unwrap().end()..];
            if rest.trim().is_empty() {
                return Err(format!("Line {no}: edge has no target"));
            }
        }
    }
    Ok(Flow { dir, nodes, edges })
}

/// 그래프 → Mermaid flowchart(자리, 크기는 버린다) — 노트에 붙이거나 다른 곳에 옮길 때
pub fn to_mermaid(f: &Flow) -> String {
    let mut out = format!("flowchart {}\n", if f.dir == Dir::LR { "LR" } else { "TD" });
    for n in &f.nodes {
        let l = &n.label;
        let shaped = match n.shape {
            Shape::Rect => format!("[{l}]"),
            Shape::Round => format!("({l})"),
            Shape::Diamond => format!("{{{l}}}"),
            Shape::Circle => format!("(({l}))"),
            Shape::Db => format!("[({l})]"),
        };
        out.push_str(&format!("  {}{shaped}\n", n.id));
    }
    for e in &f.edges {
        let op = match e.style {
            Style::Solid => "-->",
            Style::Dotted => "-.->",
            Style::Thick => "==>",
        };
        let label = if e.label.is_empty() {
            String::new()
        } else {
            format!("|{}|", e.label)
        };
        out.push_str(&format!("  {} {op}{label} {}\n", e.from, e.to));
    }
    out
}

/* ---------------- 배치 ---------------- */

const GAP_MAIN: f32 = 210.;
const GAP_CROSS: f32 = 120.;

fn snap(v: f32) -> f32 {
    (v / 10.).round() * 10.
}

/// 층 배치 — 들어오는 선이 없는 노드부터 가장 긴 경로로 층을 매긴다(되돌아가는 선은 층에서 뺀다).
/// keep 에 든 노드는 그 자리를 지킨다
pub fn layout(f: &mut Flow, keep: &HashSet<String>) {
    let ids: Vec<String> = f.nodes.iter().map(|n| n.id.clone()).collect();
    let mut out: HashMap<&str, Vec<&str>> = ids.iter().map(|i| (i.as_str(), Vec::new())).collect();
    for e in &f.edges {
        if let Some(v) = out.get_mut(e.from.as_str())
            && ids.iter().any(|i| *i == e.to)
        {
            v.push(e.to.as_str());
        }
    }
    // 깊이 우선으로 되돌아가는 선을 찾고 위상 순서를 만든다
    let mut seen = HashSet::new();
    let mut stack = HashSet::new();
    let mut back: HashSet<(String, String)> = HashSet::new();
    let mut order: Vec<String> = Vec::new();
    fn dfs<'a>(
        u: &'a str,
        out: &HashMap<&'a str, Vec<&'a str>>,
        seen: &mut HashSet<&'a str>,
        stack: &mut HashSet<&'a str>,
        back: &mut HashSet<(String, String)>,
        order: &mut Vec<String>,
    ) {
        seen.insert(u);
        stack.insert(u);
        for &v in out.get(u).map(|v| v.as_slice()).unwrap_or(&[]) {
            if stack.contains(v) {
                back.insert((u.to_string(), v.to_string()));
            } else if !seen.contains(v) {
                dfs(v, out, seen, stack, back, order);
            }
        }
        stack.remove(u);
        order.push(u.to_string());
    }
    for id in &ids {
        if !seen.contains(id.as_str()) {
            dfs(id, &out, &mut seen, &mut stack, &mut back, &mut order);
        }
    }
    order.reverse();
    let mut rank: HashMap<String, usize> = ids.iter().map(|i| (i.clone(), 0)).collect();
    for u in &order {
        let ru = rank[u];
        for &v in out.get(u.as_str()).map(|v| v.as_slice()).unwrap_or(&[]) {
            if !back.contains(&(u.clone(), v.to_string())) && rank[v] < ru + 1 {
                rank.insert(v.to_string(), ru + 1);
            }
        }
    }
    let mut cols: Vec<Vec<String>> = Vec::new();
    for id in &ids {
        let r = rank[id];
        if cols.len() <= r {
            cols.resize(r + 1, Vec::new());
        }
        cols[r].push(id.clone());
    }
    let dir = f.dir;
    for (r, col) in cols.iter().enumerate() {
        let n = col.len() as f32;
        for (i, id) in col.iter().enumerate() {
            if keep.contains(id) {
                continue;
            }
            let cross = (i as f32 - (n - 1.) / 2.) * GAP_CROSS;
            if let Some(node) = f.node_mut(id) {
                let (x, y) = match dir {
                    Dir::LR => (120. + r as f32 * GAP_MAIN, 260. + cross),
                    Dir::TD => (420. + cross, 90. + r as f32 * GAP_MAIN * 0.62),
                };
                node.x = snap(x);
                node.y = snap(y);
            }
        }
    }
}

/// Mermaid 를 지금 그래프에 얹는다 — 같은 id 는 자리와 크기를 지키고 새 노드만 배치한다.
/// 방향이 바뀌면 전부 다시 놓는다. (새 그래프, 새로 생긴 노드 id)
pub fn merge_mermaid(current: &Flow, mut parsed: Flow) -> (Flow, Vec<String>) {
    let same_dir = parsed.dir == current.dir;
    let mut keep = HashSet::new();
    let mut fresh = Vec::new();
    for n in &mut parsed.nodes {
        match current.node(&n.id) {
            Some(old) if same_dir => {
                n.x = old.x;
                n.y = old.y;
                n.size = old.size;
                keep.insert(n.id.clone());
            }
            Some(old) => n.size = old.size,
            None => fresh.push(n.id.clone()),
        }
    }
    layout(&mut parsed, &keep);
    (parsed, fresh)
}

/* ---------------- 선 그리기 ---------------- */

pub type P = (f32, f32);

/// 선 하나 = 3차 곡선 두 토막(꺾은선과 곡선이 같은 명령 수라 서로 바뀔 때 매끄럽다), 글자 자리
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub segs: [[P; 4]; 2],
    pub label: P,
}

/// 노드 테두리에서 상대 쪽을 향한 점과 그 변(l r t b)
fn anchor(n: &Node, toward: P) -> (P, char) {
    let (w, h) = measure(n);
    let (dx, dy) = (toward.0 - n.x, toward.1 - n.y);
    if dx.abs() * h > dy.abs() * w {
        (
            (n.x + dx.signum() * w / 2., n.y),
            if dx > 0. { 'r' } else { 'l' },
        )
    } else {
        let s = if dy == 0. { 1. } else { dy.signum() };
        ((n.x, n.y + s * h / 2.), if dy > 0. { 'b' } else { 't' })
    }
}

fn mid(a: P, b: P) -> P {
    ((a.0 + b.0) / 2., (a.1 + b.1) / 2.)
}

/// 곡선 하나를 가운데서 둘로(de Casteljau)
fn split(c: [P; 4]) -> Route {
    let (ab, bc, cd) = (mid(c[0], c[1]), mid(c[1], c[2]), mid(c[2], c[3]));
    let (abc, bcd) = (mid(ab, bc), mid(bc, cd));
    let m = mid(abc, bcd);
    Route {
        segs: [[c[0], ab, abc, m], [m, bcd, cd, c[3]]],
        label: m,
    }
}

/// a → b 선. 흐름을 거스르는 선은 그림 밖으로 돌아간다(LR 은 아래, TD 는 오른쪽)
pub fn route(dir: Dir, a: &Node, b: &Node, curved: bool) -> Route {
    // 흐름을 거슬러 가로(TD 면 세로)로 더 많이 가는 선만 — 위나 아래에 둔 노드는 그냥 잇는다
    let back = match dir {
        Dir::LR => b.x < a.x - 60. && a.x - b.x > (b.y - a.y).abs(),
        Dir::TD => b.y < a.y - 60. && a.y - b.y > (b.x - a.x).abs(),
    };
    let (wa, ha) = measure(a);
    let (wb, hb) = measure(b);
    if back {
        return match dir {
            Dir::LR => {
                let (p, q) = ((a.x, a.y + ha / 2.), (b.x, b.y + hb / 2.));
                let y = p.1.max(q.1) + 46. + (p.0 - q.0).abs() * 0.06;
                let m = ((p.0 + q.0) / 2., y);
                let segs = if curved {
                    [
                        [p, (p.0, y), (p.0 - (p.0 - m.0) * 0.35, y), m],
                        [m, (q.0 + (m.0 - q.0) * 0.35, y), (q.0, y), q],
                    ]
                } else {
                    [[p, (p.0, y), (p.0, y), m], [m, (q.0, y), (q.0, y), q]]
                };
                Route { segs, label: m }
            }
            Dir::TD => {
                let (p, q) = ((a.x + wa / 2., a.y), (b.x + wb / 2., b.y));
                let x = p.0.max(q.0) + 46. + (p.1 - q.1).abs() * 0.06;
                let m = (x, (p.1 + q.1) / 2.);
                let segs = if curved {
                    [
                        [p, (x, p.1), (x, p.1 - (p.1 - m.1) * 0.35), m],
                        [m, (x, q.1 + (m.1 - q.1) * 0.35), (x, q.1), q],
                    ]
                } else {
                    [[p, (x, p.1), (x, p.1), m], [m, (x, q.1), (x, q.1), q]]
                };
                Route { segs, label: m }
            }
        };
    }
    let (p, ps) = anchor(a, (b.x, b.y));
    let (q, qs) = anchor(b, (a.x, a.y));
    let horiz = |s: char| s == 'l' || s == 'r';
    let m = mid(p, q);
    if !curved {
        let segs = if horiz(ps) {
            [
                [p, (m.0, p.1), (m.0, p.1), m],
                [m, (m.0, q.1), (m.0, q.1), q],
            ]
        } else {
            [
                [p, (p.0, m.1), (p.0, m.1), m],
                [m, (q.0, m.1), (q.0, m.1), q],
            ]
        };
        return Route { segs, label: m };
    }
    let k = 40f32.max(
        if horiz(ps) {
            (q.0 - p.0).abs()
        } else {
            (q.1 - p.1).abs()
        } * 0.5,
    );
    let out = |pt: P, s: char| match s {
        'r' => (pt.0 + k, pt.1),
        'l' => (pt.0 - k, pt.1),
        'b' => (pt.0, pt.1 + k),
        _ => (pt.0, pt.1 - k),
    };
    split([p, out(p, ps), out(q, qs), q])
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "flowchart LR
  cart[Cart] --> checkout[Checkout]
  checkout --> pay{Payment?}
  pay -->|yes| paid(Paid)
  pay -->|no| failed[Failed]
  failed -.-> retry[Retry card]
  retry -.-> checkout
  paid ==> ledger[(Ledger)] %% bookkeeping";

    #[test]
    fn mermaid_reads_shapes_labels_chains_and_styles() {
        let f = parse_mermaid(SAMPLE).unwrap();
        assert_eq!(f.dir, Dir::LR);
        let ids: Vec<&str> = f.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "cart", "checkout", "pay", "paid", "failed", "retry", "ledger"
            ]
        );
        assert_eq!(f.node("pay").unwrap().shape, Shape::Diamond);
        assert_eq!(f.node("paid").unwrap().shape, Shape::Round);
        assert_eq!(f.node("ledger").unwrap().shape, Shape::Db);
        assert_eq!(f.node("pay").unwrap().label, "Payment?");
        assert_eq!(f.edges.len(), 7);
        assert_eq!(f.edges[2].label, "yes");
        assert_eq!(f.edges[4].style, Style::Dotted);
        assert_eq!(f.edges[6].style, Style::Thick);
        // 한 줄에 이어진 선, '-- 글 -->' 꼴
        let chain = parse_mermaid("graph TD\n a --> b -- go --> c").unwrap();
        assert_eq!(chain.dir, Dir::TD);
        assert_eq!(chain.edges.len(), 2);
        assert_eq!(chain.edges[1].label, "go");
    }

    #[test]
    fn mermaid_errors_name_the_line() {
        assert!(parse_mermaid("sequenceDiagram\n a->>b: hi").is_err());
        let e = parse_mermaid("flowchart LR\n  a --> ").unwrap_err();
        assert!(e.contains("Line 2"), "{e}");
    }

    #[test]
    fn flow_text_round_trips_with_positions_and_sizes() {
        let (mut f, _) = merge_mermaid(&Flow::default(), parse_mermaid(SAMPLE).unwrap());
        f.node_mut("pay").unwrap().size = Some((160., 70.));
        f.node_mut("pay").unwrap().label = "Pay \"now\" #2".into();
        let text = to_text(&f);
        assert!(text.starts_with("flow LR\n\nnode cart "));
        assert!(text.contains(" 160x70\n"));
        assert_eq!(parse(&text).unwrap(), f);
    }

    #[test]
    fn flow_text_errors_name_the_line_and_missing_nodes() {
        assert!(
            parse("flow LR\nnode a \"A\" rect @ 0,0\nwhat")
                .unwrap_err()
                .contains("Line 3")
        );
        assert!(
            parse("flow LR\nnode a \"A\" rect @ 0,0\na -> b")
                .unwrap_err()
                .contains("missing")
        );
        assert!(parse("graph LR").is_err());
    }

    #[test]
    fn merging_mermaid_keeps_placed_nodes_and_places_new_ones() {
        let (mut f, fresh) = merge_mermaid(&Flow::default(), parse_mermaid(SAMPLE).unwrap());
        assert_eq!(fresh.len(), 7);
        f.node_mut("pay").unwrap().x = 999.;
        f.node_mut("pay").unwrap().size = Some((200., 80.));
        let more = format!("{SAMPLE}\n  ledger --> done((Done))");
        let (g, fresh) = merge_mermaid(&f, parse_mermaid(&more).unwrap());
        assert_eq!(fresh, ["done"]);
        assert_eq!(g.node("pay").unwrap().x, 999.);
        assert_eq!(g.node("pay").unwrap().size, Some((200., 80.)));
        // 새 노드는 ledger 다음 층
        assert!(g.node("done").unwrap().x > g.node("ledger").unwrap().x);
    }

    #[test]
    fn layout_ranks_follow_the_flow_and_ignore_back_edges() {
        let (f, _) = merge_mermaid(&Flow::default(), parse_mermaid(SAMPLE).unwrap());
        let x = |id: &str| f.node(id).unwrap().x;
        assert!(x("cart") < x("checkout") && x("checkout") < x("pay") && x("pay") < x("paid"));
        assert_eq!(x("paid"), x("failed"), "같은 층");
    }

    #[test]
    fn routes_leave_from_the_facing_side_and_loop_back_edges_outside() {
        let a = Node {
            id: "a".into(),
            label: "A".into(),
            shape: Shape::Rect,
            x: 0.,
            y: 0.,
            size: None,
        };
        let b = Node {
            id: "b".into(),
            label: "B".into(),
            shape: Shape::Rect,
            x: 300.,
            y: 0.,
            size: None,
        };
        let r = route(Dir::LR, &a, &b, false);
        assert_eq!(r.segs[0][0], (64., 0.), "a 의 오른쪽 변에서");
        assert_eq!(r.segs[1][3], (236., 0.), "b 의 왼쪽 변으로");
        let back = route(Dir::LR, &b, &a, true);
        assert!(back.label.1 > 22., "아래로 돌아간다");
        // 거의 위에 둔 노드는 돌아가지 않고 마주 보는 변끼리
        let above = Node {
            y: -400.,
            x: 230.,
            ..b.clone()
        };
        let r = route(Dir::LR, &b, &above, true);
        assert_eq!(r.segs[0][0], (300., -22.), "b 의 위 변에서");
    }

    #[test]
    fn mermaid_out_drops_positions() {
        let (f, _) = merge_mermaid(&Flow::default(), parse_mermaid(SAMPLE).unwrap());
        let mm = to_mermaid(&f);
        assert!(mm.starts_with("flowchart LR\n  cart[Cart]\n"));
        assert!(mm.contains("  pay -->|yes| paid\n"));
        assert!(mm.contains("  failed -.-> retry\n"));
        let again = parse_mermaid(&mm).unwrap();
        assert_eq!(again.nodes.len(), f.nodes.len());
        assert_eq!(again.edges.len(), f.edges.len());
    }
}
