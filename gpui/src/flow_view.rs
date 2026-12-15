// 흐름도 편집기 — 다이어그램 탭에서 .flow 파일을 고르면 캔버스가 이걸로 바뀐다(모델과 글은 amber_gpui::flow).
// 끌어 옮기기, 가장자리 점에서 끌어 잇기(빈 곳에 놓으면 새 노드), 고른 노드의 모서리로 크기, 두 번 눌러 이름 바꾸기,
// Delete, ⌘Z, 도구 V R O D B, ⌘+ ⌘- ⌘0. 오른쪽 코드 판은 Mermaid 와 Amber flow 두 탭 — 치면 320ms 뒤 그림에 얹는다.
// 바뀔 때마다 파일에 바로 쓴다(저장 단추가 없다). 규칙은 승인받은 시안(프로토타입)과 같다.
//
// 그림(점 격자, 선, 도형)은 캔버스 하나가 칠하고, 글자, 고른 틀, 손잡이, 점, 입력칸은 그 위의 div 다.
// 누르기는 판 하나가 받아 직접 맞힌다(hit) — 위의 div 들은 누르기를 가로채지 않는다.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use amber_gpui::flow::{self, Flow, Node, Shape, Style};
use amber_gpui::i18n::{t, t_with};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::Spike;
use crate::assets::icon;
use crate::controls::{Tag, button};
use crate::theme::Tokens;
use crate::vault_pane::{Which, tree_of};

const MIN_ZOOM: f32 = 0.2;
const MAX_ZOOM: f32 = 4.;
/// 고른 틀은 도형에서 6px 떨어지고, 모서리 손잡이는 8px 네모 — 확대와 상관없이 화면 크기
const FRAME: f32 = 6.;
const HANDLE: f32 = 8.;
/// 잇기 점은 변마다 15px 바깥, 반지름 4.5px — 손이 노드 근처에 있을 때만 보인다
const DOT_OUT: f32 = 15.;
const DOT_R: f32 = 4.5;
const HISTORY: usize = 100;
const CODE_W: f32 = 360.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CodeFmt {
    Mermaid,
    Amber,
}

