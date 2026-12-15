// 시퀀스 다이어그램 편집기 — 다이어그램 탭에서 .seq 파일을 고르면 이걸로 연다(모델, 글, 배치는 amber_gpui::seq).
// 참여자를 옆으로 끌면 열 순서, 줄을 위아래로 끌면 시간 순서. 수명선에서 수명선으로 끌면 새 메시지, 고른 메시지의
// 양 끝을 끌면 보내는/받는 쪽. 그룹은 탭을 끌면 안의 것과 같이, 아래 손잡이로 크기. 두 번 눌러 이름 바꾸기.
// 고르면 위에 띠가 뜬다(모양, 종류, 방향, 지우기). 바뀔 때마다 파일에 바로 쓴다. 규칙은 승인받은 시안과 같다.
//
// 그림(점 격자, 수명선, 화살표, 머리 상자, 노트, 그룹 틀)은 캔버스 하나가 칠하고, 글자와 손잡이, 띠는 그 위의 div 다.
// 누르기는 판 하나가 받아 직접 맞힌다(hit).

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use amber_gpui::i18n::{t, t_with};
use amber_gpui::seq::{self, Group, Kind, Layout, Part, Row, Seq, Side, Style};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::Spike;
use crate::assets::icon;
use crate::day_card::{Tag, button};
use crate::flow_view::{
    CodeStatus, bottom_center, code_panel, empty_hint, gesture_card, keep_cursor, rename_box,
    tool_bar, tool_button, tool_sep, zoom_chip, zoom_row,
};
use crate::theme::Tokens;
use crate::vault_pane::{Which, tree_of};

const MIN_ZOOM: f32 = 0.2;
const MAX_ZOOM: f32 = 4.;
const HISTORY: usize = 100;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SeqFmt {
    Amber,
    Mermaid,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SeqTool {
    Select,
    Part,
    Note,
    Group,
}

#[derive(Clone, PartialEq, Debug)]
pub enum SeqSel {
    Part(String),
    /// 메시지나 노트(줄 번호)
    Row(usize),
    /// 그룹(여는 줄 번호)
    Group(usize),
}

/// 판을 누른 자리에 무엇이 있나
#[derive(Clone, PartialEq, Debug)]
pub enum Hit {
    /// 고른 메시지의 끝 — true 면 보내는 쪽
    End(usize, bool),
    /// 그룹 아래 손잡이(여는 줄 번호)
    Grip(usize),
    Head(String),
    Tab(usize),
    Else(usize),
    Row(usize),
    Lane(String),
    Header,
    Empty,
}

enum SeqDrag {
    Pan {
        start: Point<Pixels>,
        pan0: (f32, f32),
    },
    Part {
        id: String,
        dx: f32,
        x: f32,
        before: Seq,
        moved: bool,
    },
    /// 줄 묶음(lo..=hi) — 메시지 하나, 그룹 통째, 그룹의 닫는 줄이나 갈래 하나
    Rows {
        lo: usize,
        hi: usize,
        dy: f32,
        before: Seq,
        moved: bool,
    },
    Draw {
        from: String,
        y: f32,
        at: (f32, f32),
        target: Option<String>,
    },
    End {
        row: usize,
        from_end: bool,
        at: (f32, f32),
        target: Option<String>,
    },
    GroupDraw {
        y0: f32,
        y1: f32,
    },
}

#[derive(Clone, PartialEq, Debug)]
enum RenameTarget {
    Part(String),
    Row(usize),
    Group(usize),
}

/// 판 끌기의 표식 — 놓기와 판 밖까지 따라가기는 뿌리가 받는다(main.rs)
pub struct SeqGrab;
pub struct SeqGrabView;

impl Render for SeqGrabView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

pub struct SeqEd {
    pub seq: Seq,
    pub lay: Layout,
    pub zoom: f32,
    pub pan: (f32, f32),
    pub fit_pending: bool,
    pub viewport: Rc<Cell<Bounds<Pixels>>>,
    pub sel: Option<SeqSel>,
    pub tool: SeqTool,
    /// 스페이스를 누르고 있다 — 손바닥: 무엇을 누르든 판만 끌린다(Figma)
    pub space: bool,
    /// 도구 띠의 ? 로 연 조작 카드
    pub help: bool,
    hover_lane: Option<String>,
    press: Option<(Point<Pixels>, Hit)>,
    down: Option<Point<Pixels>>,
    drag: Option<SeqDrag>,
    pub undo: Vec<Seq>,
    rename: Option<(Entity<InputState>, RenameTarget)>,
    pending_rename: Option<RenameTarget>,
    pub code: Option<Entity<TextareaState>>,
    pub code_open: bool,
    pub fmt: SeqFmt,
    pub code_status: CodeStatus,
    code_stale: bool,
    code_force: bool,
    code_set: String,
    code_task: Option<Task<()>>,
    /// 파일이 Amber seq 로 안 읽혔다 — 고쳐서 읽힐 때까지 그 글을 들고 있고 저장하지 않는다
    raw: Option<String>,
    pub toast: Option<String>,
    toast_task: Option<Task<()>>,
    pub save_error: Option<String>,
    pub mtime: Option<i64>,
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn inside(p: (f32, f32), (x0, y0, x1, y1): (f32, f32, f32, f32)) -> bool {
    p.0 >= x0 && p.0 <= x1 && p.1 >= y0 && p.1 <= y1
}

/// 메시지 한 줄의 모양(월드 좌표)
struct MsgGeom {
    a: f32,
    b: f32,
    /// 화살표 높이
    ay: f32,
    self_: bool,
    /// 글자 묶음의 첫 줄 가운데와 시작 기준(혼잣말은 왼쪽 정렬)
    label: (f32, f32),
}

impl SeqEd {
    pub fn new(seq: Seq, mtime: Option<i64>) -> Self {
        let lay = seq::layout(&seq);
        SeqEd {
            seq,
            lay,
            zoom: 1.,
            pan: (0., 0.),
            fit_pending: true,
            viewport: Rc::default(),
            sel: None,
            tool: SeqTool::Select,
            space: false,
            help: false,
            hover_lane: None,
            press: None,
            down: None,
            drag: None,
            undo: Vec::new(),
            rename: None,
            pending_rename: None,
            code: None,
            code_open: true,
            fmt: SeqFmt::Amber,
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

    pub fn broken(raw: String, err: String, mtime: Option<i64>) -> Self {
        let mut e = SeqEd::new(Seq::default(), mtime);
        e.code_status = CodeStatus::Err(err);
        e.raw = Some(raw);
        e
    }

    fn relayout(&mut self) {
        self.lay = seq::layout(&self.seq);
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

    fn x_of(&self, id: &str) -> Option<f32> {
        self.seq.col(id).map(|i| self.lay.xs[i])
    }

    fn msg(&self, i: usize) -> Option<MsgGeom> {
        let Row::Msg { from, to, text, .. } = self.seq.rows.get(i)? else {
            return None;
        };
        let (a, b, r) = (self.x_of(from)?, self.x_of(to)?, self.lay.rows.get(i)?);
        let n = seq::line_count(text) as f32;
        Some(if from == to {
            let ay = r.y + 14. + n * 15.;
            MsgGeom {
                a,
                b,
                ay,
                self_: true,
                label: (a + 12., r.y + 12.),
            }
        } else {
            let ay = r.y + r.h - 12.;
            MsgGeom {
                a,
                b,
                ay,
                self_: false,
                label: ((a + b) / 2., ay - 12. - (n - 1.) * 15.),
            }
        })
    }

    fn note(&self, i: usize) -> Option<(f32, f32, f32, f32)> {
        let Row::Note { side, a, b, text } = self.seq.rows.get(i)? else {
            return None;
        };
        let r = self.lay.rows.get(i)?;
        let (x, w) = seq::note_span(&self.seq, &self.lay, *side, a, b.as_deref(), text);
        Some((x, r.y + 5., w, r.h - 10.))
    }

    /// 그룹 탭의 칸 폭(종류, 이름)
    fn tab_w(kind: Group, text: &str) -> (f32, f32) {
        let kw = seq::text_w(kind.name(), 10.5) + 18.;
        let lw = if text.is_empty() {
            0.
        } else {
            seq::text_w(text, 11.5) + 18.
        };
        (kw, lw)
    }

    fn code_text(&self) -> String {
        if let Some(raw) = &self.raw {
            return raw.clone();
        }
        match self.fmt {
            SeqFmt::Amber => seq::to_text(&self.seq),
            SeqFmt::Mermaid => seq::to_mermaid(&self.seq),
        }
    }

    /// 판 안의 점 s 에 무엇이 있나 — 손잡이, 머리, 그룹 탭과 갈래, 줄, 수명선, 빈 곳 순
    pub fn hit(&self, s: (f32, f32)) -> Hit {
        let p = self.w(s);
        let tol = 1. / self.zoom;
        if let Some(SeqSel::Row(i)) = self.sel
            && let Some(g) = self.msg(i)
        {
            let to = if g.self_ {
                (g.a + 3., g.ay + 22.)
            } else {
                (g.b, g.ay)
            };
            if dist(p, (g.a, g.ay)) <= 8. * tol {
                return Hit::End(i, true);
            }
            if dist(p, to) <= 8. * tol {
                return Hit::End(i, false);
            }
        }
        if let Some(SeqSel::Group(open)) = self.sel
            && let Some(g) = self.lay.groups.iter().find(|g| g.open == open)
        {
            let gx = (g.x0 + g.x1) / 2.;
            if inside(
                p,
                (
                    gx - 20. * tol,
                    g.y1 - 12. * tol,
                    gx + 20. * tol,
                    g.y1 + 4. * tol,
                ),
            ) {
                return Hit::Grip(open);
            }
        }
        for (i, part) in self.seq.parts.iter().enumerate() {
            let (x, w) = (self.lay.xs[i], self.lay.ws[i]);
            if inside(p, (x - w / 2., 2., x + w / 2., 42.)) {
                return Hit::Head(part.id.clone());
            }
        }
        for g in &self.lay.groups {
            if let Row::Open { kind, text } = &self.seq.rows[g.open] {
                let (kw, lw) = Self::tab_w(*kind, text);
                if inside(p, (g.x0, g.y0 + 6., g.x0 + kw + lw, g.y0 + 28.)) {
                    return Hit::Tab(g.open);
                }
            }
            for &(e, ey) in &g.elses {
                if p.0 >= g.x0 && p.0 <= g.x1 && (p.1 - (ey + 10.)).abs() <= 6. * tol {
                    return Hit::Else(e);
                }
            }
        }
        for i in 0..self.seq.rows.len() {
            let band = if let Some(g) = self.msg(i) {
                let r = &self.lay.rows[i];
                let extra = if g.self_ { 60. } else { 0. };
                (
                    g.a.min(g.b) - 14.,
                    r.y + 2.,
                    g.a.max(g.b) + 14. + extra,
                    r.y + r.h - 2.,
                )
            } else if let Some((x, y, w, h)) = self.note(i) {
                (x - 6., y - 4., x + w + 6., y + h + 4.)
            } else {
                continue;
            };
            if inside(p, band) {
                return Hit::Row(i);
            }
        }
        if p.1 > seq::HEAD_H {
            for (i, part) in self.seq.parts.iter().enumerate() {
                if (p.0 - self.lay.xs[i]).abs() <= 9. * tol && p.1 <= self.lay.height {
                    return Hit::Lane(part.id.clone());
                }
            }
        }
        if p.1 < seq::HEAD_H + 6. && p.1 > -20. {
            return Hit::Header;
        }
        Hit::Empty
    }

    /// 판에 맞춘다 — 머리부터 마지막 줄까지, 115% 보다 키우지 않는다
    pub fn fit(&mut self) -> bool {
        let (vw, vh) = self.view();
        if vw <= 0. || vh <= 0. {
            return false;
        }
        if self.seq.parts.is_empty() {
            self.zoom = 1.;
            self.pan = (0., 40.);
            return true;
        }
        let l = &self.lay;
        let mut x0 =
            l.xs.iter()
                .zip(&l.ws)
                .map(|(x, w)| x - w / 2.)
                .fold(f32::MAX, f32::min);
        let mut x1 =
            l.xs.iter()
                .zip(&l.ws)
                .map(|(x, w)| x + w / 2.)
                .fold(f32::MIN, f32::max);
        for g in &l.groups {
            x0 = x0.min(g.x0);
            x1 = x1.max(g.x1);
        }
        let (bw, bh) = ((x1 - x0).max(1.), l.height.max(1.));
        let z = ((vw - 100.) / bw)
            .min((vh - 130.) / bh)
            .clamp(MIN_ZOOM, 1.15);
        self.zoom = z;
        let top = if bh * z < vh - 120. {
            ((vh - 70. - bh * z) / 2.).max(40.)
        } else {
            40.
        };
        self.pan = ((vw - bw * z) / 2. - x0 * z, top);
        true
    }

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

    fn keep_sel_valid(&mut self) {
        let ok = match &self.sel {
            Some(SeqSel::Part(id)) => self.seq.part(id).is_some(),
            Some(SeqSel::Row(i)) => matches!(
                self.seq.rows.get(*i),
                Some(Row::Msg { .. } | Row::Note { .. })
            ),
            Some(SeqSel::Group(i)) => matches!(self.seq.rows.get(*i), Some(Row::Open { .. })),
            None => true,
        };
        if !ok {
            self.sel = None;
        }
    }

    fn remember(&mut self, before: Seq) {
        self.undo.push(before);
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
    }

    /// 월드 y 에 가장 가까운 줄 사이(0..=줄 수)
    fn gap_at(&self, y: f32) -> usize {
        self.lay
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| y > r.y + r.h / 2.)
            .map(|(i, _)| i + 1)
            .last()
            .unwrap_or(0)
    }

    fn nearest_lane(&self, x: f32, max: f32) -> Option<String> {
        self.seq
            .parts
            .iter()
            .enumerate()
            .map(|(i, p)| ((x - self.lay.xs[i]).abs(), p))
            .filter(|(d, _)| *d < max)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, p)| p.id.clone())
    }
}

/// 칠할 것 — 화면 좌표로 다 계산해 둔다
struct Scene {
    grid: (f32, (f32, f32), Hsla),
    frames: Vec<((f32, f32, f32, f32), Hsla, f32)>,
    tabs: Vec<(f32, f32, f32, f32, f32)>,
    lifelines: Vec<(f32, f32, f32, bool)>,
    bands: Vec<(f32, f32, f32, f32)>,
    dividers: Vec<(f32, f32, f32)>,
    arrows: Vec<(Vec<(f32, f32)>, Style, Hsla, f32)>,
    nums: Vec<(f32, f32)>,
    notes: Vec<((f32, f32, f32, f32), bool)>,
    heads: Vec<(Kind, (f32, f32, f32, f32), Hsla, f32)>,
    ghost_line: Option<Vec<(f32, f32)>>,
    ghost_box: Option<(f32, f32, f32, f32)>,
    z: f32,
    k: SceneInk,
}

struct SceneInk {
    fill: Hsla,
    tab: Hsla,
    line: Hsla,
    life: Hsla,
    accent: Hsla,
    soft: Hsla,
    note: Hsla,
    ink: Hsla,
}

fn paint_scene(b: Bounds<Pixels>, sc: &Scene, window: &mut Window) {
    let o = (f32::from(b.origin.x), f32::from(b.origin.y));
    let pt = |p: (f32, f32)| point(px(o.0 + p.0), px(o.1 + p.1));
    let rect = |x: f32, y: f32, w: f32, h: f32| Bounds::new(pt((x, y)), size(px(w), px(h)));
    let (bw, bh) = (f32::from(b.size.width), f32::from(b.size.height));
    let z = sc.z;
    let (step, off, dot) = sc.grid;
    let mut y = off.1;
    while y < bh {
        let mut x = off.0;
        while x < bw {
            window.paint_quad(quad(
                rect(x - 1., y - 1., 2., 2.),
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
    let line =
        |window: &mut Window, pts: &[(f32, f32)], width: f32, dash: Option<f32>, color: Hsla| {
            let mut p = PathBuilder::stroke(px(width));
            if let Some(d) = dash {
                p = p.dash_array(&[px(d), px(d * 0.8)]);
            }
            for (i, q) in pts.iter().enumerate() {
                if i == 0 {
                    p.move_to(pt(*q));
                } else {
                    p.line_to(pt(*q));
                }
            }
            if let Ok(path) = p.build() {
                window.paint_path(path, color);
            }
        };
    // 그룹 틀과 탭 — 수명선보다 먼저(탭 글자는 위의 div)
    for &((x0, y0, x1, y1), color, width) in &sc.frames {
        window.paint_quad(quad(
            rect(x0, y0, x1 - x0, y1 - y0),
            Corners::all(px(8. * z)),
            transparent_black(),
            px(width),
            color,
            BorderStyle::default(),
        ));
    }
    for &(x, y, w, h, kw) in &sc.tabs {
        let r = Corners::all(px(8. * z));
        window.paint_quad(quad(
            rect(x, y, w, h),
            r,
            sc.k.fill,
            px(0.),
            transparent_black(),
            BorderStyle::default(),
        ));
        window.paint_quad(quad(
            rect(x, y, kw, h),
            r,
            sc.k.tab,
            px(0.),
            transparent_black(),
            BorderStyle::default(),
        ));
    }
    for &(x, y0, y1, on) in &sc.lifelines {
        let (color, dash) = if on {
            (sc.k.accent, None)
        } else {
            (sc.k.life, Some(4. * z.max(0.5)))
        };
        line(window, &[(x, y0), (x, y1)], 1.2, dash, color);
    }
    for &(x, y, w, h) in &sc.bands {
        window.paint_quad(quad(
            rect(x, y, w, h),
            Corners::all(px(6. * z)),
            sc.k.soft,
            px(0.),
            transparent_black(),
            BorderStyle::default(),
        ));
    }
    for &(x0, x1, y) in &sc.dividers {
        line(
            window,
            &[(x0, y), (x1, y)],
            1.2,
            Some(5. * z.max(0.5)),
            sc.k.line,
        );
    }
    for (pts, style, color, width) in &sc.arrows {
        let dash = (*style == Style::Reply).then(|| 5. * z.max(0.6));
        line(window, pts, *width, dash, *color);
        let (Some(&tip), Some(&from)) = (pts.last(), pts.iter().rev().nth(1)) else {
            continue;
        };
        let d = dist(from, tip).max(0.01);
        let (dx, dy) = ((tip.0 - from.0) / d, (tip.1 - from.1) / d);
        let len = 9. * z.clamp(0.6, 1.6);
        let base = (tip.0 - dx * len, tip.1 - dy * len);
        let half = len * 0.48;
        let (l, r) = (
            (base.0 - dy * half, base.1 + dx * half),
            (base.0 + dy * half, base.1 - dx * half),
        );
        if *style == Style::Async {
            line(window, &[l, tip, r], *width, None, *color);
        } else {
            let mut a = PathBuilder::fill();
            a.add_polygon(&[pt(tip), pt(l), pt(r)], true);
            if let Ok(path) = a.build() {
                window.paint_path(path, *color);
            }
        }
    }
    let nr = 8.5 * z;
    for &(x, y) in &sc.nums {
        window.paint_quad(quad(
            rect(x - nr, y - nr, nr * 2., nr * 2.),
            Corners::all(px(nr)),
            sc.k.ink,
            px(0.),
            transparent_black(),
            BorderStyle::default(),
        ));
    }
    for &((x, y, w, h), on) in &sc.notes {
        let fold = 10. * z;
        let outline = |b: &mut PathBuilder| {
            b.move_to(pt((x, y)));
            b.line_to(pt((x + w - fold, y)));
            b.line_to(pt((x + w, y + fold)));
            b.line_to(pt((x + w, y + h)));
            b.line_to(pt((x, y + h)));
            b.close();
        };
        let mut f = PathBuilder::fill();
        outline(&mut f);
        if let Ok(path) = f.build() {
            window.paint_path(path, sc.k.note);
        }
        if on {
            let mut s = PathBuilder::stroke(px(1.4));
            outline(&mut s);
            if let Ok(path) = s.build() {
                window.paint_path(path, sc.k.accent);
            }
        }
    }
    for &(kind, (x, y, w, h), stroke, width) in &sc.heads {
        match kind {
            Kind::Db => {
                let ry = 6. * z;
                let (l, r, t, bt) = (x, x + w, y, y + h);
                let cx = x + w / 2.;
                // 반 타원은 곡선 둘 — 흐름도의 데이터베이스와 같은 모양
                let k = 0.552_284_8;
                let half = |b: &mut PathBuilder, cy: f32, over: bool, from_left: bool| {
                    let (sx, sy) = (
                        if from_left { 1. } else { -1. },
                        if over { -1. } else { 1. },
                    );
                    let rx = w / 2.;
                    b.cubic_bezier_to(
                        pt((cx, cy + sy * ry)),
                        pt((cx - sx * rx, cy + sy * k * ry)),
                        pt((cx - sx * k * rx, cy + sy * ry)),
                    );
                    b.cubic_bezier_to(
                        pt((cx + sx * rx, cy)),
                        pt((cx + sx * k * rx, cy + sy * ry)),
                        pt((cx + sx * rx, cy + sy * k * ry)),
                    );
                };
                let outline = |b: &mut PathBuilder| {
                    b.move_to(pt((l, t + ry)));
                    half(b, t + ry, true, true);
                    b.line_to(pt((r, bt - ry)));
                    half(b, bt - ry, false, false);
                    b.close();
                };
                let mut f = PathBuilder::fill();
                outline(&mut f);
                if let Ok(path) = f.build() {
                    window.paint_path(path, sc.k.fill);
                }
                let mut s = PathBuilder::stroke(px(width));
                outline(&mut s);
                s.move_to(pt((l, t + ry)));
                half(&mut s, t + ry, false, true);
                if let Ok(path) = s.build() {
                    window.paint_path(path, stroke);
                }
            }
            _ => {
                let radius = if kind == Kind::Actor { h / 2. } else { 10. * z };
                window.paint_quad(quad(
                    rect(x, y, w, h),
                    Corners::all(px(radius)),
                    sc.k.fill,
                    px(width),
                    stroke,
                    BorderStyle::default(),
                ));
            }
        }
    }
    if let Some(pts) = &sc.ghost_line {
        line(window, pts, 1.6, Some(4.), sc.k.accent);
    }
    if let Some((x, y, w, h)) = sc.ghost_box {
        window.paint_quad(quad(
            rect(x, y, w, h),
            Corners::all(px(8. * z)),
            sc.k.soft,
            px(1.2),
            sc.k.accent,
            BorderStyle::default(),
        ));
    }
}

/// 새 .seq 파일의 첫 그림 — 사람, 앱, 서버가 주고받는 세 줄
pub fn template() -> String {
    let part = |id: &str, key: &str, kind: Kind| Part {
        id: id.into(),
        label: t(key),
        kind,
    };
    let msg = |a: &str, b: &str, key: &str, style: Style| Row::Msg {
        from: a.into(),
        to: b.into(),
        text: t(key),
        style,
    };
    seq::to_text(&Seq {
        autonumber: true,
        parts: vec![
            part("user", "diagrams.seq.tpl.user", Kind::Actor),
            part("app", "diagrams.seq.tpl.app", Kind::Box),
            part("api", "diagrams.seq.tpl.server", Kind::Box),
        ],
        rows: vec![
            msg("user", "app", "diagrams.seq.tpl.tap", Style::Call),
            msg("app", "api", "diagrams.seq.tpl.request", Style::Call),
            msg("api", "app", "diagrams.seq.tpl.response", Style::Reply),
        ],
    })
}

pub fn is_seq(rel: &str) -> bool {
    rel.to_lowercase().ends_with(amber_gpui::vault::SEQ_EXT)
}

/// 입력칸 한 줄 ↔ 여러 줄 글자 — 줄바꿈은 " / " 로 보여 주고 되돌린다
fn one_line(s: &str) -> String {
    s.replace('\n', " / ")
}

fn many_lines(s: &str) -> String {
    s.split(" / ").map(str::trim).collect::<Vec<_>>().join("\n")
}

impl Spike {
    fn sed(&mut self) -> Option<&mut SeqEd> {
        self.diagrams.seq.as_mut()
    }

    fn seq_save(&mut self) {
        let Some(rel) = self.diagrams.selected.clone() else {
            return;
        };
        let tree = tree_of(&self.db, Which::Diagrams);
        let Some(ed) = self.diagrams.seq.as_mut() else {
            return;
        };
        ed.code_stale = true;
        if ed.raw.is_some() {
            return;
        }
        let text = seq::to_text(&ed.seq);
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

    /// 바꾼 뒤 — before 를 되돌리기에 쌓고 다시 놓고 저장. 그대로면 아무것도 안 한다
    fn seq_changed(&mut self, before: Seq) {
        let Some(ed) = self.sed() else { return };
        if ed.seq == before {
            return;
        }
        ed.remember(before);
        ed.relayout();
        ed.keep_sel_valid();
        self.seq_save();
    }

    fn seq_toast(&mut self, text: String, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(2200))
                .await;
            let _ = this.update(cx, |s, cx| {
                if let Some(ed) = s.sed() {
                    ed.toast = None;
                }
                cx.notify();
            });
        });
        if let Some(ed) = self.sed() {
            ed.toast = Some(text);
            ed.toast_task = Some(task);
        }
    }

    pub(crate) fn seq_undo(&mut self) {
        let Some(ed) = self.sed() else { return };
        let Some(prev) = ed.undo.pop() else { return };
        ed.seq = prev;
        ed.relayout();
        ed.keep_sel_valid();
        self.seq_save();
    }

    /// 고른 것을 지운다 — 참여자는 닿은 줄까지, 그룹은 틀만(안의 메시지는 남는다)
    fn seq_delete_sel(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = self.sed() else { return };
        let before = ed.seq.clone();
        match ed.sel.take() {
            Some(SeqSel::Part(id)) => ed.seq.remove_part(&id),
            Some(SeqSel::Row(i)) if i < ed.seq.rows.len() => {
                ed.seq.rows.remove(i);
            }
            Some(SeqSel::Group(i)) => {
                ed.seq.ungroup(i);
                self.seq_changed(before);
                self.seq_toast(t("diagrams.seq.toast.ungrouped"), cx);
                return;
            }
            _ => return,
        }
        self.seq_changed(before);
    }

    /// 위에 뜨는 띠의 동작 하나 — 바꾼 뒤 저장
    fn seq_edit(&mut self, f: impl FnOnce(&mut SeqEd)) {
        let Some(ed) = self.sed() else { return };
        let before = ed.seq.clone();
        f(ed);
        self.seq_changed(before);
    }

    pub(crate) fn seq_apply_code(&mut self, text: String) {
        let Some(ed) = self.sed() else { return };
        ed.code_set = text.clone();
        let read = match ed.fmt {
            SeqFmt::Amber => seq::parse(&text),
            SeqFmt::Mermaid => seq::parse_mermaid(&text).map(|p| seq::merge_mermaid(&ed.seq, p)),
        };
        let next = match read {
            Ok(s) => s,
            Err(e) => {
                ed.code_status = CodeStatus::Err(e);
                return;
            }
        };
        ed.code_status = CodeStatus::Ok;
        let before = std::mem::replace(&mut ed.seq, next);
        ed.sel = None;
        if ed.raw.take().is_some() {
            // 원문을 고쳐 처음 읽혔다 — 빈 그림을 되돌리기에 쌓지 않고 바로 저장한다
            ed.undo.clear();
            ed.relayout();
            ed.fit_pending = true;
            self.seq_save();
        } else {
            self.seq_changed(before);
        }
    }

    pub(crate) fn seq_set_fmt(&mut self, fmt: SeqFmt) {
        let Some(ed) = self.sed() else { return };
        if ed.fmt == fmt || ed.raw.is_some() {
            return;
        }
        ed.fmt = fmt;
        ed.code_status = CodeStatus::Idle;
        ed.code_task = None;
        ed.code_stale = true;
        ed.code_force = true;
    }

    /// 그림마다 — 창이 있어야 만드는 것들(코드 칸, 이름 입력칸)과 맞추기
    pub(crate) fn prepare_seq(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ed) = self.diagrams.seq.as_mut() else {
            return;
        };
        if ed.code.is_none() {
            let text = ed.code_text();
            ed.code_set = text.clone();
            let state = cx.new(|cx| {
                let mut s = TextareaState::new(window, cx);
                s.set_soft_wrap(false, window, cx);
                s.set_value(text, window, cx);
                s
            });
            cx.subscribe_in(&state, window, |this, input, ev: &InputEvent, _, cx| {
                let id = input.entity_id();
                let Some(ed) = this.diagrams.seq.as_mut() else {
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
                                s.seq_apply_code(text);
                                cx.notify();
                            });
                        }));
                        cx.notify();
                    }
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
            if ed.code_status != CodeStatus::Reading {
                ed.code_task = None;
            }
        }
        if let Some(target) = ed.pending_rename.take() {
            let value = match &target {
                RenameTarget::Part(id) => ed.seq.part(id).map(|p| p.label.clone()),
                RenameTarget::Row(i) => match ed.seq.rows.get(*i) {
                    Some(Row::Msg { text, .. } | Row::Note { text, .. } | Row::Else { text }) => {
                        Some(text.clone())
                    }
                    _ => None,
                },
                RenameTarget::Group(i) => match ed.seq.rows.get(*i) {
                    Some(Row::Open { text, .. }) => Some(text.clone()),
                    _ => None,
                },
            };
            if let Some(value) = value.map(|v| one_line(&v)) {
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
                            .seq
                            .as_ref()
                            .and_then(|e| e.rename.as_ref())
                            .is_some_and(|(i, _)| i.entity_id() == input.entity_id());
                        if mine && matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                            this.seq_finish_rename(true, window, cx);
                            cx.notify();
                        }
                    },
                )
                .detach();
                input.update(cx, |s, cx| {
                    s.focus(window, cx);
                    s.set_selected_range(0..len, cx);
                });
                ed.rename = Some((input, target));
            }
        }
        if ed.fit_pending && ed.fit() {
            ed.fit_pending = false;
        }
    }

    pub(crate) fn seq_finish_rename(
        &mut self,
        ok: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ed) = self.sed() else { return };
        let Some((input, target)) = ed.rename.take() else {
            return;
        };
        let value = many_lines(input.read(cx).value().trim());
        if ok {
            let before = ed.seq.clone();
            match target {
                RenameTarget::Part(id) if !value.is_empty() => {
                    if let Some(p) = ed.seq.parts.iter_mut().find(|p| p.id == id) {
                        p.label = value;
                    }
                }
                RenameTarget::Row(i) => match ed.seq.rows.get_mut(i) {
                    Some(Row::Msg { text, .. } | Row::Else { text }) => *text = value,
                    Some(Row::Note { text, .. }) if !value.is_empty() => *text = value,
                    _ => {}
                },
                RenameTarget::Group(i) => {
                    if let Some(Row::Open { text, .. }) = ed.seq.rows.get_mut(i) {
                        *text = value;
                    }
                }
                _ => {}
            }
            self.seq_changed(before);
        }
        self.focus.focus(window, cx);
    }

    pub(crate) fn seq_escape_rename(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self
            .diagrams
            .seq
            .as_ref()
            .is_some_and(|e| e.rename.is_some())
        {
            self.seq_finish_rename(false, window, cx);
            return true;
        }
        false
    }

    fn seq_add_part(&mut self, x: f32) {
        let Some(ed) = self.sed() else { return };
        let before = ed.seq.clone();
        let label = t("diagrams.seq.newPart");
        let id = ed.seq.fresh_id(&label);
        let k = ed.lay.xs.iter().filter(|&&cx| cx < x).count();
        ed.seq.parts.insert(
            k,
            Part {
                id: id.clone(),
                label,
                kind: Kind::Box,
            },
        );
        ed.sel = Some(SeqSel::Part(id.clone()));
        ed.pending_rename = Some(RenameTarget::Part(id));
        self.seq_changed(before);
    }

    fn seq_insert_row(&mut self, y: f32, row: Row) {
        let Some(ed) = self.sed() else { return };
        let before = ed.seq.clone();
        let k = ed.gap_at(y);
        ed.seq.rows.insert(k, row);
        ed.sel = Some(SeqSel::Row(k));
        ed.pending_rename = Some(RenameTarget::Row(k));
        self.seq_changed(before);
    }

    /// 판을 눌렀다 — 고르기는 바로, 끌기는 끌기가 시작될 때(seq_drag_start)
    fn seq_press(&mut self, pos: Point<Pixels>) {
        let Some(ed) = self.sed() else { return };
        let s = ed.local(pos);
        let p = ed.w(s);
        ed.down = Some(pos);
        if ed.space {
            ed.press = Some((pos, Hit::Empty));
            return;
        }
        match ed.tool {
            SeqTool::Part => {
                ed.tool = SeqTool::Select;
                self.seq_add_part(p.0);
                return;
            }
            SeqTool::Note => {
                ed.tool = SeqTool::Select;
                if let Some(a) = ed.nearest_lane(p.0, 200.) {
                    let text = t("diagrams.seq.newNote");
                    self.seq_insert_row(
                        p.1,
                        Row::Note {
                            side: Side::Over,
                            a,
                            b: None,
                            text,
                        },
                    );
                }
                return;
            }
            // 그룹 그리기는 끌기가 시작될 때(seq_drag_start), 그냥 누르고 떼면 그 자리에 빈 그룹(seq_release)
            SeqTool::Group => {
                ed.press = Some((pos, Hit::Empty));
                return;
            }
            SeqTool::Select => {}
        }
        let hit = ed.hit(s);
        match &hit {
            Hit::Head(id) => ed.sel = Some(SeqSel::Part(id.clone())),
            Hit::Row(i) => ed.sel = Some(SeqSel::Row(*i)),
            Hit::Tab(i) | Hit::Grip(i) => ed.sel = Some(SeqSel::Group(*i)),
            Hit::Empty | Hit::Header => ed.sel = None,
            Hit::End(..) | Hit::Else(_) | Hit::Lane(_) => {}
        }
        ed.press = Some((pos, hit));
    }

    fn seq_drag_start(&mut self) {
        let Some(ed) = self.sed() else { return };
        if ed.drag.is_some() {
            return;
        }
        let Some((start, hit)) = ed.press.take() else {
            return;
        };
        let p = ed.w(ed.local(start));
        if ed.tool == SeqTool::Group && !ed.space {
            ed.drag = Some(SeqDrag::GroupDraw { y0: p.1, y1: p.1 });
            return;
        }
        let before = ed.seq.clone();
        ed.drag = match hit {
            Hit::Head(id) => ed.x_of(&id).map(|x| SeqDrag::Part {
                dx: p.0 - x,
                x,
                id,
                before,
                moved: false,
            }),
            Hit::Row(i) => Some(SeqDrag::Rows {
                lo: i,
                hi: i,
                dy: 0.,
                before,
                moved: false,
            }),
            Hit::Tab(open) => {
                let close = seq::group_close(&ed.seq.rows, open);
                Some(SeqDrag::Rows {
                    lo: open,
                    hi: close,
                    dy: p.1 - ed.lay.rows[open].y,
                    before,
                    moved: false,
                })
            }
            Hit::Grip(open) => {
                let close = seq::group_close(&ed.seq.rows, open);
                Some(SeqDrag::Rows {
                    lo: close,
                    hi: close,
                    dy: 0.,
                    before,
                    moved: false,
                })
            }
            Hit::Else(e) => Some(SeqDrag::Rows {
                lo: e,
                hi: e,
                dy: 0.,
                before,
                moved: false,
            }),
            Hit::End(row, from_end) => Some(SeqDrag::End {
                row,
                from_end,
                at: p,
                target: None,
            }),
            Hit::Lane(from) => Some(SeqDrag::Draw {
                from,
                y: p.1,
                at: p,
                target: None,
            }),
            Hit::Empty | Hit::Header => Some(SeqDrag::Pan {
                start,
                pan0: ed.pan,
            }),
        };
    }

    /// 끄는 중 — 판 밖으로 나가도 따라간다. 바뀌었으면 true
    pub(crate) fn seq_drag_to(&mut self, pos: Point<Pixels>) -> bool {
        let Some(ed) = self.sed() else { return false };
        let p = ed.w(ed.local(pos));
        let lane = ed.nearest_lane(p.0, 60.);
        match ed.drag.as_mut() {
            None => return false,
            Some(SeqDrag::Pan { start, pan0 }) => {
                ed.pan = (
                    pan0.0 + f32::from(pos.x - start.x),
                    pan0.1 + f32::from(pos.y - start.y),
                );
            }
            Some(SeqDrag::Part {
                id, dx, x, moved, ..
            }) => {
                // 열은 손을 따라가고, 다른 열은 그 가운데를 지날 때 자리를 비켜 준다
                *x = p.0 - *dx;
                let id = id.clone();
                let from = ed.seq.col(&id).unwrap_or(0);
                let k = ed
                    .seq
                    .parts
                    .iter()
                    .enumerate()
                    .filter(|(i, q)| q.id != id && ed.lay.xs[*i] < *x)
                    .count();
                if k != from {
                    *moved = true;
                    let part = ed.seq.parts.remove(from);
                    ed.seq.parts.insert(k, part);
                    ed.relayout();
                }
            }
            Some(SeqDrag::Rows {
                lo, hi, dy, moved, ..
            }) => {
                // 끄는 줄(메시지 하나, 그룹 통째)은 손 아래 줄 사이로 — 여닫이가 맞을 때만
                let (l, h) = (*lo, *hi);
                let y = p.1 - *dy;
                let k = ed
                    .lay
                    .rows
                    .iter()
                    .enumerate()
                    .filter(|(i, r)| (*i < l || *i > h) && y > r.y + r.h / 2.)
                    .count();
                if k != l {
                    let mut rest = ed.seq.rows.clone();
                    let block: Vec<Row> = rest.drain(l..=h).collect();
                    let mut cand = rest;
                    for (j, r) in block.into_iter().enumerate() {
                        cand.insert(k + j, r);
                    }
                    if seq::valid(&cand) {
                        ed.seq.rows = cand;
                        *lo = k;
                        *hi = k + (h - l);
                        *moved = true;
                        ed.sel = match ed.sel.take() {
                            Some(SeqSel::Row(i)) if i == l => Some(SeqSel::Row(k)),
                            Some(SeqSel::Group(i)) if i == l => Some(SeqSel::Group(k)),
                            other => other,
                        };
                        ed.relayout();
                    }
                }
            }
            Some(SeqDrag::Draw { at, target, .. }) | Some(SeqDrag::End { at, target, .. }) => {
                *at = p;
                *target = lane;
            }
            Some(SeqDrag::GroupDraw { y1, .. }) => *y1 = p.1,
        }
        true
    }

    /// 놓았다 — 옮긴 것은 저장, 수명선 끌기는 새 메시지, 끝 끌기는 잇는 쪽 바꾸기, 그룹 그리기는 감싸기
    pub(crate) fn seq_drop(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = self.sed() else { return };
        let Some(drag) = ed.drag.take() else { return };
        match drag {
            SeqDrag::Part {
                before,
                moved: true,
                ..
            }
            | SeqDrag::Rows {
                before,
                moved: true,
                ..
            } => {
                ed.relayout();
                // seq_changed 는 같은 모습이면 쌓지 않는다 — 끄는 동안 이미 바뀌었으니 before 와 다르다
                self.seq_changed(before);
            }
            SeqDrag::Draw {
                from,
                y,
                at,
                target,
            } => {
                let text = t("diagrams.seq.newMsg");
                let to = match target {
                    Some(to) if to != from => to,
                    Some(_) if (at.1 - y).abs() > 18. => from.clone(),
                    _ => return,
                };
                self.seq_insert_row(
                    y,
                    Row::Msg {
                        from,
                        to,
                        text,
                        style: Style::Call,
                    },
                );
            }
            SeqDrag::End {
                row,
                from_end,
                target: Some(target),
                ..
            } => self.seq_edit(|ed| {
                if let Some(Row::Msg { from, to, .. }) = ed.seq.rows.get_mut(row) {
                    if from_end {
                        *from = target;
                    } else {
                        *to = target;
                    }
                }
            }),
            SeqDrag::GroupDraw { y0, y1 } => {
                ed.tool = SeqTool::Select;
                let (lo, hi) = (y0.min(y1), y0.max(y1));
                let inside: Vec<usize> = ed
                    .lay
                    .rows
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| {
                        let m = r.y + r.h / 2.;
                        m > lo && m < hi
                    })
                    .map(|(i, _)| i)
                    .collect();
                let (i, j) = match (inside.first(), inside.last()) {
                    (Some(&a), Some(&b)) => (a, b + 1),
                    _ => {
                        let g = ed.gap_at(lo);
                        (g, g)
                    }
                };
                let mut cand = ed.seq.rows.clone();
                cand.insert(j, Row::Close);
                cand.insert(
                    i,
                    Row::Open {
                        kind: Group::Opt,
                        text: t("diagrams.seq.newGroup"),
                    },
                );
                if seq::valid(&cand) {
                    let before = ed.seq.clone();
                    ed.seq.rows = cand;
                    ed.sel = Some(SeqSel::Group(i));
                    ed.pending_rename = Some(RenameTarget::Group(i));
                    self.seq_changed(before);
                } else {
                    self.seq_toast(t("diagrams.seq.toast.badGroup"), cx);
                }
            }
            _ => {}
        }
    }

    /// 끌기 없이 뗐다 — 그룹 도구였으면 누른 자리에 빈 그룹
    fn seq_release(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = self.sed() else { return };
        let Some((pos, _)) = ed.press.take() else {
            return;
        };
        if ed.tool == SeqTool::Group && ed.drag.is_none() && !ed.space {
            let y = ed.w(ed.local(pos)).1;
            ed.drag = Some(SeqDrag::GroupDraw { y0: y, y1: y });
            self.seq_drop(cx);
        }
    }

    /// 두 번 누르기 — 글자는 이름 바꾸기, 머리줄 빈 곳은 새 참여자, 수명선은 옆 수명선으로 가는 새 메시지
    fn seq_double(&mut self, pos: Point<Pixels>) {
        let Some(ed) = self.sed().filter(|ed| !ed.space) else {
            return;
        };
        let s = ed.local(pos);
        let p = ed.w(s);
        match ed.hit(s) {
            Hit::Head(id) => {
                ed.sel = Some(SeqSel::Part(id.clone()));
                ed.pending_rename = Some(RenameTarget::Part(id));
            }
            Hit::Row(i) => {
                ed.sel = Some(SeqSel::Row(i));
                ed.pending_rename = Some(RenameTarget::Row(i));
            }
            Hit::Tab(i) => {
                ed.sel = Some(SeqSel::Group(i));
                ed.pending_rename = Some(RenameTarget::Group(i));
            }
            Hit::Else(i) => ed.pending_rename = Some(RenameTarget::Row(i)),
            Hit::Header => self.seq_add_part(p.0),
            Hit::Lane(from) => {
                let i = ed.seq.col(&from).unwrap_or(0);
                let to = ed
                    .seq
                    .parts
                    .get(i + 1)
                    .or_else(|| i.checked_sub(1).and_then(|j| ed.seq.parts.get(j)))
                    .map_or(from.clone(), |q| q.id.clone());
                let text = t("diagrams.seq.newMsg");
                self.seq_insert_row(
                    p.1,
                    Row::Msg {
                        from,
                        to,
                        text,
                        style: Style::Call,
                    },
                );
            }
            Hit::End(..) | Hit::Grip(_) | Hit::Empty => {}
        }
    }

    /// 판에 손이 있을 때의 키. 받았으면 true
    pub(crate) fn seq_key(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(ed) = self.sed() else { return false };
        let m = &ks.modifiers;
        let key = ks.key.as_str();
        if m.platform && !m.alt && !m.control {
            match key {
                "z" if !m.shift => self.seq_undo(),
                "=" | "+" => ed.zoom_center(1.2),
                "-" => ed.zoom_center(1. / 1.2),
                "0" => ed.fit_pending = true,
                _ => return false,
            }
            return true;
        }
        // ⌥↑ / ⌥↓ — 고른 줄을 한 칸, 끌기와 같은 규칙
        if m.alt && !m.platform && (key == "up" || key == "down") {
            let Some(SeqSel::Row(i)) = ed.sel else {
                return false;
            };
            let j = if key == "up" {
                i.checked_sub(1)
            } else {
                Some(i + 1)
            };
            let Some(j) = j.filter(|&j| j < ed.seq.rows.len()) else {
                return true;
            };
            let mut cand = ed.seq.rows.clone();
            cand.swap(i, j);
            if seq::valid(&cand) {
                let before = ed.seq.clone();
                ed.seq.rows = cand;
                ed.sel = Some(SeqSel::Row(j));
                self.seq_changed(before);
            }
            return true;
        }
        if m.platform || m.control || m.alt {
            return false;
        }
        match key {
            "delete" | "backspace" if ed.sel.is_some() => self.seq_delete_sel(cx),
            "enter" => match ed.sel.clone() {
                Some(SeqSel::Part(id)) => ed.pending_rename = Some(RenameTarget::Part(id)),
                Some(SeqSel::Row(i)) => ed.pending_rename = Some(RenameTarget::Row(i)),
                Some(SeqSel::Group(i)) => ed.pending_rename = Some(RenameTarget::Group(i)),
                None => return false,
            },
            "space" => {
                ed.space = true;
                ed.hover_lane = None;
            }
            "v" => ed.tool = SeqTool::Select,
            "p" => ed.tool = SeqTool::Part,
            "n" => ed.tool = SeqTool::Note,
            "g" => ed.tool = SeqTool::Group,
            "escape" if ed.help => ed.help = false,
            "escape" if ed.sel.is_some() || ed.tool != SeqTool::Select => {
                ed.sel = None;
                ed.tool = SeqTool::Select;
            }
            _ => return false,
        }
        true
    }

    fn seq_wheel(&mut self, e: &ScrollEvent) {
        let Some(ed) = self.sed() else { return };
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

    /// 손이 수명선 위에 있으면 그 선을 강조한다(끌면 메시지가 생긴다는 표시)
    fn seq_hover(&mut self, pos: Point<Pixels>) -> bool {
        let Some(ed) = self.sed() else { return false };
        if ed.drag.is_some() || ed.space {
            return false;
        }
        let lane = match ed.hit(ed.local(pos)) {
            Hit::Lane(id) => Some(id),
            _ => None,
        };
        let changed = lane != ed.hover_lane;
        ed.hover_lane = lane;
        changed
    }

    /// .mmd 시퀀스 다이어그램 → 같은 이름의 .seq(이미 있으면 그걸 연다). 원본 .mmd 는 그대로 둔다
    pub(crate) fn convert_to_seq(&mut self, cx: &mut Context<Self>) {
        let Some(rel) = self.diagrams.selected.clone() else {
            return;
        };
        let Ok(parsed) = seq::parse_mermaid(&self.diagrams.body) else {
            return;
        };
        let stem = match rel.rfind('.') {
            Some(i) if !rel[i..].contains('/') => &rel[..i],
            _ => &rel,
        };
        let target = format!("{stem}{}", amber_gpui::vault::SEQ_EXT);
        let tree = tree_of(&self.db, Which::Diagrams);
        if tree.mtime(&target).is_none()
            && let Err(e) = tree.write_file(&target, &seq::to_text(&parsed))
        {
            self.diagrams.read_error = Some(e);
            return;
        }
        self.reload_tree(Which::Diagrams);
        self.open_diagram(&target, cx);
    }

    /// 머리줄 오른쪽 — 저장 상태, 자동 번호, 코드 판 켜고 끄기
    pub(crate) fn seq_actions(&self, k: &Tokens, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(ed) = self.diagrams.seq.as_ref() else {
            return Vec::new();
        };
        let status = match (&ed.save_error, ed.raw.is_some()) {
            (Some(e), _) => div()
                .tag("seq-save-error")
                .max_w(px(220.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(11.))
                .text_color(k.danger)
                .child(t_with("diagrams.flow.saveFailed", &[("msg", e)])),
            (None, true) => div(),
            (None, false) => div()
                .tag("seq-saved")
                .font_family(crate::markdown::MONO)
                .text_size(px(11.))
                .text_color(k.text_3)
                .child(t("diagrams.flow.saved")),
        };
        let numbers = button("seq-numbers", k, !ed.seq.autonumber, false)
            .child(icon("numbers", 14.).text_color(if ed.seq.autonumber {
                k.text
            } else {
                k.text_2
            }))
            .child(t("diagrams.seq.numbers"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.seq_edit(|ed| ed.seq.autonumber = !ed.seq.autonumber);
                cx.notify();
            }));
        let code = button("seq-code-toggle", k, !ed.code_open, false)
            .child(icon("code", 14.).text_color(if ed.code_open { k.text } else { k.text_2 }))
            .child(t("diagrams.flow.code"))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(ed) = this.sed() {
                    ed.code_open = !ed.code_open;
                    ed.fit_pending = true;
                }
                cx.notify();
            }));
        vec![
            status.into_any_element(),
            numbers.into_any_element(),
            code.into_any_element(),
        ]
    }

    pub(crate) fn seq_body(&self, k: &Tokens, cx: &mut Context<Self>) -> Div {
        let Some(ed) = self.diagrams.seq.as_ref() else {
            return div();
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(self.seq_stage(ed, k, cx))
            .when(ed.code_open, |d| d.child(self.seq_code(ed, k, cx)))
    }

    fn seq_stage(&self, ed: &SeqEd, k: &Tokens, cx: &mut Context<Self>) -> Stateful<Div> {
        let z = ed.zoom;
        let accent = k.warning;
        let l = &ed.lay;
        let renaming = |rt: &RenameTarget| ed.rename.as_ref().is_some_and(|(_, r)| r == rt);
        let target = match &ed.drag {
            Some(SeqDrag::Draw { target, .. } | SeqDrag::End { target, .. }) => target.clone(),
            _ => None,
        };
        let lifted_part = match &ed.drag {
            Some(SeqDrag::Part { id, x, .. }) => Some((id.clone(), *x)),
            _ => None,
        };
        let lifted_rows = match &ed.drag {
            Some(SeqDrag::Rows { lo, hi, .. }) => Some(*lo..=*hi),
            _ => None,
        };
        // 참여자 열의 화면 x — 끄는 열은 손을 따라간다
        let col_x = |i: usize, id: &str| match &lifted_part {
            Some((lid, x)) if lid == id => ed.s((*x, 0.)).0,
            _ => ed.s((l.xs[i], 0.)).0,
        };
        let sy = |y: f32| y * z + ed.pan.1;
        let sx = |x: f32| x * z + ed.pan.0;
        let mut step = 20. * z;
        while step < 14. {
            step *= 2.;
        }
        let mut sc = Scene {
            grid: (
                step,
                (ed.pan.0.rem_euclid(step), ed.pan.1.rem_euclid(step)),
                k.border_strong,
            ),
            frames: Vec::new(),
            tabs: Vec::new(),
            lifelines: Vec::new(),
            bands: Vec::new(),
            dividers: Vec::new(),
            arrows: Vec::new(),
            nums: Vec::new(),
            notes: Vec::new(),
            heads: Vec::new(),
            ghost_line: None,
            ghost_box: None,
            z,
            k: SceneInk {
                fill: k.box_fill,
                tab: k.glass_fill_hover.0,
                line: k.border_strong,
                life: k.border_strong,
                accent,
                soft: accent.opacity(0.14),
                note: accent.opacity(0.18),
                ink: k.primary_bg,
            },
        };
        let mut labels: Vec<AnyElement> = Vec::new();
        let text_div = |x: f32, y: f32, s: &str, size: f32, color: Hsla, start: bool| {
            // 한 줄 글자 — 가운데(start 면 왼쪽) 기준 x, 가운데 y
            let w = seq::text_w(s, size) * z + 16.;
            div()
                .absolute()
                .left(px(if start { x } else { x - w / 2. }))
                .top(px(y - size * z * 0.7))
                .w(px(w))
                .h(px(size * z * 1.4))
                .flex()
                .items_center()
                .when(!start, |d| d.justify_center())
                .whitespace_nowrap()
                .text_size(px(size * z))
                .text_color(color)
                .child(s.to_string())
        };
        // 그룹 틀, 탭, 갈래
        for g in &l.groups {
            let on = ed.sel == Some(SeqSel::Group(g.open));
            let (x0, y0, x1, y1) = (sx(g.x0), sy(g.y0 + 6.), sx(g.x1), sy(g.y1 - 4.));
            sc.frames.push((
                (x0, y0, x1, y1),
                if on { accent } else { k.border_strong },
                if on { 1.6 } else { 1.2 },
            ));
            if let Row::Open { kind, text } = &ed.seq.rows[g.open] {
                let (kw, lw) = SeqEd::tab_w(*kind, text);
                sc.tabs.push((x0, y0, (kw + lw) * z, 22. * z, kw * z));
                labels.push(
                    text_div(
                        x0 + kw * z / 2.,
                        y0 + 11. * z,
                        kind.name(),
                        10.5,
                        k.text,
                        false,
                    )
                    .font_family(crate::markdown::MONO)
                    .font_weight(FontWeight::BOLD)
                    .into_any_element(),
                );
                if !text.is_empty() && !renaming(&RenameTarget::Group(g.open)) {
                    labels.push(
                        text_div(x0 + (kw + 8.) * z, y0 + 11. * z, text, 11.5, k.text_2, true)
                            .into_any_element(),
                    );
                }
            }
            for &(e, ey) in &g.elses {
                let y = sy(ey + 10.);
                sc.dividers.push((x0, x1, y));
                if let Row::Else { text } = &ed.seq.rows[e]
                    && !renaming(&RenameTarget::Row(e))
                {
                    let shown = format!("[{}]", if text.is_empty() { "else" } else { text });
                    labels.push(
                        text_div(x0 + 10. * z, y + 11. * z, &shown, 11., k.text_2, true)
                            .into_any_element(),
                    );
                }
            }
        }
        // 수명선과 머리
        let bottom = sy(l.height);
        for (i, p) in ed.seq.parts.iter().enumerate() {
            let x = col_x(i, &p.id);
            let hot = target.as_deref() == Some(p.id.as_str())
                || ed.hover_lane.as_deref() == Some(p.id.as_str());
            sc.lifelines.push((x, sy(seq::HEAD_H), bottom, hot));
            let (w, top) = (l.ws[i] * z, sy(2.));
            let on = ed.sel == Some(SeqSel::Part(p.id.clone()));
            let lifted = lifted_part.as_ref().is_some_and(|(id, _)| *id == p.id);
            let (stroke, width) = if target.as_deref() == Some(p.id.as_str()) {
                (k.success, 2.2)
            } else if on || lifted {
                (accent, 1.6)
            } else {
                (k.border_strong, 1.2)
            };
            sc.heads
                .push((p.kind, (x - w / 2., top, w, 40. * z), stroke, width));
            if !renaming(&RenameTarget::Part(p.id.clone())) {
                let lx = if p.kind == Kind::Actor { x + 8. * z } else { x };
                let ly = sy(if p.kind == Kind::Db { 25. } else { 22. });
                labels.push(
                    text_div(lx, ly, &p.label.replace('\n', " "), 13., k.text, false)
                        .font_weight(FontWeight::SEMIBOLD)
                        .into_any_element(),
                );
            }
            if p.kind == Kind::Actor {
                let s = 15. * z;
                labels.push(
                    div()
                        .absolute()
                        .left(px(x - w / 2. + 18. * z - s / 2.))
                        .top(px(sy(22.) - s / 2.))
                        .child(icon("user", s).text_color(k.text_2))
                        .into_any_element(),
                );
            }
        }
        // 메시지와 노트
        for (i, row) in ed.seq.rows.iter().enumerate() {
            let on = ed.sel == Some(SeqSel::Row(i))
                || lifted_rows.as_ref().is_some_and(|r| r.contains(&i));
            match row {
                Row::Msg { text, style, .. } => {
                    let Some(g) = ed.msg(i) else { continue };
                    let r = &l.rows[i];
                    if on {
                        let extra = if g.self_ { 60. } else { 0. };
                        let (x0, x1) = (g.a.min(g.b) - 14., g.a.max(g.b) + 14. + extra);
                        sc.bands
                            .push((sx(x0), sy(r.y + 2.), (x1 - x0) * z, (r.h - 4.) * z));
                    }
                    let pts: Vec<(f32, f32)> = if g.self_ {
                        vec![
                            (g.a, g.ay),
                            (g.a + 42., g.ay),
                            (g.a + 42., g.ay + 22.),
                            (g.a + 3., g.ay + 22.),
                        ]
                    } else {
                        let end = g.b + if g.b > g.a { -2. } else { 2. };
                        vec![(g.a, g.ay), (end, g.ay)]
                    }
                    .into_iter()
                    .map(|p| ed.s(p))
                    .collect();
                    let sel = ed.sel == Some(SeqSel::Row(i));
                    sc.arrows.push((
                        pts,
                        *style,
                        if sel { accent } else { k.text_2 },
                        if sel { 2. } else { 1.5 } * z.max(0.7),
                    ));
                    if !renaming(&RenameTarget::Row(i)) {
                        for (j, line) in text.split('\n').enumerate() {
                            let (x, y) = ed.s((g.label.0, g.label.1 + j as f32 * 15.));
                            labels.push(
                                text_div(x, y, line, 12., k.text, g.self_).into_any_element(),
                            );
                        }
                    }
                    if ed.seq.autonumber
                        && let Some(n) = r.num
                    {
                        let (x, y) = ed.s((g.a, g.ay));
                        sc.nums.push((x, y));
                        labels.push(
                            text_div(x, y, &n.to_string(), 9.5, k.primary_fg, false)
                                .font_family(crate::markdown::MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .into_any_element(),
                        );
                    }
                }
                Row::Note { text, .. } => {
                    let Some((x, y, w, h)) = ed.note(i) else {
                        continue;
                    };
                    sc.notes.push(((sx(x), sy(y), w * z, h * z), on));
                    if !renaming(&RenameTarget::Row(i)) {
                        let lines: Vec<&str> = text.split('\n').collect();
                        let top = y + h / 2. - (lines.len() as f32 - 1.) * 8.;
                        for (j, line) in lines.iter().enumerate() {
                            let (cx_, cy_) = ed.s((x + w / 2., top + j as f32 * 16.));
                            labels.push(
                                text_div(cx_, cy_, line, 12., k.text, false).into_any_element(),
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        // 끄는 중의 점선 — 새 메시지, 끝 옮기기, 그룹 감싸기
        match &ed.drag {
            Some(SeqDrag::Draw {
                from,
                y,
                at,
                target,
            }) => {
                if let Some(fx) = ed.x_of(from) {
                    let pts = match target {
                        Some(t2) if t2 == from => {
                            vec![(fx, *y), (fx + 42., *y), (fx + 42., at.1), (fx, at.1)]
                        }
                        Some(t2) => vec![(fx, *y), (ed.x_of(t2).unwrap_or(at.0), *y)],
                        None => vec![(fx, *y), *at],
                    };
                    sc.ghost_line = Some(pts.into_iter().map(|p| ed.s(p)).collect());
                }
            }
            Some(SeqDrag::End {
                row,
                from_end,
                at,
                target,
            }) => {
                if let (Some(g), Some(Row::Msg { from, to, .. })) =
                    (ed.msg(*row), ed.seq.rows.get(*row))
                {
                    let fixed = ed.x_of(if *from_end { to } else { from }).unwrap_or(g.a);
                    let tx = target.as_deref().and_then(|t2| ed.x_of(t2)).unwrap_or(at.0);
                    sc.ghost_line = Some(vec![ed.s((fixed, g.ay)), ed.s((tx, g.ay))]);
                }
            }
            Some(SeqDrag::GroupDraw { y0, y1 }) => {
                let x0 = l.xs.first().copied().unwrap_or(0.) - 70.;
                let x1 = l.xs.last().copied().unwrap_or(300.) + 70.;
                sc.ghost_box = Some((sx(x0), sy(y0.min(*y1)), (x1 - x0) * z, (y1 - y0).abs() * z));
            }
            _ => {}
        }
        let viewport = ed.viewport.clone();
        let panning = matches!(ed.drag, Some(SeqDrag::Pan { .. }));
        let mut stage = div()
            .id("seq-stage")
            .tag("seq-stage")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(k.box_fill)
            .cursor(if panning {
                CursorStyle::ClosedHand
            } else if ed.space {
                CursorStyle::OpenHand
            } else if ed.tool != SeqTool::Select || ed.hover_lane.is_some() {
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
                    move |b, _, window, _| paint_scene(b, &sc, window),
                )
                .absolute()
                .inset_0(),
            )
            .children(labels);
        // 고른 메시지의 양 끝, 고른 그룹의 아래 손잡이
        if ed.drag.is_none()
            && ed.rename.is_none()
            && let Some(SeqSel::Row(i)) = ed.sel
            && let Some(g) = ed.msg(i)
        {
            let to = if g.self_ {
                (g.a + 3., g.ay + 22.)
            } else {
                (g.b, g.ay)
            };
            for (name, p) in [("seq-end-from", (g.a, g.ay)), ("seq-end-to", to)] {
                let (x, y) = ed.s(p);
                stage = stage.child(
                    div()
                        .tag(name)
                        .absolute()
                        .left(px(x - 5.5))
                        .top(px(y - 5.5))
                        .size(px(11.))
                        .rounded_full()
                        .bg(k.box_fill)
                        .border(px(1.6))
                        .border_color(accent),
                );
            }
        }
        if let Some(SeqSel::Group(open)) = ed.sel
            && let Some(g) = l.groups.iter().find(|g| g.open == open)
        {
            let (x, y) = ed.s(((g.x0 + g.x1) / 2., g.y1 - 4.));
            stage = stage.child(
                div()
                    .tag("seq-grip")
                    .absolute()
                    .left(px(x - 16.))
                    .top(px(y - 3.))
                    .w(px(32.))
                    .h(px(6.))
                    .rounded(px(3.))
                    .bg(accent),
            );
        }
        // 이름 입력
        if let Some((input, target)) = &ed.rename {
            let place = match target {
                RenameTarget::Part(id) => ed.seq.col(id).map(|i| {
                    let p = &ed.seq.parts[i];
                    let x = l.xs[i] + if p.kind == Kind::Actor { 8. } else { 0. };
                    let y = if p.kind == Kind::Db { 25. } else { 22. };
                    (ed.s((x, y)), (l.ws[i] - 20.) * z, 13. * z, false, true)
                }),
                RenameTarget::Row(i) => match ed.seq.rows.get(*i) {
                    Some(Row::Msg { text, .. }) => ed.msg(*i).map(|g| {
                        let n = seq::line_count(text) as f32;
                        let w = seq::text_w(&one_line(text), 12.).max(120.) + 30.;
                        let (cx_, cy_) = if g.self_ {
                            (g.label.0 + w / 2. - 15., g.label.1 + (n - 1.) * 7.5)
                        } else {
                            (g.label.0, g.label.1 + (n - 1.) * 7.5)
                        };
                        (ed.s((cx_, cy_)), w * z, 12. * z, false, false)
                    }),
                    Some(Row::Note { .. }) => ed.note(*i).map(|(x, y, w, h)| {
                        (
                            ed.s((x + w / 2., y + h / 2.)),
                            (w - 10.) * z,
                            12. * z,
                            false,
                            false,
                        )
                    }),
                    // 갈래, 그룹 탭의 글자는 왼쪽 정렬 — 칸을 글자 가운데에 두면 처음 글자 자리가 그대로 맞는다
                    Some(Row::Else { text }) => l
                        .groups
                        .iter()
                        .find(|g| g.elses.iter().any(|e| e.0 == *i))
                        .map(|g| {
                            let ey = g.elses.iter().find(|e| e.0 == *i).map_or(0., |e| e.1);
                            let shown = if text.is_empty() { "else" } else { text };
                            let tw = seq::text_w(&format!("[{shown}]"), 11.);
                            (
                                ed.s((g.x0 + 10. + tw / 2., ey + 21.)),
                                (tw.max(60.) + 60.) * z,
                                11. * z,
                                false,
                                false,
                            )
                        }),
                    _ => None,
                },
                RenameTarget::Group(i) => {
                    l.groups
                        .iter()
                        .find(|g| g.open == *i)
                        .and_then(|g| match &ed.seq.rows[*i] {
                            Row::Open { kind, text } => {
                                let (kw, _) = SeqEd::tab_w(*kind, text);
                                let tw = seq::text_w(text, 11.5);
                                Some((
                                    ed.s((g.x0 + kw + 8. + tw / 2., g.y0 + 17.)),
                                    (tw.max(60.) + 60.) * z,
                                    11.5 * z,
                                    false,
                                    false,
                                ))
                            }
                            _ => None,
                        })
                }
            };
            if let Some((at, w, fs, pill, strong)) = place {
                stage =
                    stage.child(rename_box(input, at, w, fs, pill, strong, k).tag("seq-rename"));
            }
        }
        if ed.seq.parts.is_empty() && ed.raw.is_none() {
            stage = stage.child(empty_hint(t("diagrams.seq.hint"), k));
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
                            .tag("seq-toast")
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
            .children(self.seq_ctx(ed, k, cx))
            .child(self.seq_tools(ed, k, cx))
            .when(ed.help, |s| {
                s.child(gesture_card(
                    &[
                        ("diagrams.gesture.pan", "diagrams.gesture.panDoes"),
                        ("diagrams.seq.gesture.cols", "diagrams.seq.gesture.colsDoes"),
                        ("diagrams.seq.gesture.rows", "diagrams.seq.gesture.rowsDoes"),
                        ("diagrams.seq.gesture.msg", "diagrams.seq.gesture.msgDoes"),
                        ("diagrams.gesture.rename", "diagrams.gesture.renameDoes"),
                        (
                            "diagrams.seq.gesture.group",
                            "diagrams.seq.gesture.groupDoes",
                        ),
                        ("diagrams.gesture.zoom", "diagrams.gesture.zoomDoes"),
                    ],
                    "seq-help-close",
                    cx.listener(|this, _, _, cx| {
                        if let Some(ed) = this.sed() {
                            ed.help = false;
                        }
                        cx.notify();
                    }),
                    k,
                ))
            })
            .child(self.seq_zoom(ed, k, cx))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                this.seq_wheel(e);
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    this.focus.focus(window, cx);
                    this.seq_press(e.position);
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.seq_release(cx);
                    cx.notify();
                }),
            )
            .on_hover(keep_cursor)
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                if this.seq_hover(e.position) {
                    cx.notify();
                }
            }))
            .on_drag(SeqGrab, {
                let this = cx.entity().downgrade();
                move |_, _, _, cx: &mut App| {
                    let _ = this.update(cx, |s, cx| {
                        s.seq_drag_start();
                        cx.notify();
                    });
                    cx.new(|_| SeqGrabView)
                }
            })
            .on_click(cx.listener(|this, e: &ClickEvent, _, cx| {
                if e.click_count() != 2 {
                    return;
                }
                let p = e.position();
                let moved = this.sed().and_then(|ed| ed.down).is_some_and(|d| {
                    f32::from((p.x - d.x).abs()) + f32::from((p.y - d.y).abs()) > 4.
                });
                if !moved {
                    this.seq_double(p);
                }
                cx.notify();
            }))
    }

    /// 고른 것 위에 뜨는 띠 — 모양/종류/방향 바꾸기, 갈래 더하기, 그룹 풀기, 지우기(빨간 쓰레기통)
    fn seq_ctx(&self, ed: &SeqEd, k: &Tokens, cx: &mut Context<Self>) -> Option<Div> {
        if ed.drag.is_some() || ed.rename.is_some() {
            return None;
        }
        let sel = ed.sel.clone()?;
        let reduce = cx.reduce_motion();
        let l = &ed.lay;
        let small = crate::segmented::Size::Small;
        let seg_item = |key: &'static str, i: usize, active: usize, label: String| {
            crate::segmented::item(key, i, i == active, small, k)
                .id(SharedString::from(format!("{key}-{i}")))
                .tag(SharedString::from(format!("{key}-{i}")))
                .child(label)
        };
        let text_btn = |id: &'static str, label: String| {
            div()
                .id(id)
                .tag(id)
                .h(px(26.))
                .px(px(8.))
                .flex()
                .items_center()
                .rounded(px(8.))
                .cursor_pointer()
                .text_size(px(11.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(k.text_2)
                .hover(|s| s.bg(k.glass_fill.0))
                .child(label)
        };
        let trash = div()
            .id("seq-ctx-delete")
            .tag("seq-ctx-delete")
            .size(px(26.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|s| s.bg(k.danger_soft))
            .child(icon("trash", 15.).text_color(k.danger))
            .on_click(cx.listener(|this, _, _, cx| {
                this.seq_delete_sel(cx);
                cx.notify();
            }));
        let mut bar = div()
            .flex()
            .items_center()
            .gap(px(4.))
            .p(px(4.))
            .rounded(px(12.))
            .bg(k.box_fill)
            .border_1()
            .border_color(k.border_strong)
            .shadow(k.glass_shadow(false))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let anchor: (f32, f32);
        match &sel {
            SeqSel::Part(id) => {
                let i = ed.seq.col(id)?;
                anchor = (l.xs[i], 0.);
                let kinds = [Kind::Box, Kind::Actor, Kind::Db];
                let active = kinds
                    .iter()
                    .position(|&k2| k2 == ed.seq.parts[i].kind)
                    .unwrap_or(0);
                let id = id.clone();
                bar = bar.child(
                    crate::segmented::bar("seq-ctx-kind", active, small, k, reduce).children(
                        kinds.into_iter().enumerate().map(|(j, kind)| {
                            let id = id.clone();
                            seg_item(
                                "seq-ctx-kind",
                                j,
                                active,
                                t(&format!("diagrams.seq.kind.{}", kind.name())),
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    let id = id.clone();
                                    this.seq_edit(|ed| {
                                        if let Some(p) =
                                            ed.seq.parts.iter_mut().find(|p| p.id == id)
                                        {
                                            p.kind = kind;
                                        }
                                    });
                                    cx.notify();
                                },
                            ))
                        }),
                    ),
                );
            }
            SeqSel::Row(i) => {
                let i = *i;
                match ed.seq.rows.get(i)? {
                    Row::Msg { style, .. } => {
                        let g = ed.msg(i)?;
                        anchor = (
                            if g.self_ { g.a + 30. } else { (g.a + g.b) / 2. },
                            l.rows[i].y,
                        );
                        let styles = [Style::Call, Style::Reply, Style::Async];
                        let active = styles.iter().position(|s| s == style).unwrap_or(0);
                        let keys = ["call", "reply", "async"];
                        bar = bar.child(
                            crate::segmented::bar("seq-ctx-style", active, small, k, reduce)
                                .children(styles.into_iter().enumerate().map(|(j, st)| {
                                    seg_item(
                                        "seq-ctx-style",
                                        j,
                                        active,
                                        t(&format!("diagrams.seq.style.{}", keys[j])),
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.seq_edit(|ed| {
                                                if let Some(Row::Msg { style, .. }) =
                                                    ed.seq.rows.get_mut(i)
                                                {
                                                    *style = st;
                                                }
                                            });
                                            cx.notify();
                                        },
                                    ))
                                })),
                        );
                        bar = bar.child(text_btn("seq-ctx-flip", "\u{21c4}".into()).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.seq_edit(|ed| {
                                    if let Some(Row::Msg { from, to, .. }) = ed.seq.rows.get_mut(i)
                                    {
                                        std::mem::swap(from, to);
                                    }
                                });
                                cx.notify();
                            }),
                        ));
                    }
                    Row::Note { side, .. } => {
                        let (x, _, w, _) = ed.note(i)?;
                        anchor = (x + w / 2., l.rows[i].y);
                        let sides = [Side::Left, Side::Over, Side::Right];
                        let active = sides.iter().position(|s| s == side).unwrap_or(1);
                        let keys = ["left", "over", "right"];
                        bar = bar.child(
                            crate::segmented::bar("seq-ctx-side", active, small, k, reduce)
                                .children(sides.into_iter().enumerate().map(|(j, sd)| {
                                    seg_item(
                                        "seq-ctx-side",
                                        j,
                                        active,
                                        t(&format!("diagrams.seq.side.{}", keys[j])),
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.seq_edit(|ed| {
                                                if let Some(Row::Note { side, .. }) =
                                                    ed.seq.rows.get_mut(i)
                                                {
                                                    *side = sd;
                                                }
                                            });
                                            cx.notify();
                                        },
                                    ))
                                })),
                        );
                    }
                    _ => return None,
                }
            }
            SeqSel::Group(open) => {
                let open = *open;
                let g = l.groups.iter().find(|g| g.open == open)?;
                anchor = (g.x0 + 100., g.y0 + 4.);
                let Row::Open { kind, .. } = &ed.seq.rows[open] else {
                    return None;
                };
                let active = seq::GROUPS.iter().position(|g2| g2 == kind).unwrap_or(0);
                bar = bar.child(
                    crate::segmented::bar("seq-ctx-group", active, small, k, reduce).children(
                        seq::GROUPS.into_iter().enumerate().map(|(j, gk)| {
                            seg_item("seq-ctx-group", j, active, gk.name().to_string())
                                .font_family(crate::markdown::MONO)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.seq_edit(|ed| {
                                        if let Some(Row::Open { kind, .. }) =
                                            ed.seq.rows.get_mut(open)
                                        {
                                            *kind = gk;
                                        }
                                        // 갈래를 못 두는 종류로 바꾸면 그 그룹의 갈래는 걷어낸다
                                        if !gk.takes_else() {
                                            let close = seq::group_close(&ed.seq.rows, open);
                                            for e in (open + 1..close).rev() {
                                                if matches!(ed.seq.rows[e], Row::Else { .. })
                                                    && seq::owner(&ed.seq.rows, e) == Some(open)
                                                {
                                                    ed.seq.rows.remove(e);
                                                }
                                            }
                                        }
                                    });
                                    cx.notify();
                                }))
                        }),
                    ),
                );
                if kind.takes_else() {
                    bar = bar.child(text_btn("seq-ctx-else", "+ else".into()).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.seq_edit(|ed| {
                                let close = seq::group_close(&ed.seq.rows, open);
                                ed.seq.rows.insert(
                                    close,
                                    Row::Else {
                                        text: "else".into(),
                                    },
                                );
                            });
                            cx.notify();
                        }),
                    ));
                }
                bar = bar.child(
                    text_btn("seq-ctx-ungroup", t("diagrams.seq.ungroup")).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.seq_delete_sel(cx);
                            cx.notify();
                        },
                    )),
                );
            }
        }
        if !matches!(sel, SeqSel::Group(_)) {
            bar = bar.child(trash);
        }
        let (x, y) = ed.s(anchor);
        Some(
            div()
                .absolute()
                .left(px(x - 300.))
                .top(px((y - 44.).max(8.)))
                .w(px(600.))
                .flex()
                .justify_center()
                .child(bar.tag("seq-ctx")),
        )
    }

    fn seq_tools(&self, ed: &SeqEd, k: &Tokens, cx: &mut Context<Self>) -> Div {
        let tools: [(
            &'static str,
            &'static str,
            &'static str,
            &'static str,
            SeqTool,
        ); 4] = [
            (
                "seq-tool-select",
                "pointer",
                "V",
                "diagrams.flow.tool.select",
                SeqTool::Select,
            ),
            (
                "seq-tool-part",
                "lifeline",
                "P",
                "diagrams.seq.tool.part",
                SeqTool::Part,
            ),
            (
                "seq-tool-note",
                "note",
                "N",
                "diagrams.seq.tool.note",
                SeqTool::Note,
            ),
            (
                "seq-tool-group",
                "frame",
                "G",
                "diagrams.seq.tool.group",
                SeqTool::Group,
            ),
        ];
        let mut bar = tool_bar(k);
        for (i, (id, name, key, label, tool)) in tools.into_iter().enumerate() {
            if i == 1 {
                bar = bar.child(tool_sep(k));
            }
            bar = bar.child(
                tool_button(id, name, key, label, ed.tool == tool, k).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if let Some(ed) = this.sed() {
                            ed.tool = tool;
                        }
                        cx.notify();
                    },
                )),
            );
        }
        bar =
            bar.child(tool_sep(k))
                .child(
                    tool_button("seq-undo", "undo", "", "diagrams.flow.undo", false, k).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.seq_undo();
                            cx.notify();
                        }),
                    ),
                )
                .child(tool_sep(k))
                .child(
                    tool_button("seq-help", "help", "", "diagrams.gesture.title", ed.help, k)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(ed) = this.sed() {
                                ed.help = !ed.help;
                            }
                            cx.notify();
                        })),
                );
        bottom_center(bar)
    }

    fn seq_zoom(&self, ed: &SeqEd, k: &Tokens, cx: &mut Context<Self>) -> Div {
        zoom_row()
            .child(
                zoom_chip("seq-zoom-out", k)
                    .child("\u{2212}")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(ed) = this.sed() {
                            ed.zoom_center(1. / 1.2);
                        }
                        cx.notify();
                    })),
            )
            .child(
                zoom_chip("seq-zoom-fit", k)
                    .font_family(crate::markdown::MONO)
                    .child(format!("{}%", (ed.zoom * 100.).round() as i64))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(ed) = this.sed() {
                            ed.fit_pending = true;
                        }
                        cx.notify();
                    })),
            )
            .child(zoom_chip("seq-zoom-in", k).child("+").on_click(cx.listener(
                |this, _, _, cx| {
                    if let Some(ed) = this.sed() {
                        ed.zoom_center(1.2);
                    }
                    cx.notify();
                },
            )))
    }

    fn seq_code(&self, ed: &SeqEd, k: &Tokens, cx: &mut Context<Self>) -> Div {
        let reduce = cx.reduce_motion();
        let active = if ed.fmt == SeqFmt::Amber { 0 } else { 1 };
        let small = crate::segmented::Size::Small;
        let tabs = crate::segmented::bar("seq-fmt", active, small, k, reduce).children(
            [
                (0, "Amber seq", SeqFmt::Amber),
                (1, "Mermaid", SeqFmt::Mermaid),
            ]
            .map(|(i, label, fmt)| {
                crate::segmented::item("seq-fmt", i, i == active, small, k)
                    .id(SharedString::from(format!("seq-fmt-{i}")))
                    .tag(if fmt == SeqFmt::Amber {
                        "seq-fmt-amber"
                    } else {
                        "seq-fmt-mermaid"
                    })
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.seq_set_fmt(fmt);
                        cx.notify();
                    }))
            }),
        );
        let msgs = ed
            .seq
            .rows
            .iter()
            .filter(|r| matches!(r, Row::Msg { .. }))
            .count();
        let status = match &ed.code_status {
            CodeStatus::Idle => (String::new(), k.text_3),
            CodeStatus::Reading => (t("diagrams.flow.code.reading"), k.text_3),
            CodeStatus::Ok => (
                t_with(
                    "diagrams.seq.code.ok",
                    &[
                        ("p", &ed.seq.parts.len().to_string()),
                        ("m", &msgs.to_string()),
                    ],
                ),
                k.success_text,
            ),
            CodeStatus::Err(e) => (e.clone(), k.danger),
        };
        let foot = if ed.fmt == SeqFmt::Amber {
            "diagrams.seq.foot.amber"
        } else {
            "diagrams.seq.foot.mermaid"
        };
        code_panel(tabs, status, ed.code.as_ref(), t(foot), k)
    }
}