#[derive(Clone, PartialEq, Debug)]
pub enum FlowSel {
    Node(String),
    Edge(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Corner {
    NW,
    NE,
    SE,
    SW,
}

/// 판을 누른 자리에 무엇이 있나
#[derive(Clone, PartialEq, Debug)]
pub enum Hit {
    Corner(String, Corner),
    Dot(String),
    Node(String),
    Edge(usize),
    Empty,
}

enum FlowDrag {
    Pan {
        start: Point<Pixels>,
        pan0: (f32, f32),
    },
    Move {
        id: String,
        dx: f32,
        dy: f32,
        before: Flow,
        moved: bool,
    },
    Resize {
        id: String,
        corner: Corner,
        p0: (f32, f32),
        size0: (f32, f32),
        at0: (f32, f32),
        before: Flow,
        moved: bool,
    },
    Connect {
        from: String,
        at: (f32, f32),
        target: Option<String>,
    },
}

#[derive(Clone, PartialEq, Debug)]
enum RenameTarget {
    Node(String),
    Edge(usize),
}

pub struct FlowRename {
    input: Entity<InputState>,
    target: RenameTarget,
}

#[derive(Clone, PartialEq, Debug)]
pub enum CodeStatus {
    Idle,
    Reading,
    Ok,
    Err(String),
}

/// 판 끌기의 표식 — 놓기와 판 밖까지 따라가기는 뿌리가 받는다(main.rs)
pub struct FlowGrab;
pub struct FlowGrabView;

impl Render for FlowGrabView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

pub struct FlowEd {
    pub flow: Flow,
    pub zoom: f32,
    /// 월드 원점이 판 안에서 놓인 자리(화면 px)
    pub pan: (f32, f32),
    pub fit_pending: bool,
    pub viewport: Rc<Cell<Bounds<Pixels>>>,
    pub sel: Option<FlowSel>,
    pub hover: Option<String>,
    hover_dot: Option<(String, char)>,
    /// 고른 도형 도구 — 빈 곳을 누르면 그 자리에 하나 놓고 고르기로 돌아간다
    pub tool: Option<Shape>,
    /// 스페이스를 누르고 있다 — 손바닥: 무엇을 누르든 판만 끌린다(Figma)
    pub space: bool,
    /// 도구 띠의 ? 로 연 조작 카드
    pub help: bool,
    pub curved: bool,
    press: Option<(Point<Pixels>, Hit)>,
    down: Option<Point<Pixels>>,
    drag: Option<FlowDrag>,
    pub undo: Vec<Flow>,
    pub rename: Option<FlowRename>,
    pending_rename: Option<RenameTarget>,
    pub code: Option<Entity<TextareaState>>,
    pub code_open: bool,
    pub fmt: CodeFmt,
    pub code_status: CodeStatus,
    /// 그림이 바뀌어 코드 칸을 다시 써야 한다 — 치는 중이면 손을 뗄 때까지 미룬다
    code_stale: bool,
    code_force: bool,
    /// 마지막으로 코드 칸에 넣은(또는 읽은) 글 — 같은 글의 Change 는 건너뛴다
    code_set: String,
    code_task: Option<Task<()>>,
    /// 파일이 Amber flow 로 안 읽혔다 — 고쳐서 읽힐 때까지 그 글을 들고 있고 저장하지 않는다
    raw: Option<String>,
    pub toast: Option<String>,
    toast_task: Option<Task<()>>,
    pub save_error: Option<String>,
    pub mtime: Option<i64>,
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn seg_dist(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len == 0. {
        0.
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len).clamp(0., 1.)
    };
    dist(p, (a.0 + dx * t, a.1 + dy * t))
}

fn bez(c: &[(f32, f32); 4], t: f32) -> (f32, f32) {
    let u = 1. - t;
    let (a, b, cc, d) = (u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t);
    (
        a * c[0].0 + b * c[1].0 + cc * c[2].0 + d * c[3].0,
        a * c[0].1 + b * c[1].1 + cc * c[2].1 + d * c[3].1,
    )
}

fn snap(v: f32) -> f32 {
    (v / 10.).round() * 10.
}

impl FlowEd {
    pub fn new(flow: Flow, mtime: Option<i64>) -> Self {
        FlowEd {
            flow,
            zoom: 1.,
            pan: (0., 0.),
            fit_pending: true,
            viewport: Rc::default(),
            sel: None,
            hover: None,
            hover_dot: None,
            tool: None,
            space: false,
            help: false,
            curved: true,
            press: None,
            down: None,
            drag: None,
            undo: Vec::new(),
            rename: None,
            pending_rename: None,
            code: None,
            code_open: true,
            fmt: CodeFmt::Mermaid,
            code_status: CodeStatus::Idle,
            code_stale: false,
            code_force: false,
            code_set: String::new(),
            code_task: None,
            raw: None,
            toast: None,
            toast_task: None,
            save_error: None,
            mtime,
        }
    }

    /// Amber flow 로 못 읽은 파일 — 빈 판과 원문(코드 칸, Amber flow 탭)으로 연다
    pub fn broken(raw: String, err: String, mtime: Option<i64>) -> Self {
        let mut e = FlowEd::new(Flow::default(), mtime);
        e.fmt = CodeFmt::Amber;
        e.code_status = CodeStatus::Err(err);
        e.raw = Some(raw);
        e
    }

    fn s(&self, p: (f32, f32)) -> (f32, f32) {
        (p.0 * self.zoom + self.pan.0, p.1 * self.zoom + self.pan.1)
    }

    fn w(&self, s: (f32, f32)) -> (f32, f32) {
        (
            (s.0 - self.pan.0) / self.zoom,
            (s.1 - self.pan.1) / self.zoom,
        )
    }

    fn view(&self) -> (f32, f32) {
        let b = self.viewport.get();
        (f32::from(b.size.width), f32::from(b.size.height))
    }

    fn local(&self, pos: Point<Pixels>) -> (f32, f32) {
        let o = self.viewport.get().origin;
        (f32::from(pos.x - o.x), f32::from(pos.y - o.y))
    }

    /// 화면 자리의 가운데와 크기
    fn rect(&self, n: &Node) -> (f32, f32, f32, f32) {
        let (w, h) = flow::measure(n);
        let (x, y) = self.s((n.x, n.y));
        (x, y, w * self.zoom, h * self.zoom)
    }

    fn dots(&self, n: &Node) -> [((f32, f32), char); 4] {
        let (x, y, w, h) = self.rect(n);
        [
            ((x, y - h / 2. - DOT_OUT), 't'),
            ((x + w / 2. + DOT_OUT, y), 'r'),
            ((x, y + h / 2. + DOT_OUT), 'b'),
            ((x - w / 2. - DOT_OUT, y), 'l'),
        ]
    }

    fn sel_node(&self) -> Option<&Node> {
        match &self.sel {
            Some(FlowSel::Node(id)) => self.flow.node(id),
            _ => None,
        }
    }

    fn screen_route(&self, i: usize) -> Option<flow::Route> {
        let e = self.flow.edges.get(i)?;
        let (a, b) = (self.flow.node(&e.from)?, self.flow.node(&e.to)?);
        let mut r = flow::route(self.flow.dir, a, b, self.curved);
        for seg in &mut r.segs {
            for p in seg.iter_mut() {
                *p = self.s(*p);
            }
        }
        r.label = self.s(r.label);
        Some(r)
    }

    fn code_text(&self) -> String {
        if let Some(raw) = &self.raw {
            return raw.clone();
        }
        match self.fmt {
            CodeFmt::Mermaid => flow::to_mermaid(&self.flow),
            CodeFmt::Amber => flow::to_text(&self.flow),
        }
    }

    /// 손이 올라간 노드(잇기 점까지 넉넉히)와 그 손 아래의 점
    pub fn hover_at(&self, s: (f32, f32)) -> (Option<String>, Option<(String, char)>) {
        let reach = DOT_OUT + DOT_R + 6.;
        let node = self.flow.nodes.iter().rev().find(|n| {
            let (x, y, w, h) = self.rect(n);
            (s.0 - x).abs() <= w / 2. + reach && (s.1 - y).abs() <= h / 2. + reach
        });
        let dot = node.and_then(|n| {
            self.dots(n)
                .into_iter()
                .find(|(p, _)| dist(*p, s) <= DOT_R + 5.)
                .map(|(_, side)| (n.id.clone(), side))
        });
        (node.map(|n| n.id.clone()), dot)
    }

    /// 판 안의 점 s 에 무엇이 있나 — 고른 노드의 손잡이, 잇기 점, 노드(위에 그린 것부터), 선, 빈 곳 순
    pub fn hit(&self, s: (f32, f32)) -> Hit {
        if let Some(n) = self.sel_node() {
            let (x, y, w, h) = self.rect(n);
            let (fw, fh) = (w / 2. + FRAME, h / 2. + FRAME);
            for (c, (cx, cy)) in [
                (Corner::NW, (x - fw, y - fh)),
                (Corner::NE, (x + fw, y - fh)),
                (Corner::SE, (x + fw, y + fh)),
                (Corner::SW, (x - fw, y + fh)),
            ] {
                if (s.0 - cx).abs() <= HANDLE / 2. + 3. && (s.1 - cy).abs() <= HANDLE / 2. + 3. {
                    return Hit::Corner(n.id.clone(), c);
                }
            }
        }
        if let (_, Some((id, _))) = self.hover_at(s) {
            return Hit::Dot(id);
        }
        if let Some(n) = self.flow.nodes.iter().rev().find(|n| {
            let (x, y, w, h) = self.rect(n);
            (s.0 - x).abs() <= w / 2. && (s.1 - y).abs() <= h / 2.
        }) {
            return Hit::Node(n.id.clone());
        }
        for i in 0..self.flow.edges.len() {
            let Some(r) = self.screen_route(i) else {
                continue;
            };
            let mut last = r.segs[0][0];
            for seg in &r.segs {
                for k in 1..=12 {
                    let p = bez(seg, k as f32 / 12.);
                    if seg_dist(s, last, p) <= 7. {
                        return Hit::Edge(i);
                    }
                    last = p;
                }
            }
        }
        Hit::Empty
    }

    /// 판에 맞춘다 — 노드와 돌아가는 선까지 다 보이게, 100% 보다 키우지는 않는다
    pub fn fit(&mut self) -> bool {
        let (vw, vh) = self.view();
        if vw <= 0. || vh <= 0. {
            return false;
        }
        if self.flow.nodes.is_empty() {
            self.zoom = 1.;
            self.pan = (0., 0.);
            return true;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let mut grow = |(x, y): (f32, f32)| {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        };
        for n in &self.flow.nodes {
            let (w, h) = flow::measure(n);
            grow((n.x - w / 2., n.y - h / 2.));
            grow((n.x + w / 2., n.y + h / 2.));
        }
        for e in &self.flow.edges {
            if let (Some(a), Some(b)) = (self.flow.node(&e.from), self.flow.node(&e.to)) {
                for seg in flow::route(self.flow.dir, a, b, self.curved).segs {
                    seg.into_iter().for_each(&mut grow);
                }
            }
        }
        let (bw, bh) = ((x1 - x0).max(1.), (y1 - y0).max(1.));
        let (side, top, bottom) = (48., 56., 84.);
        let z = ((vw - side * 2.) / bw)
            .min((vh - top - bottom) / bh)
            .clamp(MIN_ZOOM, 1.);
        self.zoom = z;
        self.pan = (
            (vw - bw * z) / 2. - x0 * z,
            top + ((vh - top - bottom) - bh * z) / 2. - y0 * z,
        );
        true
    }

    /// 판 안의 점 p 를 붙잡고 확대/축소
    pub fn zoom_at(&mut self, factor: f32, p: (f32, f32)) {
        let new = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let r = new / self.zoom;
        self.pan = (p.0 - (p.0 - self.pan.0) * r, p.1 - (p.1 - self.pan.1) * r);
        self.zoom = new;
    }

    fn zoom_center(&mut self, factor: f32) {
        let (w, h) = self.view();
        self.zoom_at(factor, (w / 2., h / 2.));
    }

    /// 고른 것이 사라졌으면(되돌리기, 코드) 푼다
    fn keep_sel_valid(&mut self) {
        let ok = match &self.sel {
            Some(FlowSel::Node(id)) => self.flow.node(id).is_some(),
            Some(FlowSel::Edge(i)) => *i < self.flow.edges.len(),
            None => true,
        };
        if !ok {
            self.sel = None;
        }
    }

    /// 바꾸기 전 모습을 되돌리기에 쌓는다
    fn remember(&mut self, before: Flow) {
        self.undo.push(before);
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
    }

    fn add_node(&mut self, at: (f32, f32), shape: Shape) -> String {
        let label = t("diagrams.flow.newNode");
        let id = self.flow.fresh_id(&label);
        self.flow.nodes.push(Node {
            id: id.clone(),
            label,
            shape,
            x: snap(at.0),
            y: snap(at.1),
            size: None,
        });
        self.sel = Some(FlowSel::Node(id.clone()));
        id
    }
}

/// 칠할 것 — 그리기 전에 화면 좌표로 다 계산해 둔다
struct Scene {
    grid: (f32, (f32, f32), Hsla),
    edges: Vec<(flow::Route, Style, Hsla, f32)>,
    nodes: Vec<(Shape, (f32, f32), (f32, f32), Hsla, f32)>,
    ghost: Option<((f32, f32), (f32, f32))>,
    z: f32,
    fill: Hsla,
    diamond: Hsla,
    accent: Hsla,
}

const K: f32 = 0.552_284_8;

/// 반 타원을 곡선 둘로 — from_left 면 왼쪽 끝에서 오른쪽 끝으로, over 면 위로 지난다
fn half_ellipse(
    b: &mut PathBuilder,
    c: (f32, f32),
    r: (f32, f32),
    from_left: bool,
    over: bool,
    pt: &impl Fn((f32, f32)) -> Point<Pixels>,
) {
    let (sx, sy) = (
        if from_left { 1. } else { -1. },
        if over { -1. } else { 1. },
    );
    let (cx, cy, rx, ry) = (c.0, c.1, r.0, r.1);
    b.cubic_bezier_to(
        pt((cx, cy + sy * ry)),
        pt((cx - sx * rx, cy + sy * K * ry)),
        pt((cx - sx * K * rx, cy + sy * ry)),
    );
    b.cubic_bezier_to(
        pt((cx + sx * rx, cy)),
        pt((cx + sx * K * rx, cy + sy * ry)),
        pt((cx + sx * rx, cy + sy * K * ry)),
    );
}

fn paint_scene(b: Bounds<Pixels>, sc: &Scene, window: &mut Window) {
    let o = (f32::from(b.origin.x), f32::from(b.origin.y));
    let pt = |p: (f32, f32)| point(px(o.0 + p.0), px(o.1 + p.1));
    let (bw, bh) = (f32::from(b.size.width), f32::from(b.size.height));
    let z = sc.z;
    // 점 격자 — 확대에 따라 간격이 늘고 줄며 너무 촘촘하면 두 배씩 성기게
    let (step, off, dot) = sc.grid;
    let mut y = off.1;
    while y < bh {
        let mut x = off.0;
        while x < bw {
            window.paint_quad(quad(
                Bounds::new(pt((x - 1., y - 1.)), size(px(2.), px(2.))),
                Corners::all(px(1.)),
                dot,
                px(0.),
                transparent_black(),
                BorderStyle::default(),
            ));
            x += step;
        }
        y += step;
    }
    for (r, style, color, width) in &sc.edges {
        let mut p = PathBuilder::stroke(px(*width));
        if *style == Style::Dotted {
            let u = z.max(0.6);
            p = p.dash_array(&[px(5. * u), px(4. * u)]);
        }
        p.move_to(pt(r.segs[0][0]));
        for s in &r.segs {
            p.cubic_bezier_to(pt(s[3]), pt(s[1]), pt(s[2]));
        }
        if let Ok(path) = p.build() {
            window.paint_path(path, *color);
        }
        // 화살촉 — 끝에서 마지막 제어점 쪽(겹치면 그 앞 점)으로
        let tip = r.segs[1][3];
        let from = [r.segs[1][2], r.segs[1][1], r.segs[1][0], r.segs[0][0]]
            .into_iter()
            .find(|q| dist(*q, tip) > 0.5)
            .unwrap_or((tip.0 - 1., tip.1));
        let d = dist(from, tip);
        let (dx, dy) = ((tip.0 - from.0) / d, (tip.1 - from.1) / d);
        let len = 9. * z.clamp(0.6, 1.6) * if *style == Style::Thick { 1.3 } else { 1. };
        let base = (tip.0 - dx * len, tip.1 - dy * len);
        let half = len * 0.5;
        let mut a = PathBuilder::fill();
        a.add_polygon(
            &[
                pt(tip),
                pt((base.0 - dy * half, base.1 + dx * half)),
                pt((base.0 + dy * half, base.1 - dx * half)),
            ],
            true,
        );
        if let Ok(path) = a.build() {
            window.paint_path(path, *color);
        }
    }
    for (shape, (x, y), (w, h), stroke, width) in &sc.nodes {
        let (x, y, w, h) = (*x, *y, *w, *h);
        let r = Bounds::new(pt((x - w / 2., y - h / 2.)), size(px(w), px(h)));
        let outline = |b: &mut PathBuilder| match shape {
            Shape::Diamond => {
                b.move_to(pt((x, y - h / 2.)));
                b.line_to(pt((x + w / 2., y)));
                b.line_to(pt((x, y + h / 2.)));
                b.line_to(pt((x - w / 2., y)));
                b.close();
            }
            _ => {
                let ry = (7. * z).min(h / 4.);
                let (top, bot) = (y - h / 2. + ry, y + h / 2. - ry);
                b.move_to(pt((x - w / 2., top)));
                half_ellipse(b, (x, top), (w / 2., ry), true, true, &pt);
                b.line_to(pt((x + w / 2., bot)));
                half_ellipse(b, (x, bot), (w / 2., ry), false, false, &pt);
                b.close();
            }
        };
        match shape {
            Shape::Rect | Shape::Round | Shape::Circle => {
                let radius = if *shape == Shape::Rect {
                    10. * z
                } else {
                    h.min(w) / 2.
                };
                window.paint_quad(quad(
                    r,
                    Corners::all(px(radius)),
                    sc.fill,
                    px(*width),
                    *stroke,
                    BorderStyle::default(),
                ));
            }
            Shape::Diamond | Shape::Db => {
                let mut f = PathBuilder::fill();
                outline(&mut f);
                if let Ok(path) = f.build() {
                    window.paint_path(
                        path,
                        if *shape == Shape::Diamond {
                            sc.diamond
                        } else {
                            sc.fill
                        },
                    );
                }
                let mut s = PathBuilder::stroke(px(*width));
                outline(&mut s);
                if *shape == Shape::Db {
                    // 윗면의 앞 테두리
                    let ry = (7. * z).min(h / 4.);
                    let top = y - h / 2. + ry;
                    s.move_to(pt((x - w / 2., top)));
                    half_ellipse(&mut s, (x, top), (w / 2., ry), true, false, &pt);
                }
                if let Ok(path) = s.build() {
                    window.paint_path(path, *stroke);
                }
            }
        }
    }
    if let Some((a, b)) = sc.ghost {
        let mut p = PathBuilder::stroke(px(1.6)).dash_array(&[px(4.), px(4.)]);
        p.move_to(pt(a));
        p.line_to(pt(b));
        if let Ok(path) = p.build() {
            window.paint_path(path, sc.accent);
        }
    }
}

/// 새 .flow 파일의 첫 그림 — 시작, 단계, 끝 셋이 이어진 것
pub fn template() -> String {
    let node = |id: &str, key: &str, shape: Shape| Node {
        id: id.into(),
        label: t(key),
        shape,
        x: 0.,
        y: 0.,
        size: None,
    };
    let edge = |a: &str, b: &str| flow::Edge {
        from: a.into(),
        to: b.into(),
        label: String::new(),
        style: Style::Solid,
    };
    let mut f = Flow {
        dir: flow::Dir::LR,
        nodes: vec![
            node("start", "diagrams.flow.tpl.start", Shape::Round),
            node("step", "diagrams.flow.tpl.step", Shape::Rect),
            node("done", "diagrams.flow.tpl.done", Shape::Round),
        ],
        edges: vec![edge("start", "step"), edge("step", "done")],
    };
    flow::layout(&mut f, &Default::default());
    flow::to_text(&f)
}

pub fn is_flow(rel: &str) -> bool {
    rel.to_lowercase().ends_with(amber_gpui::vault::FLOW_EXT)
}

impl Spike {
    fn fed(&mut self) -> Option<&mut FlowEd> {
        self.diagrams.flow.as_mut()
    }

    /// 파일에 바로 쓴다 — 못 읽은 원문을 들고 있는 동안은 쓰지 않는다(빈 그림이 원문을 덮는다)
    fn flow_save(&mut self) {
        let Some(rel) = self.diagrams.selected.clone() else {
            return;
        };
        let tree = tree_of(&self.db, Which::Diagrams);
        let Some(ed) = self.diagrams.flow.as_mut() else {
            return;
        };
        ed.code_stale = true;
        if ed.raw.is_some() {
            return;
        }
        let text = flow::to_text(&ed.flow);
        match tree.write_file(&rel, &text) {
            Ok(()) => {
                ed.save_error = None;
                ed.mtime = tree.mtime(&rel);
                self.diagrams.mtime = ed.mtime;
                self.diagrams.body = text;
            }
            Err(e) => ed.save_error = Some(e),
        }
    }

    /// 바꾼 뒤 — before 를 되돌리기에 쌓고 저장. 그대로면 아무것도 안 한다
    fn flow_changed(&mut self, before: Flow) {
        let Some(ed) = self.fed() else { return };
        if ed.flow == before {
            return;
        }
        ed.remember(before);
        ed.keep_sel_valid();
        self.flow_save();
    }

    fn flow_toast(&mut self, text: String, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(2200))
                .await;
            let _ = this.update(cx, |s, cx| {
                if let Some(ed) = s.fed() {
                    ed.toast = None;
                }
                cx.notify();
            });
        });
        if let Some(ed) = self.fed() {
            ed.toast = Some(text);
            ed.toast_task = Some(task);
        }
    }

    pub(crate) fn flow_undo(&mut self) {
        let Some(ed) = self.fed() else { return };
        let Some(prev) = ed.undo.pop() else { return };
        ed.flow = prev;
        ed.keep_sel_valid();
        self.flow_save();
    }

    pub(crate) fn flow_tidy(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = self.fed() else { return };
        let before = ed.flow.clone();
        flow::layout(&mut ed.flow, &Default::default());
        ed.fit_pending = true;
        self.flow_changed(before);
        self.flow_toast(t("diagrams.flow.toast.tidied"), cx);
    }

    fn flow_delete_sel(&mut self) {
        let Some(ed) = self.fed() else { return };
        let before = ed.flow.clone();
        match ed.sel.take() {
            Some(FlowSel::Node(id)) => ed.flow.remove_node(&id),
            Some(FlowSel::Edge(i)) if i < ed.flow.edges.len() => {
                ed.flow.edges.remove(i);
            }
            _ => return,
        }
        self.flow_changed(before);
    }

    /// 코드 칸의 글을 그림에 얹는다 — Mermaid 는 자리를 지키며 합치고, Amber flow 는 통째로 바꾼다
    pub(crate) fn flow_apply_code(&mut self, text: String, cx: &mut Context<Self>) {
        let Some(ed) = self.fed() else { return };
        ed.code_set = text.clone();
        let read = match ed.fmt {
            CodeFmt::Mermaid => {
                flow::parse_mermaid(&text).map(|p| flow::merge_mermaid(&ed.flow, p))
            }
            CodeFmt::Amber => flow::parse(&text).map(|f| (f, Vec::new())),
        };
        let (next, fresh) = match read {
            Ok(r) => r,
            Err(e) => {
                ed.code_status = CodeStatus::Err(e);
                return;
            }
        };
        ed.code_status = CodeStatus::Ok;
        let dir_changed = next.dir != ed.flow.dir;
        let before = std::mem::replace(&mut ed.flow, next);
        // 원문을 고쳐 읽혔다 — 이제부터 저장한다
        let was_raw = ed.raw.take().is_some();
        // 새 노드가 판 밖에 떨어졌으면 따라간다
        let (vw, vh) = ed.view();
        let out = fresh.iter().any(|id| {
            ed.flow.node(id).is_some_and(|n| {
                let (x, y) = ed.s((n.x, n.y));
                x < 40. || y < 40. || x > vw - 40. || y > vh - 80.
            })
        });
        if dir_changed || fresh.len() > 3 || out || was_raw {
            ed.fit_pending = true;
        }
        if was_raw {
            // 원문을 고쳐 처음 읽혔다 — 빈 그림을 되돌리기에 쌓지 않고 바로 저장한다
            ed.undo.clear();
            ed.keep_sel_valid();
            self.flow_save();
        } else {
            self.flow_changed(before);
        }
        if !fresh.is_empty() {
            self.flow_toast(
                t_with(
                    "diagrams.flow.toast.added",
                    &[("n", &fresh.len().to_string())],
                ),
                cx,
            );
        }
    }

    pub(crate) fn flow_set_fmt(&mut self, fmt: CodeFmt) {
        let Some(ed) = self.fed() else { return };
        if ed.fmt == fmt {
            return;
        }
        // 못 읽은 원문은 Amber flow 탭에만 있다 — 글이 없는 Mermaid 로 넘어가며 원문을 버리지 않는다
        if ed.raw.is_some() {
            return;
        }
        ed.fmt = fmt;
        ed.code_status = CodeStatus::Idle;
        ed.code_task = None;
        ed.code_stale = true;
        ed.code_force = true;
    }