#[cfg(test)]
mod tests {
    // gpui_kit::* 를 통째로 들이면 #[test] 가 gpui 의 test 매크로로 잡혀 끝없이 펼쳐진다 — 쓰는 것만
    use super::{Hit, SeqEd, SeqSel, many_lines, one_line, template};
    use amber_gpui::seq;
    use gpui_kit::{Bounds, point, px, size};

    fn ed() -> SeqEd {
        let s = seq::parse(
            "seq\nbox a \"A\"\nbox b \"B\"\na -> b \"hi\"\nopt \"x\" {\n  b ..> a \"back\"\n}\n",
        )
        .unwrap();
        let e = SeqEd::new(s, None);
        e.viewport
            .set(Bounds::new(point(px(0.), px(0.)), size(px(900.), px(700.))));
        e
    }

    #[test]
    fn hits_heads_rows_tabs_and_lanes() {
        let mut e = ed();
        let l = e.lay.clone();
        let at = |x: f32, y: f32| (x, y); // 확대 1, 이동 0 이라 월드 = 화면
        assert_eq!(e.hit(at(l.xs[0], 22.)), Hit::Head("a".into()));
        let r0 = &l.rows[0];
        assert_eq!(
            e.hit(at((l.xs[0] + l.xs[1]) / 2., r0.y + r0.h - 12.)),
            Hit::Row(0)
        );
        let g = &l.groups[0];
        assert_eq!(e.hit(at(g.x0 + 8., g.y0 + 16.)), Hit::Tab(1));
        let below = l.height - 10.;
        assert_eq!(e.hit(at(l.xs[1], below)), Hit::Lane("b".into()));
        assert_eq!(e.hit(at(l.xs[1] + 60., below)), Hit::Empty);
        // 고른 메시지는 양 끝이 손잡이
        e.sel = Some(SeqSel::Row(0));
        assert_eq!(e.hit(at(l.xs[1], r0.y + r0.h - 12.)), Hit::End(0, false));
    }

    #[test]
    fn fit_keeps_everything_on_screen() {
        let mut e = ed();
        assert!(e.fit());
        let (x0, _) = e.s((e.lay.groups[0].x0, 0.));
        let (x1, y1) = e.s((e.lay.groups[0].x1, e.lay.height));
        assert!(x0 >= 0. && x1 <= 900. && y1 <= 700.);
    }

    #[test]
    fn multi_line_labels_survive_the_one_line_input() {
        assert_eq!(many_lines(&one_line("a\nb")), "a\nb");
        assert_eq!(many_lines("plain"), "plain");
    }

    #[test]
    fn template_reads_back() {
        amber_gpui::i18n::init(Some("en"));
        let s = seq::parse(&template()).unwrap();
        assert_eq!(s.parts.len(), 3);
        assert_eq!(s.rows.len(), 3);
    }
}