    /// 그림마다 — 창이 있어야 만드는 것들(코드 칸, 이름 입력칸)과 맞추기
    pub(crate) fn prepare_flow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ed) = self.diagrams.flow.as_mut() else {
            return;
        };
        if ed.code.is_none() {
            let text = ed.code_text();
            ed.code_set = text.clone();
            // 코드 칸은 줄을 접지 않는다 — Amber flow 의 칸 맞춤이 깨진다(넘치면 옆으로 굴린다)
            let state = cx.new(|cx| {
                let mut s = TextareaState::new(window, cx);
                s.set_soft_wrap(false, window, cx);
                s.set_value(text, window, cx);
                s
            });
            cx.subscribe_in(&state, window, |this, input, ev: &InputEvent, _, cx| {
                let id = input.entity_id();
                let Some(ed) = this.diagrams.flow.as_mut() else {
                    return;
                };
                if ed.code.as_ref().map(|c| c.entity_id()) != Some(id) {
                    return;
                }
                match ev {
                    InputEvent::Change => {
                        let text = input.read(cx).value().to_string();
                        if text == ed.code_set {
                            return;
                        }
                        ed.code_status = CodeStatus::Reading;
                        ed.code_task = Some(cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(320))
                                .await;
                            let _ = this.update(cx, |s, cx| {
                                s.flow_apply_code(text, cx);
                                cx.notify();
                            });
                        }));
                        cx.notify();
                    }
                    // 손을 떼면 그림 쪽 글로 다시 맞춘다(틀린 글은 고칠 수 있게 그대로 둔다)
                    InputEvent::Blur if !matches!(ed.code_status, CodeStatus::Err(_)) => {
                        ed.code_stale = true;
                        cx.notify();
                    }
                    _ => {}
                }
            })
            .detach();
            ed.code = Some(state);
            ed.code_stale = false;
        }
        if let Some(code) = ed.code.clone() {
            let focused = code.read(cx).focus_handle(cx).is_focused(window);
            if ed.code_stale && (!focused || ed.code_force) && ed.code_task.is_none() {
                let text = ed.code_text();
                if text != code.read(cx).value().as_ref() {
                    let t2 = text.clone();
                    code.update(cx, |s, cx| s.set_value(t2, window, cx));
                }
                ed.code_set = text;
                ed.code_stale = false;
                ed.code_force = false;
            }
            // 읽기를 마친 일은 치우고, 다음 그림에서 글을 맞출 수 있게 한다
            if ed.code_status != CodeStatus::Reading {
                ed.code_task = None;
            }
        }
        if let Some(target) = ed.pending_rename.take() {
            let value = match &target {
                RenameTarget::Node(id) => ed.flow.node(id).map(|n| n.label.clone()),
                RenameTarget::Edge(i) => ed.flow.edges.get(*i).map(|e| e.label.clone()),
            };
            if let Some(value) = value {
                let len = value.len();
                let input = cx.new(|cx| {
                    let mut s = InputState::new(window, cx);
                    s.set_value(value, window, cx);
                    s
                });
                cx.subscribe_in(
                    &input,
                    window,
                    |this, input, ev: &InputEvent, window, cx| {
                        let mine = this
                            .diagrams
                            .flow
                            .as_ref()
                            .and_then(|e| e.rename.as_ref())
                            .is_some_and(|r| r.input.entity_id() == input.entity_id());
                        if !mine {
                            return;
                        }
                        if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                            this.flow_finish_rename(true, window, cx);
                            cx.notify();
                        }
                    },
                )
                .detach();
                input.update(cx, |s, cx| {
                    s.focus(window, cx);
                    s.set_selected_range(0..len, cx);
                });
                ed.rename = Some(FlowRename { input, target });
            }
        }
        if ed.fit_pending && ed.fit() {
            ed.fit_pending = false;
        }
    }

    /// 이름 입력을 닫는다 — ok 면 글을 얹는다(빈 노드 이름은 그대로 둔다). 판으로 포커스를 돌린다
    pub(crate) fn flow_finish_rename(
        &mut self,
        ok: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ed) = self.fed() else { return };
        let Some(r) = ed.rename.take() else { return };
        let value = r.input.read(cx).value().trim().to_string();
        if ok {
            let before = ed.flow.clone();
            match r.target {
                RenameTarget::Node(id) if !value.is_empty() => {
                    if let Some(n) = ed.flow.node_mut(&id) {
                        n.label = value;
                    }
                }
                RenameTarget::Edge(i) => {
                    if let Some(e) = ed.flow.edges.get_mut(i) {
                        e.label = value;
                    }
                }
                _ => {}
            }
            self.flow_changed(before);
        }
        self.focus.focus(window, cx);
    }

    /// 판을 눌렀다 — 고르기는 바로, 옮기기, 크기, 잇기, 판 끌기는 끌기가 시작될 때(flow_drag_start)
    fn flow_press(&mut self, pos: Point<Pixels>) {
        let Some(ed) = self.fed() else { return };
        ed.down = Some(pos);
        if ed.space {
            ed.press = Some((pos, Hit::Empty));
            return;
        }
        let s = ed.local(pos);
        let hit = ed.hit(s);
        match &hit {
            Hit::Node(id) => ed.sel = Some(FlowSel::Node(id.clone())),
            Hit::Edge(i) => ed.sel = Some(FlowSel::Edge(*i)),
            Hit::Empty => {
                if let Some(shape) = ed.tool.take() {
                    let before = ed.flow.clone();
                    let at = ed.w(s);
                    ed.add_node(at, shape);
                    self.flow_changed(before);
                    return;
                }
                ed.sel = None;
            }
            Hit::Corner(..) | Hit::Dot(_) => {}
        }
        ed.press = Some((pos, hit));
    }

    fn flow_drag_start(&mut self) {
        let Some(ed) = self.fed() else { return };
        let Some((start, hit)) = ed.press.take() else {
            return;
        };
        let p = ed.w(ed.local(start));
        ed.drag = match hit {
            Hit::Node(id) => ed.flow.node(&id).map(|n| FlowDrag::Move {
                dx: p.0 - n.x,
                dy: p.1 - n.y,
                id,
                before: ed.flow.clone(),
                moved: false,
            }),
            Hit::Corner(id, corner) => ed.flow.node(&id).map(|n| FlowDrag::Resize {
                size0: flow::measure(n),
                at0: (n.x, n.y),
                id,
                corner,
                p0: p,
                before: ed.flow.clone(),
                moved: false,
            }),
            Hit::Dot(from) => Some(FlowDrag::Connect {
                from,
                at: p,
                target: None,
            }),
            Hit::Empty => Some(FlowDrag::Pan {
                start,
                pan0: ed.pan,
            }),
            Hit::Edge(_) => None,
        };
    }

    /// 끄는 중 — 판 밖으로 나가도 따라간다. 바뀌었으면 true
    pub(crate) fn flow_drag_to(&mut self, pos: Point<Pixels>) -> bool {
        let Some(ed) = self.fed() else { return false };
        let p = ed.w(ed.local(pos));
        let target_at = |ed: &FlowEd, from: &str| {
            let s = ed.s(p);
            ed.flow
                .nodes
                .iter()
                .rev()
                .find(|n| {
                    let (x, y, w, h) = ed.rect(n);
                    n.id != from && (s.0 - x).abs() <= w / 2. && (s.1 - y).abs() <= h / 2.
                })
                .map(|n| n.id.clone())
        };
        let found = match &ed.drag {
            Some(FlowDrag::Connect { from, .. }) => target_at(ed, from),
            _ => None,
        };
        match ed.drag.as_mut() {
            None => return false,
            Some(FlowDrag::Pan { start, pan0 }) => {
                ed.pan = (
                    pan0.0 + f32::from(pos.x - start.x),
                    pan0.1 + f32::from(pos.y - start.y),
                );
            }
            Some(FlowDrag::Move {
                id, dx, dy, moved, ..
            }) => {
                let (x, y) = (snap(p.0 - *dx), snap(p.1 - *dy));
                *moved = true;
                if let Some(n) = ed.flow.node_mut(id) {
                    n.x = x;
                    n.y = y;
                }
            }
            Some(FlowDrag::Resize {
                id,
                corner,
                p0,
                size0,
                at0,
                moved,
                ..
            }) => {
                // 맞은편 모서리는 그 자리 — 크기는 10 단위
                let sx = if matches!(corner, Corner::NE | Corner::SE) {
                    1.
                } else {
                    -1.
                };
                let sy = if matches!(corner, Corner::SE | Corner::SW) {
                    1.
                } else {
                    -1.
                };
                let w = snap(size0.0 + sx * (p.0 - p0.0)).max(60.);
                let h = snap(size0.1 + sy * (p.1 - p0.1)).max(32.);
                *moved = true;
                let (x, y) = (
                    at0.0 + sx * (w - size0.0) / 2.,
                    at0.1 + sy * (h - size0.1) / 2.,
                );
                if let Some(n) = ed.flow.node_mut(id) {
                    n.size = Some((w, h));
                    n.x = x;
                    n.y = y;
                }
            }
            Some(FlowDrag::Connect { at, target, .. }) => {
                *at = p;
                *target = found;
            }
        }
        true
    }

    /// 놓았다 — 옮기기와 크기는 저장, 잇기는 노드 위면 선, 빈 곳이면(60 넘게 끌었을 때) 새 노드와 선
    /// 그림마다 끌기가 없으면 불린다(창 밖에서 놓은 끌기 마무리) — 누른 자리(press)는 건드리지 않는다:
    /// 누르고 끌기가 시작되기 전 그림에서 지우면 끌기가 시작되지 않는다
    pub(crate) fn flow_drop(&mut self) {
        let Some(ed) = self.fed() else { return };
        let Some(drag) = ed.drag.take() else { return };
        match drag {
            FlowDrag::Move {
                before,
                moved: true,
                ..
            }
            | FlowDrag::Resize {
                before,
                moved: true,
                ..
            } => self.flow_changed(before),
            FlowDrag::Connect { from, at, target } => {
                let before = ed.flow.clone();
                let Some(origin) = ed.flow.node(&from).cloned() else {
                    return;
                };
                match target {
                    Some(to) => {
                        if ed.flow.edges.iter().any(|e| e.from == from && e.to == to) {
                            return;
                        }
                        ed.flow.edges.push(flow::Edge {
                            from,
                            to,
                            label: String::new(),
                            style: Style::Solid,
                        });
                        ed.sel = Some(FlowSel::Edge(ed.flow.edges.len() - 1));
                    }
                    None if dist(at, (origin.x, origin.y)) > 60. => {
                        let shape = if origin.shape == Shape::Diamond {
                            Shape::Rect
                        } else {
                            origin.shape
                        };
                        let id = ed.add_node(at, shape);
                        ed.flow.edges.push(flow::Edge {
                            from,
                            to: id.clone(),
                            label: String::new(),
                            style: Style::Solid,
                        });
                        ed.pending_rename = Some(RenameTarget::Node(id));
                    }
                    None => return,
                }
                self.flow_changed(before);
            }
            _ => {}
        }
    }

    /// 두 번 누르기 — 노드, 선은 이름 바꾸기, 빈 곳은 새 노드(바로 이름 입력)
    fn flow_double(&mut self, pos: Point<Pixels>) {
        let Some(ed) = self.fed().filter(|ed| !ed.space) else {
            return;
        };
        let s = ed.local(pos);
        match ed.hit(s) {
            Hit::Node(id) => {
                ed.sel = Some(FlowSel::Node(id.clone()));
                ed.pending_rename = Some(RenameTarget::Node(id));
            }
            Hit::Edge(i) => {
                ed.sel = Some(FlowSel::Edge(i));
                ed.pending_rename = Some(RenameTarget::Edge(i));
            }
            Hit::Empty => {
                let before = ed.flow.clone();
                let at = ed.w(s);
                let id = ed.add_node(at, Shape::Rect);
                ed.pending_rename = Some(RenameTarget::Node(id));
                self.flow_changed(before);
            }
            Hit::Corner(..) | Hit::Dot(_) => {}
        }
    }

    /// 판에 손이 있을 때의 키. 받았으면 true
    pub(crate) fn flow_key(&mut self, ks: &Keystroke) -> bool {
        let Some(ed) = self.fed() else { return false };
        let m = &ks.modifiers;
        let key = ks.key.as_str();
        if m.platform && !m.alt && !m.control {
            match key {
                "z" if !m.shift => self.flow_undo(),
                "=" | "+" => ed.zoom_center(1.2),
                "-" => ed.zoom_center(1. / 1.2),
                "0" => ed.fit_pending = true,
                _ => return false,
            }
            return true;
        }
        if m.platform || m.control || m.alt {
            return false;
        }
        match key {
            "delete" | "backspace" if ed.sel.is_some() => self.flow_delete_sel(),
            "enter" => match ed.sel.clone() {
                Some(FlowSel::Node(id)) => ed.pending_rename = Some(RenameTarget::Node(id)),
                Some(FlowSel::Edge(i)) => ed.pending_rename = Some(RenameTarget::Edge(i)),
                None => return false,
            },
            "space" => {
                ed.space = true;
                ed.hover = None;
                ed.hover_dot = None;
            }
            "v" => ed.tool = None,
            "r" => ed.tool = Some(Shape::Rect),
            "o" => ed.tool = Some(Shape::Round),
            "d" => ed.tool = Some(Shape::Diamond),
            "b" => ed.tool = Some(Shape::Db),
            "escape" if ed.help => ed.help = false,
            "escape" if ed.sel.is_some() || ed.tool.is_some() => {
                ed.sel = None;
                ed.tool = None;
            }
            _ => return false,
        }
        true
    }

    /// Esc 가 이름 입력칸에서 왔다 — 바꾸지 않고 닫는다
    pub(crate) fn flow_escape_rename(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self
            .diagrams
            .flow
            .as_ref()
            .is_some_and(|e| e.rename.is_some())
        {
            self.flow_finish_rename(false, window, cx);
            return true;
        }
        false
    }

    fn flow_wheel(&mut self, e: &ScrollEvent) {
        let Some(ed) = self.fed() else { return };
        let (dx, dy) = match e.delta {
            ScrollDelta::Pixels(p) => (f32::from(p.x), f32::from(p.y)),
            ScrollDelta::Lines(l) => (l.x * 30., l.y * 30.),
        };
        if e.modifiers.platform || e.modifiers.control {
            let k = if e.modifiers.control { 0.01 } else { 0.0025 };
            let p = ed.local(e.position);
            ed.zoom_at((dy.clamp(-120., 120.) * k).exp(), p);
        } else {
            ed.pan = (ed.pan.0 + dx, ed.pan.1 + dy);
        }
    }

    /// 손이 노드 근처를 지나면 잇기 점을 띄운다
    fn flow_hover(&mut self, pos: Point<Pixels>) -> bool {
        let Some(ed) = self.fed() else { return false };
        if ed.drag.is_some() || ed.space {
            return false;
        }
        let (node, dot) = ed.hover_at(ed.local(pos));
        let changed = node != ed.hover || dot != ed.hover_dot;
        ed.hover = node;
        ed.hover_dot = dot;
        changed
    }

    /// .mmd 플로우차트 → 같은 이름의 .flow(이미 있으면 그걸 연다). 원본 .mmd 는 그대로 둔다
    pub(crate) fn convert_to_flow(&mut self, cx: &mut Context<Self>) {
        let Some(rel) = self.diagrams.selected.clone() else {
            return;
        };
        let Ok(parsed) = flow::parse_mermaid(&self.diagrams.body) else {
            return;
        };
        let stem = match rel.rfind('.') {
            Some(i) if !rel[i..].contains('/') => &rel[..i],
            _ => &rel,
        };
        let target = format!("{stem}{}", amber_gpui::vault::FLOW_EXT);
        let tree = tree_of(&self.db, Which::Diagrams);
        if tree.mtime(&target).is_none() {
            let (f, _) = flow::merge_mermaid(&Flow::default(), parsed);
            if let Err(e) = tree.write_file(&target, &flow::to_text(&f)) {
                self.diagrams.read_error = Some(e);
                return;
            }
        }
        self.reload_tree(Which::Diagrams);
        self.open_diagram(&target, cx);
    }

    /// 머리줄 오른쪽 — 저장 상태, 각지게/둥글게, 정리, 코드 판 켜고 끄기
    pub(crate) fn flow_actions(&self, k: &Tokens, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(ed) = self.diagrams.flow.as_ref() else {
            return Vec::new();
        };
        let reduce = cx.reduce_motion();
        let status = match (&ed.save_error, ed.raw.is_some()) {
            (Some(e), _) => div()
                .tag("flow-save-error")
                .max_w(px(220.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(11.))
                .text_color(k.danger)
                .child(t_with("diagrams.flow.saveFailed", &[("msg", e)])),
            (None, true) => div(),
            (None, false) => div()
                .tag("flow-saved")
                .font_family(crate::markdown::MONO)
                .text_size(px(11.))
                .text_color(k.text_3)
                .child(t("diagrams.flow.saved")),
        };
        let line = if ed.curved { 1 } else { 0 };
        let lines =
            crate::segmented::bar("flow-line", line, crate::segmented::Size::Small, k, reduce)
                .children(
                    [
                        (0, "diagrams.layout.elk", false),
                        (1, "diagrams.layout.dagre", true),
                    ]
                    .map(|(i, key, curved)| {
                        crate::segmented::item(
                            "flow-line",
                            i,
                            i == line,
                            crate::segmented::Size::Small,
                            k,
                        )
                        .id(SharedString::from(format!("flow-line-{i}")))
                        .tag(if curved {
                            "flow-curved"
                        } else {
                            "flow-angular"
                        })
                        .child(t(key))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(ed) = this.fed() {
                                ed.curved = curved;
                            }
                            cx.notify();
                        }))
                    }),
                );
        let tidy = button("flow-tidy", k, false, false)
            .child(icon("tidy", 14.).text_color(k.text_2))
            .child(t("diagrams.flow.tidy"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.flow_tidy(cx);
                cx.notify();
            }));
        let code = button("flow-code-toggle", k, !ed.code_open, false)
            .child(icon("code", 14.).text_color(if ed.code_open { k.text } else { k.text_2 }))
            .child(t("diagrams.flow.code"))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(ed) = this.fed() {
                    ed.code_open = !ed.code_open;
                    ed.fit_pending = true;
                }
                cx.notify();
            }));
        vec![
            status.into_any_element(),
            lines.into_any_element(),
            tidy.into_any_element(),
            code.into_any_element(),
        ]
    }

    /// 판(왼쪽) + 코드 판(오른쪽)
    pub(crate) fn flow_body(&self, k: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(ed) = self.diagrams.flow.as_ref() else {
            return div();
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(self.flow_stage(ed, k, cx))
            .when(ed.code_open, |d| d.child(self.flow_code(ed, k, cx)))
    }

    fn flow_stage(&self, ed: &FlowEd, k: &Tokens, cx: &mut Context<Self>) -> Stateful<Div> {
        let z = ed.zoom;
        let accent = k.warning;
        let renaming = |rt: &RenameTarget| ed.rename.as_ref().is_some_and(|r| &r.target == rt);
        let drop_target = match &ed.drag {
            Some(FlowDrag::Connect { target, .. }) => target.clone(),
            _ => None,
        };
        let sel_edge = match ed.sel {
            Some(FlowSel::Edge(i)) => Some(i),
            _ => None,
        };
        let sel_node = match &ed.sel {
            Some(FlowSel::Node(id)) => Some(id.clone()),
            _ => None,
        };
        let mut step = 20. * z;
        while step < 14. {
            step *= 2.;
        }
        let scene = Scene {
            grid: (
                step,
                (ed.pan.0.rem_euclid(step), ed.pan.1.rem_euclid(step)),
                k.border_strong,
            ),
            edges: (0..ed.flow.edges.len())
                .filter_map(|i| {
                    let r = ed.screen_route(i)?;
                    let e = &ed.flow.edges[i];
                    let on = sel_edge == Some(i);
                    let base: f32 = if e.style == Style::Thick { 3. } else { 1.5 };
                    let width = (if on { base.max(2.2) } else { base } * z).max(1.);
                    Some((r, e.style, if on { accent } else { k.text_3 }, width))
                })
                .collect(),
            nodes: ed
                .flow
                .nodes
                .iter()
                .map(|n| {
                    let (x, y, w, h) = ed.rect(n);
                    let (stroke, width) = if drop_target.as_deref() == Some(n.id.as_str()) {
                        (k.success, 2.4)
                    } else if sel_node.as_deref() == Some(n.id.as_str()) {
                        (k.text_2, 1.2)
                    } else if ed.hover.as_deref() == Some(n.id.as_str()) {
                        (k.text_3, 1.2)
                    } else {
                        (k.border_strong, 1.2)
                    };
                    (n.shape, (x, y), (w, h), stroke, width)
                })
                .collect(),
            ghost: match &ed.drag {
                Some(FlowDrag::Connect { from, at, .. }) => ed.flow.node(from).map(|n| {
                    let (a, _) = anchor_point(n, *at);
                    (ed.s(a), ed.s(*at))
                }),
                _ => None,
            },
            z,
            fill: k.box_fill,
            diamond: k.surface_2,
            accent,
        };
        let viewport = ed.viewport.clone();
        let panning = matches!(ed.drag, Some(FlowDrag::Pan { .. }));
        let hand = if panning {
            Some(CursorStyle::ClosedHand)
        } else {
            ed.space.then_some(CursorStyle::OpenHand)
        };
        let mut stage = div()
            .id("flow-stage")
            .tag("flow-stage")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(k.box_fill)
            .cursor(if let Some(hand) = hand {
                hand
            } else if ed.tool.is_some() {
                CursorStyle::Crosshair
            } else {
                CursorStyle::Arrow
            })
            .child(
                canvas(
                    move |b, window, _| {
                        let changed = viewport.get() != b;
                        viewport.set(b);
                        if changed {
                            window.request_animation_frame();
                        }
                    },
                    move |b, _, window, _| paint_scene(b, &scene, window),
                )
                .absolute()
                .inset_0(),
            );
        // 노드 글자
        for n in &ed.flow.nodes {
            if renaming(&RenameTarget::Node(n.id.clone())) {
                continue;
            }
            let (x, y, w, h) = ed.rect(n);
            let pad = if n.shape == Shape::Diamond { 25. } else { 8. } * z;
            let lift = if n.shape == Shape::Db { 4. * z } else { 0. };
            stage = stage.child(
                div()
                    .tag(SharedString::from(format!("flow-node-{}", n.id)))
                    .absolute()
                    .left(px(x - w / 2.))
                    .top(px(y - h / 2. + lift))
                    .w(px(w))
                    .h(px(h))
                    .px(px(pad))
                    .flex()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .text_center()
                    .text_size(px(13. * z))
                    .line_height(relative(1.2))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(k.text)
                    .child(n.label.clone()),
            );
        }
        // 선 글자 — 판 색 알약
        for (i, e) in ed.flow.edges.iter().enumerate() {
            if e.label.is_empty() || renaming(&RenameTarget::Edge(i)) {
                continue;
            }
            let Some(r) = ed.screen_route(i) else {
                continue;
            };
            let tw: f32 = e
                .label
                .chars()
                .map(|c| if (c as u32) >= 0x1100 { 11. } else { 6.8 })
                .sum::<f32>()
                * z
                + 10. * z;
            stage = stage.child(
                div()
                    .tag(SharedString::from(format!("flow-edge-label-{i}")))
                    .absolute()
                    .left(px(r.label.0 - tw / 2.))
                    .top(px(r.label.1 - 9. * z))
                    .w(px(tw))
                    .h(px(18. * z))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4. * z))
                    .bg(k.box_fill)
                    .font_family(crate::markdown::MONO)
                    .text_size(px(11. * z))
                    .text_color(if sel_edge == Some(i) {
                        accent
                    } else {
                        k.text_2
                    })
                    .whitespace_nowrap()
                    .child(e.label.clone()),
            );
        }
        // 고른 틀과 모서리 손잡이
        if let Some(n) = ed.sel_node() {
            let (x, y, w, h) = ed.rect(n);
            let (fw, fh) = (w / 2. + FRAME, h / 2. + FRAME);
            stage = stage.child(
                div()
                    .tag("flow-sel-frame")
                    .absolute()
                    .left(px(x - fw))
                    .top(px(y - fh))
                    .w(px(fw * 2.))
                    .h(px(fh * 2.))
                    .rounded(px(4.))
                    .border(px(1.25))
                    .border_color(accent),
            );
            for (c, (cx_, cy_)) in [
                (Corner::NW, (x - fw, y - fh)),
                (Corner::NE, (x + fw, y - fh)),
                (Corner::SE, (x + fw, y + fh)),
                (Corner::SW, (x - fw, y + fh)),
            ] {
                stage = stage.child(
                    div()
                        .id(SharedString::from(format!("flow-rz-{c:?}")))
                        .tag(SharedString::from(format!("flow-rz-{c:?}")))
                        .absolute()
                        .left(px(cx_ - HANDLE / 2.))
                        .top(px(cy_ - HANDLE / 2.))
                        .size(px(HANDLE))
                        .rounded(px(1.5))
                        .bg(k.box_fill)
                        .border(px(1.5))
                        .border_color(accent)
                        .cursor(if let Some(hand) = hand {
                            hand
                        } else if matches!(c, Corner::NW | Corner::SE) {
                            CursorStyle::ResizeUpLeftDownRight
                        } else {
                            CursorStyle::ResizeUpRightDownLeft
                        }),
                );
            }
        }
        // 잇기 점 — 손이 올라간 노드만, 끄는 중과 이름 입력 중은 숨긴다
        if ed.drag.is_none()
            && ed.rename.is_none()
            && let Some(n) = ed.hover.as_ref().and_then(|id| ed.flow.node(id))
        {
            for (p, side) in ed.dots(n) {
                let on = ed.hover_dot.as_ref() == Some(&(n.id.clone(), side));
                let r = if on { 7. } else { DOT_R };
                stage = stage.child(
                    div()
                        .id(SharedString::from(format!("flow-dot-{side}")))
                        .tag(SharedString::from(format!("flow-dot-{side}")))
                        .absolute()
                        .left(px(p.0 - r))
                        .top(px(p.1 - r))
                        .size(px(r * 2.))
                        .rounded_full()
                        .bg(if on { accent } else { k.box_fill })
                        .border(px(1.5))
                        .border_color(accent)
                        .cursor(CursorStyle::Crosshair),
                );
            }
        }
        // 이름 입력 — 노드는 글자 자리에 테 없이, 선은 판 색 알약
        if let Some(r) = &ed.rename {
            let place = match &r.target {
                RenameTarget::Node(id) => ed.flow.node(id).map(|n| {
                    let (x, y, w, _) = ed.rect(n);
                    let lift = if n.shape == Shape::Db { 4. * z } else { 0. };
                    let inner =
                        (w - if n.shape == Shape::Diamond { 50. } else { 18. } * z).max(60.);
                    (x, y + lift, inner, false)
                }),
                RenameTarget::Edge(i) => ed
                    .screen_route(*i)
                    .map(|rt| (rt.label.0, rt.label.1, 140., true)),
            };
            if let Some((x, y, w, pill)) = place {
                let fs = if pill { 11. } else { 13. * z };
                stage = stage
                    .child(rename_box(&r.input, (x, y), w, fs, pill, true, k).tag("flow-rename"));
            }
        }
        if ed.flow.nodes.is_empty() && ed.raw.is_none() {
            stage = stage.child(empty_hint(t("diagrams.flow.hint"), k));
        }
        if let Some(msg) = &ed.toast {
            stage = stage.child(
                div()
                    .absolute()
                    .top(px(12.))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .tag("flow-toast")
                            .px(px(14.))
                            .py(px(8.))
                            .rounded_full()
                            .bg(k.box_fill)
                            .border_1()
                            .border_color(k.border_strong)
                            .shadow(k.glass_shadow(false))
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(k.text)
                            .child(msg.clone()),
                    ),
            );
        }
        stage
            .child(self.flow_tools(ed, k, cx))
            .when(ed.help, |s| {
                s.child(gesture_card(
                    &[
                        ("diagrams.gesture.pan", "diagrams.gesture.panDoes"),
                        (
                            "diagrams.flow.gesture.move",
                            "diagrams.flow.gesture.moveDoes",
                        ),
                        (
                            "diagrams.flow.gesture.connect",
                            "diagrams.flow.gesture.connectDoes",
                        ),
                        ("diagrams.gesture.rename", "diagrams.gesture.renameDoes"),
                        ("diagrams.flow.gesture.add", "diagrams.flow.gesture.addDoes"),
                        ("diagrams.gesture.zoom", "diagrams.gesture.zoomDoes"),
                    ],
                    "flow-help-close",
                    cx.listener(|this, _, _, cx| {
                        if let Some(ed) = this.fed() {
                            ed.help = false;
                        }
                        cx.notify();
                    }),
                    k,
                ))
            })
            .child(self.flow_zoom(ed, k, cx))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                this.flow_wheel(e);
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    // 판을 누르면 코드 칸, 이름 칸에서 빠진다 — 빠지며 이름 입력은 얹힌다
                    this.focus.focus(window, cx);
                    this.flow_press(e.position);
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if let Some(ed) = this.fed() {
                        ed.press = None;
                    }
                    cx.notify();
                }),
            )
            .on_hover(keep_cursor)
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                if this.flow_hover(e.position) {
                    cx.notify();
                }
            }))
            .on_drag(FlowGrab, {
                let this = cx.entity().downgrade();
                move |_, _, _, cx: &mut App| {
                    let _ = this.update(cx, |s, cx| {
                        s.flow_drag_start();
                        cx.notify();
                    });
                    cx.new(|_| FlowGrabView)
                }
            })
            .on_click(cx.listener(|this, e: &ClickEvent, _, cx| {
                if e.click_count() != 2 {
                    return;
                }
                let p = e.position();
                let moved = this.fed().and_then(|ed| ed.down).is_some_and(|d| {
                    f32::from((p.x - d.x).abs()) + f32::from((p.y - d.y).abs()) > 4.
                });
                if !moved {
                    this.flow_double(p);
                }
                cx.notify();
            }))
    }

    /// 아래 가운데 도구 띠(FigJam 처럼) — 고르기, 도형 넷, 되돌리기
    fn flow_tools(&self, ed: &FlowEd, k: &Tokens, cx: &mut Context<Self>) -> Div {
        let tool_btn = |id, name, key, label, on| tool_button(id, name, key, label, on, k);
        let sep = || tool_sep(k);
        let tools: [(
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            Option<Shape>,
        ); 5] = [
            (
                "flow-tool-select",
                "pointer",
                "V",
                "diagrams.flow.tool.select",
                None,
            ),
            (
                "flow-tool-rect",
                "square",
                "R",
                "diagrams.flow.tool.rect",
                Some(Shape::Rect),
            ),
            (
                "flow-tool-round",
                "pill",
                "O",
                "diagrams.flow.tool.round",
                Some(Shape::Round),
            ),
            (
                "flow-tool-diamond",
                "diamond",
                "D",
                "diagrams.flow.tool.diamond",
                Some(Shape::Diamond),
            ),
            (
                "flow-tool-db",
                "cylinder",
                "B",
                "diagrams.flow.tool.db",
                Some(Shape::Db),
            ),
        ];
        let mut bar = tool_bar(k);
        for (i, (id, name, key, label, shape)) in tools.into_iter().enumerate() {
            if i == 1 {
                bar = bar.child(sep());
            }
            bar = bar.child(tool_btn(id, name, key, label, ed.tool == shape).on_click(
                cx.listener(move |this, _, _, cx| {
                    if let Some(ed) = this.fed() {
                        ed.tool = shape;
                    }
                    cx.notify();
                }),
            ));
        }
        bar = bar.child(sep()).child(
            tool_btn("flow-undo", "undo", "", "diagrams.flow.undo", false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.flow_undo();
                    cx.notify();
                },
            )),
        );
        bar = bar.child(sep()).child(
            tool_btn("flow-help", "help", "", "diagrams.gesture.title", ed.help).on_click(
                cx.listener(|this, _, _, cx| {
                    if let Some(ed) = this.fed() {
                        ed.help = !ed.help;
                    }
                    cx.notify();
                }),
            ),
        );
        bottom_center(bar)
    }

    /// 오른쪽 아래 확대 단추 — 가운데 숫자를 누르면 맞춤
    fn flow_zoom(&self, ed: &FlowEd, k: &Tokens, cx: &mut Context<Self>) -> Div {
        let chip = |id| zoom_chip(id, k);
        zoom_row()
            .child(
                chip("flow-zoom-out")
                    .child("\u{2212}")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(ed) = this.fed() {
                            ed.zoom_center(1. / 1.2);
                        }
                        cx.notify();
                    })),
            )
            .child(
                chip("flow-zoom-fit")
                    .font_family(crate::markdown::MONO)
                    .child(format!("{}%", (ed.zoom * 100.).round() as i64))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(ed) = this.fed() {
                            ed.fit_pending = true;
                        }
                        cx.notify();
                    })),
            )
            .child(
                chip("flow-zoom-in")
                    .child("+")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(ed) = this.fed() {
                            ed.zoom_center(1.2);
                        }
                        cx.notify();
                    })),
            )
    }

    /// 코드 판 — Mermaid | Amber flow, 읽은 결과, 원문 칸, 형식 설명
    fn flow_code(&self, ed: &FlowEd, k: &Tokens, cx: &mut Context<Self>) -> Div {
        let reduce = cx.reduce_motion();
        let active = if ed.fmt == CodeFmt::Mermaid { 0 } else { 1 };
        let tabs =
            crate::segmented::bar("flow-fmt", active, crate::segmented::Size::Small, k, reduce)
                .children(
                    [
                        (0, "Mermaid", CodeFmt::Mermaid),
                        (1, "Amber flow", CodeFmt::Amber),
                    ]
                    .map(|(i, label, fmt)| {
                        crate::segmented::item(
                            "flow-fmt",
                            i,
                            i == active,
                            crate::segmented::Size::Small,
                            k,
                        )
                        .id(SharedString::from(format!("flow-fmt-{i}")))
                        .tag(if fmt == CodeFmt::Mermaid {
                            "flow-fmt-mermaid"
                        } else {
                            "flow-fmt-amber"
                        })
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.flow_set_fmt(fmt);
                            cx.notify();
                        }))
                    }),
                );
        let (status, color) = match &ed.code_status {
            CodeStatus::Idle => (String::new(), k.text_3),
            CodeStatus::Reading => (t("diagrams.flow.code.reading"), k.text_3),
            CodeStatus::Ok => (
                t_with(
                    "diagrams.flow.code.ok",
                    &[
                        ("n", &ed.flow.nodes.len().to_string()),
                        ("e", &ed.flow.edges.len().to_string()),
                    ],
                ),
                k.success_text,
            ),
            CodeStatus::Err(e) => (e.clone(), k.danger),
        };
        let foot = if ed.fmt == CodeFmt::Mermaid {
            "diagrams.flow.foot.mermaid"
        } else {
            "diagrams.flow.foot.amber"
        };
        code_panel(tabs, (status, color), ed.code.as_ref(), t(foot), k)
    }
}

/// 코드 판의 틀 — 위에 형식 탭과 읽은 결과, 가운데 원문 칸, 아래 형식 설명. 흐름도와 시퀀스가 같이 쓴다
pub(crate) fn code_panel(
    tabs: Div,
    (status, color): (String, Hsla),
    code: Option<&Entity<TextareaState>>,
    foot: String,
    k: &Tokens,
) -> Div {
    div()
        .w(px(CODE_W))
        .flex_none()
        .h_full()
        .flex()
        .flex_col()
        .border_l_1()
        .border_color(k.border)
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .px(px(12.))
                .py(px(8.))
                .border_b_1()
                .border_color(k.border)
                .child(tabs)
                .child(div().flex_1())
                .child(
                    div()
                        .tag("flow-code-status")
                        .min_w_0()
                        .max_w(px(190.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_family(crate::markdown::MONO)
                        .text_size(px(11.))
                        .text_color(color)
                        .child(status),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .px(px(14.))
                .py(px(10.))
                .font_family(crate::markdown::MONO)
                .text_size(px(12.5))
                .line_height(relative(1.65))
                .children(code.map(|c| Textarea::new(c).appearance(false).h(relative(1.)))),
        )
        .child(
            div()
                .flex_none()
                .px(px(12.))
                .py(px(9.))
                .border_t_1()
                .border_color(k.border)
                .text_size(px(11.5))
                .line_height(relative(1.5))
                .text_color(k.text_3)
                .child(foot),
        )
}

/// 아래 가운데 도구 띠의 틀(FigJam 처럼) — 누르기가 판으로 새지 않는다
pub(crate) fn tool_bar(k: &Tokens) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(2.))
        .p(px(5.))
        .rounded(px(16.))
        .bg(k.box_fill)
        .border_1()
        .border_color(k.border)
        .shadow(vec![BoxShadow {
            color: k.shadow_sm,
            offset: point(px(0.), px(12.)),
            blur_radius: px(30.),
            spread_radius: px(-12.),
            inset: false,
        }])
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

pub(crate) fn tool_sep(k: &Tokens) -> Div {
    div().w(px(1.)).h(px(22.)).mx(px(4.)).bg(k.border)
}

/// 도구 단추 — 고른 도구는 진한 칸, 오른쪽 아래에 단축키 글자
pub(crate) fn tool_button(
    id: &'static str,
    name: &'static str,
    key: &'static str,
    label: &str,
    on: bool,
    k: &Tokens,
) -> Stateful<Div> {
    div()
        .id(id)
        .tag(id)
        .tooltip(crate::tip::tip(t(label)))
        .relative()
        .size(px(38.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(11.))
        .cursor_pointer()
        .when(on, |d| d.bg(k.glass_fill_accent.0))
        .when(!on, |d| d.hover(|s| s.bg(k.glass_fill_hover.0)))
        .child(icon(name, 17.).text_color(if on { k.text } else { k.text_2 }))
        .when(!key.is_empty(), |d| {
            d.child(
                div()
                    .absolute()
                    .right(px(3.))
                    .bottom(px(2.))
                    .font_family(crate::markdown::MONO)
                    .text_size(px(8.5))
                    .text_color(if on { k.text } else { k.text_3 })
                    .child(key),
            )
        })
}

/// 도구 띠의 ? 가 여는 조작 카드(흐름도, 시퀀스) — 띠 바로 위 가운데. ?, X, Esc 로만 닫힌다
pub(crate) fn gesture_card(
    rows: &[(&'static str, &'static str)],
    close_id: &'static str,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    k: &Tokens,
) -> Div {
    let card = div()
        .tag("gesture-card")
        .w(px(380.))
        .flex()
        .flex_col()
        .gap(px(7.))
        .px(px(16.))
        .pt(px(10.))
        .pb(px(14.))
        .rounded(px(14.))
        .bg(k.box_fill)
        .border_1()
        .border_color(k.border)
        .shadow(vec![BoxShadow {
            color: k.shadow_sm,
            offset: point(px(0.), px(12.)),
            blur_radius: px(30.),
            spread_radius: px(-12.),
            inset: false,
        }])
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(k.text)
                        .child(t("diagrams.gesture.title")),
                )
                .child(
                    div()
                        .id(close_id)
                        .tag(close_id)
                        .size(px(22.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|s| s.bg(k.glass_fill_hover.0))
                        .child(icon("x", 12.).text_color(k.text_3))
                        .on_click(on_close),
                ),
        )
        .children(rows.iter().map(|(gesture, does)| {
            div()
                .flex()
                .gap(px(14.))
                .text_size(px(12.))
                .child(
                    div()
                        .w(px(180.))
                        .flex_none()
                        .text_color(k.text_2)
                        .child(t(gesture)),
                )
                .child(div().text_color(k.text).child(t(does)))
        }));
    div()
        .absolute()
        .bottom(px(74.))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(card)
}

/// 판 위에서는 치는 키로 커서를 숨기지 않는다(흐름도, 시퀀스) — 스페이스를 누르고 있으면 반복 입력마다
/// 숨었다가 손이 움직이면 나타나 손바닥이 깜빡였다. 판을 벗어나면 기본(글을 칠 때 숨김)으로
pub(crate) fn keep_cursor(hovered: &bool, _: &mut Window, cx: &mut App) {
    cx.set_cursor_hide_mode(if *hovered {
        CursorHideMode::Never
    } else {
        CursorHideMode::default()
    });
}

/// 빈 판 가운데의 시작 안내 — 그린 게 있으면 띄우지 않는다(그림을 가리지 않게). 누르기는 판이 받는다
pub(crate) fn empty_hint(text: String, k: &Tokens) -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .max_w(px(340.))
                .text_center()
                .text_size(px(12.))
                .line_height(relative(1.6))
                .text_color(k.text_3)
                .child(text),
        )
}

/// 판 아래 가운데에 놓는다 — 감싼 줄 자체는 누르기를 받지 않는다
pub(crate) fn bottom_center(child: Div) -> Div {
    div()
        .absolute()
        .bottom(px(14.))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(child)
}

/// 오른쪽 아래 확대 단추 줄
pub(crate) fn zoom_row() -> Div {
    div()
        .absolute()
        .right(px(12.))
        .bottom(px(14.))
        .flex()
        .gap(px(4.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

pub(crate) fn zoom_chip(id: &'static str, k: &Tokens) -> Stateful<Div> {
    div()
        .id(id)
        .tag(id)
        .h(px(30.))
        .min_w(px(30.))
        .px(px(10.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(k.glass_fill.0)
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(k.text_2)
        .cursor_pointer()
        .hover(|s| s.bg(k.glass_fill_hover.0))
}

/// 제자리 이름 입력 — 가운데 at 에 폭 w. 알약(pill)은 판 색 바탕에 강조 테, 아니면 테 없이 글자만
pub(crate) fn rename_box(
    input: &Entity<InputState>,
    at: (f32, f32),
    w: f32,
    fs: f32,
    pill: bool,
    strong: bool,
    k: &Tokens,
) -> Div {
    let h = fs * 1.2 + if pill { 8. } else { 4. };
    div()
        .absolute()
        .left(px(at.0 - w / 2.))
        .top(px(at.1 - h / 2.))
        .w(px(w))
        .h(px(h))
        .flex()
        .items_center()
        .text_size(px(fs))
        .text_color(k.text)
        .when(strong && !pill, |d| d.font_weight(FontWeight::SEMIBOLD))
        .when(pill, |d| {
            d.px(px(8.))
                .rounded(px(6.))
                .bg(k.box_fill)
                .border(px(1.25))
                .border_color(k.warning)
                .font_family(crate::markdown::MONO)
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            // 입력칸은 제 크기(Size)의 글자, 높이, 안쪽 여백을 갖는다 — 확대에 맞춘 글자로 덮는다
            Input::new(input)
                .appearance(false)
                .text_align(TextAlign::Center)
                .text_size(px(fs))
                .px(px(0.))
                .py(px(0.))
                .h_full()
                .w_full(),
        )
}

/// 노드 테두리에서 p 를 향한 점 — 잇는 중 점선의 시작
fn anchor_point(n: &Node, p: (f32, f32)) -> ((f32, f32), char) {
    let (w, h) = flow::measure(n);
    let (dx, dy) = (p.0 - n.x, p.1 - n.y);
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

#[cfg(test)]
mod tests {
    // gpui_kit::* 를 통째로 들이면 #[test] 가 gpui 의 test 매크로로 잡혀 끝없이 펼쳐진다 — 쓰는 것만
    use super::{Corner, DOT_OUT, FRAME, FlowEd, FlowSel, Hit, template};
    use amber_gpui::flow;
    use gpui_kit::{Bounds, point, px, size};

    fn ed() -> FlowEd {
        let f = flow::parse(
            "flow LR\nnode a \"A\" rect @ 100,100\nnode b \"B\" rect @ 400,100\na -> b \"go\"\n",
        )
        .unwrap();
        let e = FlowEd::new(f, None);
        e.viewport
            .set(Bounds::new(point(px(0.), px(0.)), size(px(800.), px(600.))));
        e
    }

    #[test]
    fn hits_nodes_edges_dots_and_corners_in_that_order() {
        let mut e = ed();
        assert_eq!(e.hit((100., 100.)), Hit::Node("a".into()));
        assert_eq!(e.hit((250., 100.)), Hit::Edge(0));
        assert_eq!(e.hit((250., 300.)), Hit::Empty);
        // 오른쪽 변 15px 바깥의 잇기 점
        assert_eq!(e.hit((100. + 64. + DOT_OUT, 100.)), Hit::Dot("a".into()));
        e.sel = Some(FlowSel::Node("a".into()));
        assert_eq!(
            e.hit((100. - 64. - FRAME, 100. - 22. - FRAME)),
            Hit::Corner("a".into(), Corner::NW)
        );
    }

    #[test]
    fn zoom_keeps_the_point_under_the_cursor() {
        let mut e = ed();
        let before = e.w((300., 200.));
        e.zoom_at(1.5, (300., 200.));
        let after = e.w((300., 200.));
        assert!((before.0 - after.0).abs() < 1e-3 && (before.1 - after.1).abs() < 1e-3);
    }

    #[test]
    fn fit_shows_everything_without_zooming_past_100() {
        let mut e = ed();
        assert!(e.fit());
        assert!(e.zoom <= 1.);
        let (ax, _) = e.s((100. - 64., 100.));
        let (bx, _) = e.s((400. + 64., 100.));
        assert!(ax >= 0. && bx <= 800.);
    }

    #[test]
    fn template_reads_back() {
        // 언어는 한 번만 정해진다 — 먼저 t() 를 부르면 시스템 언어로 굳어 화면 시험(en)이 깨진다
        amber_gpui::i18n::init(Some("en"));
        let f = flow::parse(&template()).unwrap();
        assert_eq!(f.nodes.len(), 3);
        assert_eq!(f.edges.len(), 2);
    }
}
