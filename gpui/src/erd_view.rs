// ERD 탭 — 지금 앱 ErdView.tsx(연결 → 스키마 → 표 트리, 머리, 캔버스)와 resin/viewer 의 PanZoom(view.ts).
// 그림은 resin 의 light/dark 룩(화이트보드: 판보다 한 단계 뜬 불투명한 카드와 회색 테)을 stage: false 로 — 판과 점 격자는 resin 무대 색으로 여기서 칠한다.
// 스냅샷(vault/erd/<연결>/<스키마>/schema.json) → erd_gen → resin::compile → svg::to_svg → usvg 를 뒤에서 돌리고,
// 같은 그림(키)이면 다시 그리지 않는다. 이동/확대는 resin 과 같다: 휠 = 포인터 자리, 끌기 = 이동, 더블클릭 = 맞춤.
// 누르기는 지금 앱 ErdCanvas.tsx 와 같다: 표 이름 = 오른쪽 패널, 컬럼 = 정보창, 표 몸통 = 초점만, 빈 곳 = 정보창 닫고
// 초점은 패널의 표로. 패널은 X 와 Esc 로만 닫힌다. 초점(흐림)은 그린 SVG 에 CSS 를 얹어 다시 읽는다(resin::viewer).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use amber_gpui::dbconn::{
    DbConnection, DbSchemaPref, conn_status, conn_status_dot, enabled_schemas, env_label,
    pref_audit, schema_folder, snapshot_path,
};
use amber_gpui::erd_gen::SchemaSnapshot;
use amber_gpui::i18n::{t, t_with};
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::Spike;
use crate::assets::icon;
use crate::day_card::Tag;
use crate::theme::{TabularNums, Tokens};
use crate::tip::tip;

pub const LIST_PANE: crate::pane::PaneGrab = crate::pane::PaneGrab {
    key: "amber.erd.list-width",
    min: 240.,
    max: 640.,
    on_right: false,
};
const SELECTED_KEY: &str = "amber.erd.selected";

#[derive(Default)]
pub struct ErdState {
    /// None = 아직 안 읽었다
    pub connections: Option<Vec<DbConnection>>,
    /// 스키마 폴더 → 스냅샷(없으면 None)
    pub snaps: HashMap<String, Option<Arc<SchemaSnapshot>>>,
    /// 스키마 폴더 → 마지막으로 푼 스냅샷 파일의 (수정 시각, 크기). 탭에 들어올 때마다 다시 읽는데,
    /// 59개 9MB 를 매번 풀면 UI 스레드가 60ms 넘게 멈춰 탭 이동이 걸렸다 — 안 바뀐 파일은 그대로 쓴다
    pub(crate) snap_stamps: HashMap<String, (std::time::SystemTime, u64)>,
    pub selected: Option<(String, String)>,
    /// 연 스키마 탭(연 차례) — doc_tabs.rs
    pub tabs: Vec<(String, String)>,
    /// 전체 화면 — 판이 앱 전체를 덮는다(단추, Esc 로 닫는다)
    pub fullscreen: bool,
    /// 판을 펼치며 창도 macOS 전체 화면으로 올렸다 — 닫을 때 되돌린다
    pub native_full: bool,
    pub expanded: HashSet<String>,
    pub width: f32,
    pub error: Option<String>,
    /// [개요] 보기 — 캔버스는 그대로 두고(시점을 잃지 않게) 몸통만 바꾼다
    pub overview: bool,
    pub ov_input: Option<Entity<InputState>>,
    pub ov_query: String,
    /// 트리에서 찾기(⌘F, 트리에 포커스가 있을 때)
    pub tree_find: Option<crate::note_find::TreeFindState>,
    /// 동기화 — 도는 중, 차례를 기다리는 스키마 폴더, 바뀐 것(띠), 이번 실행에 자동으로 한 번 해 본 것
    pub syncing: HashSet<String>,
    pub queued: HashSet<String>,
    pub diffs: HashMap<String, amber_gpui::schema_snapshot::SchemaDiff>,
    pub attempted: HashSet<String>,
    pub sync_failed: HashMap<String, crate::erd_sync::SyncFail>,
    /// DB 와 키체인 — None 이면 amber-core. 시험과 찍기는 가짜를 꽂는다
    pub db: Option<Rc<dyn crate::erd_sync::DbBackend>>,
    /// DB 연결 모달(새 연결, 편집)
    pub conn: Option<crate::erd_conn::ConnModal>,
    /// 다이어그램 탭 시절 ERD — 이번 실행에 한 번 옮기고, 남은 자동 생성물을 띠로 묻는다
    pub migrated: bool,
    pub legacy: Option<amber_gpui::erd_migrate::LegacyPlan>,
    pub confirm_legacy: bool,
    /// 끊을까 묻는 연결
    pub confirm_disconnect: Option<crate::erd_sync::Disconnect>,
    /// 그림 — resin 플레이그라운드를 띄운 웹뷰(erd_web.rs). 보기, 패널, 찾기는 웹이 갖는다
    pub web: Option<amber_gpui::erd_web::ErdWeb>,
    /// 웹에 보낸 그림(erd_drawing_id)과 테마(어두운가)
    pub web_key: String,
    pub web_dark: Option<bool>,
    /// 웹 아래의 커서 — GPUI 가 창 전체 커서를 쥐어서 웹뷰의 커서를 덮으니 웹이 알려 준 모양을 그 자리에 쓴다
    pub web_cursor: CursorStyle,
    /// 웹의 전체 화면 단추가 보이는 상태
    pub web_full: Option<bool>,
    /// 트리나 개요가 마지막으로 웹에 열어 달라고 한 표
    pub revealed: Option<String>,
    /// 방금 복사한 오류 글(복사 표시)
    pub copied: Option<String>,
}

/// 트리를 찾기로 거른 모양 — 남길 경로(없으면 다), 임시로 펼칠 경로, 칠할 검색어, 지금 것
#[derive(Default)]
struct TreeView {
    kept: Option<HashSet<String>>,
    expand: HashSet<String>,
    query: Option<String>,
    current: Option<String>,
}

impl TreeView {
    fn keeps(&self, path: &str) -> bool {
        self.kept.as_ref().is_none_or(|k| k.contains(path))
    }
}

fn conn_path(c: &DbConnection) -> String {
    format!("c{}", c.id)
}
fn schema_path(c: &DbConnection, schema: &str) -> String {
    format!("c{}/{schema}", c.id)
}
fn is_audit(name: &str) -> bool {
    name.ends_with("_aud") || name == "revinfo"
}
/// 즐겨찾기 스키마는 제 연결 안에서 맨 위로
fn sorted_schemas(c: &DbConnection) -> Vec<&DbSchemaPref> {
    let mut prefs = enabled_schemas(c);
    prefs.sort_by(|a, b| {
        (b.starred == Some(true))
            .cmp(&(a.starred == Some(true)))
            .then_with(|| cmp(&a.name, &b.name))
    });
    prefs
}
/// 도메인 표 먼저, 감사 표는 뒤로
fn sorted_tables(snap: &SchemaSnapshot) -> Vec<&amber_gpui::erd_gen::SnapshotTable> {
    let mut tables: Vec<_> = snap.tables.iter().collect();
    tables.sort_by(|a, b| {
        is_audit(&a.name)
            .cmp(&is_audit(&b.name))
            .then_with(|| cmp(&a.name, &b.name))
    });
    tables
}
fn cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

impl Spike {
    /// 처음 들어올 때 — 연결과 스냅샷을 읽고, 고른 스키마를 되살린다
    pub(crate) fn load_erd(&mut self) {
        let list: Vec<DbConnection> = match amber_gpui::dbconn::list_connections(&self.db) {
            Ok(rows) => rows
                .into_iter()
                .filter_map(|r| serde_json::from_value(r).ok())
                .collect(),
            Err(e) => {
                self.erd.error = Some(e.to_string());
                Vec::new()
            }
        };
        let tree = amber_gpui::vault::Tree::new(&self.db, &amber_gpui::vault::ERD);
        let mut snaps = HashMap::new();
        let mut stamps = HashMap::new();
        for c in &list {
            for p in enabled_schemas(c) {
                let (folder, path) = (schema_folder(c, &p.name), snapshot_path(c, &p.name));
                let stamp = std::fs::metadata(tree.abs(&path))
                    .ok()
                    .and_then(|m| Some((m.modified().ok()?, m.len())));
                let kept = stamp
                    .filter(|s| self.erd.snap_stamps.get(&folder) == Some(s))
                    .and_then(|_| self.erd.snaps.get(&folder).cloned());
                let snap = kept.unwrap_or_else(|| {
                    tree.read_file_if_exists(&path)
                        .ok()
                        .flatten()
                        .and_then(|body| amber_gpui::schema_snapshot::parse_snapshot(&body))
                        .map(Arc::new)
                });
                if let Some(s) = stamp {
                    stamps.insert(folder.clone(), s);
                }
                snaps.insert(folder, snap);
            }
        }
        let e = &mut self.erd;
        e.snap_stamps = stamps;
        if e.selected.is_none() {
            e.selected = amber_gpui::prefs::get(&self.db, SELECTED_KEY)
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                .and_then(|v| {
                    Some((
                        v.get("ulid")?.as_str()?.to_string(),
                        v.get("schema")?.as_str()?.to_string(),
                    ))
                });
        }
        e.snaps = snaps;
        // 고른 스키마의 연결은 펼쳐 둔다 — 다시 열었을 때 트리에서 어디인지 보이게
        if let Some((ulid, _)) = &e.selected
            && let Some(c) = list.iter().find(|c| &c.ulid == ulid)
        {
            e.expanded.insert(conn_path(c));
        }
        // 끊었거나 끈 스키마의 탭은 걷고, 되살린 스키마는 탭으로
        let alive = |(ulid, schema): &(String, String)| {
            list.iter()
                .any(|c| &c.ulid == ulid && enabled_schemas(c).iter().any(|p| &p.name == schema))
        };
        e.tabs.retain(|t| alive(t));
        if let Some(sel) = e.selected.clone().filter(|s| alive(s)) {
            crate::doc_tabs::remember(&mut e.tabs, sel);
        }
        e.connections = Some(list);
    }

    /// 고른 스키마 — (연결, 설정)
    fn erd_current(&self) -> Option<(&DbConnection, &DbSchemaPref)> {
        let (ulid, schema) = self.erd.selected.as_ref()?;
        let c = self
            .erd
            .connections
            .as_ref()?
            .iter()
            .find(|c| &c.ulid == ulid)?;
        let p = enabled_schemas(c).into_iter().find(|p| &p.name == schema)?;
        Some((c, p))
    }

    pub(crate) fn open_erd_schema(&mut self, ulid: &str, schema: &str, cx: &mut Context<Self>) {
        let next = Some((ulid.to_string(), schema.to_string()));
        self.erd.selected = next;
        crate::doc_tabs::remember(&mut self.erd.tabs, (ulid.to_string(), schema.to_string()));
        amber_gpui::prefs::set(
            &self.db,
            SELECTED_KEY,
            &serde_json::json!({"ulid": ulid, "schema": schema}).to_string(),
        );
        if let Some(c) = self
            .erd
            .connections
            .as_ref()
            .and_then(|l| l.iter().find(|c| c.ulid == ulid))
        {
            let p = conn_path(c);
            self.erd.expanded.insert(p);
            // 열 때 한 번, 스냅샷이 오래됐으면(10분) 다시 읽는다 — 폴링하지 않는다
            let synced = self
                .erd
                .snaps
                .get(&schema_folder(c, schema))
                .cloned()
                .flatten()
                .map(|s| s.synced_at);
            if amber_gpui::dbconn::is_stale(synced, self.db.now()) {
                let c = c.clone();
                if let Some(task) = self.erd_sync_one(&c, schema, cx) {
                    task.detach();
                }
            }
        }
    }

    /// render 에서 — 처음이면 읽고, 웹뷰를 붙이고, 그릴 원문과 테마를 보낸다
    pub(crate) fn prepare_erd(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.erd.connections.is_none() {
            self.erd_enter(cx);
        }
        if self.erd.web.is_none()
            && let Some((web, mut rx)) = amber_gpui::erd_web::ErdWeb::attach(window)
        {
            self.erd.web = Some(web);
            let w = window.window_handle();
            cx.spawn(async move |this, cx| {
                use futures::StreamExt;
                while let Some(msg) = rx.next().await {
                    let ok = cx.update_window(w, |_, window, cx| {
                        this.update(cx, |s, cx| s.erd_web_message(&msg, window, cx))
                    });
                    if !matches!(ok, Ok(Ok(()))) {
                        break;
                    }
                }
            })
            .detach();
        }
        let dark = Tokens::get(cx).dark;
        if self.erd.web_dark != Some(dark)
            && let Some(w) = self.erd.web.as_mut()
            && w.is_started()
        {
            w.eval(format!("amber.theme({dark})"));
            self.erd.web_dark = Some(dark);
        }
        let full = self.erd.fullscreen;
        if self.erd.web_full != Some(full)
            && let Some(w) = self.erd.web.as_mut()
        {
            w.eval(format!("amber.fullscreen({full})"));
            self.erd.web_full = Some(full);
        }
        self.draw_erd(cx);
    }

    /// 스냅샷 → resin 원문 → 웹뷰. 같은 그림(구조와 감사 표 보기)이면 다시 보내지 않는다 — 보기, 초점, 패널은 웹이 갖는다
    fn draw_erd(&mut self, cx: &mut Context<Self>) {
        let Some((conn, pref)) = self.erd_current() else {
            return;
        };
        let Some(snap) = self
            .erd
            .snaps
            .get(&schema_folder(conn, &pref.name))
            .cloned()
            .flatten()
        else {
            return;
        };
        let audit = pref_audit(pref);
        let title = pref.name.clone();
        let Some(drawing_id) = self.erd_drawing_id() else {
            return;
        };
        if self.erd.web_key == drawing_id {
            return;
        }
        self.erd.web_key = drawing_id.clone();
        cx.spawn(async move |this, cx| {
            let src = cx
                .background_executor()
                .spawn(async move { amber_gpui::erd_gen::generate_erd(&snap, Some(audit)).source })
                .await;
            let _ = this.update(cx, |s, cx| {
                if s.erd.web_key != drawing_id {
                    return;
                }
                let dark = Tokens::get(cx).dark;
                if let Some(w) = s.erd.web.as_mut() {
                    if w.is_started() {
                        w.eval(format!(
                            "amber.load({}, {})",
                            serde_json::to_string(&src).unwrap(),
                            serde_json::to_string(&title).unwrap()
                        ));
                    } else {
                        w.start(&src, &title, dark);
                        s.erd.web_dark = Some(dark);
                    }
                }
            });
        })
        .detach();
    }

    /// 지금 고른 스키마의 그림을 말하는 값 — 바뀌면 새 원문을 웹에 보낸다
    fn erd_drawing_id(&self) -> Option<String> {
        let (conn, pref) = self.erd_current()?;
        let snap = self
            .erd
            .snaps
            .get(&schema_folder(conn, &pref.name))
            .cloned()
            .flatten()?;
        Some(format!(
            "{}/{}/{}/{}",
            conn.ulid,
            pref.name,
            snap.fingerprint,
            pref_audit(pref)
        ))
    }

    /// 판 전체 화면 — 창도 macOS 전체 화면으로 함께 올리고 내린다
    pub(crate) fn set_erd_fullscreen(&mut self, on: bool, window: &mut Window) {
        self.erd.fullscreen = on;
        if on && !window.is_fullscreen() {
            self.erd.native_full = true;
            window.toggle_fullscreen();
        } else if !on && std::mem::take(&mut self.erd.native_full) && window.is_fullscreen() {
            window.toggle_fullscreen();
        }
    }

    /// 웹이 보낸 말(gpui/web/erd/embed.js)
    pub(crate) fn erd_web_message(&mut self, msg: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(msg) else {
            return;
        };
        match v["kind"].as_str().unwrap_or_default() {
            "ready" => {
                if let Some(w) = self.erd.web.as_mut() {
                    w.on_ready();
                }
            }
            // resin 의 전체 화면 단추 — Amber 의 판이 창을 덮는다
            "fullscreen" => {
                let on = !self.erd.fullscreen;
                self.set_erd_fullscreen(on, window);
            }
            "cursor" => {
                self.erd.web_cursor = match v["cursor"].as_str().unwrap_or_default() {
                    "pointer" => CursorStyle::PointingHand,
                    "grab" => CursorStyle::OpenHand,
                    "grabbing" => CursorStyle::ClosedHand,
                    "text" => CursorStyle::IBeam,
                    "col-resize" | "ew-resize" => CursorStyle::ResizeLeftRight,
                    "row-resize" | "ns-resize" => CursorStyle::ResizeUpDown,
                    "not-allowed" => CursorStyle::OperationNotAllowed,
                    _ => CursorStyle::Arrow,
                }
            }
            // resin 의 내려받기(PNG, SVG, .erd, SQL) — 웹뷰는 파일을 받지 않으니 받은 내용을 ~/Downloads 에 쓴다
            "download" => {
                if let (Some(name), Some(data)) = (v["name"].as_str(), v["data"].as_str()) {
                    save_download(name, data);
                }
            }
            // 웹뷰를 눌렀다 — GPUI 쪽 입력칸이 포커스를 쥐고 있으면 놓는다(⌘F, Esc 가 웹으로 가게)
            // 입력칸의 포커스만 놓고 뿌리에 둔다 — 아무것도 안 쥐면 Esc 가 뿌리의 키 처리(erd_escape)에 닿지 않는다
            "focus" => self.focus.focus(window, cx),
            _ => {}
        }
        cx.notify();
    }

    /// Esc — 안쪽부터: 펴 둔 오류 판, 그다음 웹(맨 위의 대화 상자, 컬럼 카드, 정보창. 다 닫혀 있으면 웹이 전체 화면을 닫는다)
    pub(crate) fn erd_escape(&mut self, _cx: &mut Context<Self>) -> bool {
        if crate::error_fold::unpin_all() {
            return true;
        }
        if let Some(w) = self.erd.web.as_mut()
            && w.is_ready()
        {
            w.eval("amber.escape()".into());
            return true;
        }
        false
    }

    /// ⌘F — resin 의 찾기(⌘K 판)를 열고 키보드를 웹뷰로
    pub(crate) fn erd_open_find(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        if self.erd_current().is_none() {
            return;
        }
        if let Some(w) = self.erd.web.as_mut() {
            w.focus();
            w.eval("amber.find()".into());
        }
    }

    /// 오류 복사 — 복사 표시를 잠깐 띄운다
    fn erd_copy(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        self.erd.copied = Some(text.clone());
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1200))
                .await;
            let _ = this.update(cx, |s, cx| {
                if s.erd.copied.as_ref() == Some(&text) {
                    s.erd.copied = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// 트리 — 연결 → 스키마(별표 먼저) → 표(감사 표는 뒤로). 찾기가 이 모양을 거른다
    pub(crate) fn erd_nodes(&self) -> Vec<amber_gpui::vault::Node> {
        use amber_gpui::vault::Node;
        let Some(list) = &self.erd.connections else {
            return Vec::new();
        };
        list.iter()
            .map(|c| Node {
                name: c.name.clone(),
                path: conn_path(c),
                is_dir: true,
                children: Some(
                    sorted_schemas(c)
                        .into_iter()
                        .map(|p| Node {
                            name: p.name.clone(),
                            path: schema_path(c, &p.name),
                            is_dir: true,
                            children: Some(
                                self.erd
                                    .snaps
                                    .get(&schema_folder(c, &p.name))
                                    .cloned()
                                    .flatten()
                                    .map(|snap| {
                                        sorted_tables(&snap)
                                            .into_iter()
                                            .map(|tb| Node {
                                                name: tb.name.clone(),
                                                path: format!(
                                                    "{}/{}",
                                                    schema_path(c, &p.name),
                                                    tb.name
                                                ),
                                                is_dir: false,
                                                children: None,
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default(),
                            ),
                        })
                        .collect(),
                ),
            })
            .collect()
    }

    /// 찾기의 Enter — 연결, 스키마는 펼치고(스키마면 그 ERD 도 연다) 찾기는 그대로, 표면 그 표를 열고 찾기를 닫는다
    pub(crate) fn erd_find_pick(&mut self, path: &str, is_dir: bool, cx: &mut Context<Self>) {
        let mut parts = path.splitn(3, '/');
        let (Some(conn), schema, table) = (parts.next(), parts.next(), parts.next()) else {
            return;
        };
        let Some(c) = self
            .erd
            .connections
            .as_ref()
            .and_then(|l| l.iter().find(|c| conn_path(c) == conn))
            .cloned()
        else {
            return;
        };
        if is_dir {
            self.erd.expanded.insert(path.to_string());
            if let Some(schema) = schema {
                self.open_erd_schema(&c.ulid, schema, cx);
            }
            return;
        }
        if let (Some(schema), Some(table)) = (schema, table) {
            self.erd.overview = false;
            self.erd_reveal_table(&c.ulid, schema, table, cx);
        }
        self.erd.tree_find = None;
    }

    /// 찾기가 열려 있으면 트리를 거른다
    fn erd_tree_view(&self) -> TreeView {
        let Some(f) = &self.erd.tree_find else {
            return TreeView::default();
        };
        let found = amber_gpui::tree_find::filter_tree(&self.erd_nodes(), &f.query);
        let active = !f.query.trim().is_empty();
        let mut kept = HashSet::new();
        fn walk(n: &[amber_gpui::vault::Node], kept: &mut HashSet<String>) {
            for x in n {
                kept.insert(x.path.clone());
                walk(x.children.as_deref().unwrap_or_default(), kept);
            }
        }
        walk(&found.nodes, &mut kept);
        TreeView {
            kept: active.then_some(kept),
            expand: found.expand.into_iter().collect(),
            query: active.then(|| f.query.clone()),
            current: found.matches.get(f.idx).map(|m| m.0.clone()),
        }
    }

    /// [개요] 로 — 캔버스가 안 보이니 찾기와 [보기] 판은 닫는다
    pub(crate) fn erd_show_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.erd.overview = true;
        self.erd_overview_input(window, cx);
    }

    /// 개요의 테이블 행 — ERD 보기로 돌아가 그 표의 패널을 연다
    pub(crate) fn erd_pick_from_overview(&mut self, table: &str, cx: &mut Context<Self>) {
        let Some((ulid, schema)) = self.erd.selected.clone() else {
            return;
        };
        self.erd.overview = false;
        self.erd_reveal_table(&ulid, &schema, table, cx);
    }

    /// 트리에서 표를 골랐다 — 웹이 그 표의 패널을 연다(그림이 아직이면 그린 다음에)
    fn erd_reveal_table(&mut self, ulid: &str, schema: &str, table: &str, cx: &mut Context<Self>) {
        // 지금 스키마가 아닐 때만 연다(여는 일에 오래된 스냅샷 다시 읽기가 딸려 있다)
        if self.erd.selected.as_ref() != Some(&(ulid.to_string(), schema.to_string())) {
            self.open_erd_schema(ulid, schema, cx);
        }
        // 원문이 먼저 가야 웹이 새 그림에서 표를 찾는다
        self.draw_erd(cx);
        self.erd.revealed = Some(table.to_string());
        if let Some(w) = self.erd.web.as_mut() {
            w.eval(format!("amber.reveal({})", serde_json::to_string(table).unwrap()));
        }
    }

    pub(crate) fn erd_body(
        &self,
        body_w: f32,
        k: &Tokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let width = crate::pane::effective(self.erd.width, LIST_PANE.min, body_w);
        div()
            .size_full()
            .flex()
            .children(self.tree_slot(width, self.erd_tree(width, body_w, k, cx), cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .pt(px(8.))
                    .pb(px(8.))
                    .pr(px(8.))
                    .pl(px(if self.tree_folded { 8. } else { 4. }))
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .overflow_hidden()
                            .border_1()
                            .border_color(k.glass_edge)
                            .rounded(px(16.))
                            .bg(k.box_fill)
                            .shadow(k.glass_shadow(false))
                            .when(!self.erd.fullscreen, |d| {
                                d.child(self.erd_card(k, window, cx))
                            }),
                    ),
            )
    }

    /// 판 속 — 탭 줄 + 고른 스키마. 전체 화면이면 판 대신 덮개(erd_fullscreen)가 그린다
    fn erd_card(&self, k: &Tokens, window: &Window, cx: &mut Context<Self>) -> Div {
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(self.erd_tab_strip(k, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(self.erd_detail(k, window, cx)),
            )
    }

    /// 전체 화면 — 앱 전체를 덮는다(탭 줄과 머리까지 그대로)
    pub(crate) fn erd_fullscreen(
        &self,
        k: &Tokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        self.erd.fullscreen.then(|| {
            div()
                .absolute()
                .inset_0()
                .occlude()
                .bg(k.bg)
                .p(px(8.))
                .child(
                    div()
                        .relative()
                        .size_full()
                        .overflow_hidden()
                        .border_1()
                        .border_color(k.glass_edge)
                        .rounded(px(16.))
                        .bg(k.box_fill)
                        .shadow(k.glass_shadow(false))
                        .child(self.erd_card(k, window, cx)),
                )
        })
    }

    fn erd_tab_strip(&self, k: &Tokens, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if self.erd.tabs.is_empty() {
            return None;
        }
        let conns = self.erd.connections.as_deref().unwrap_or(&[]);
        let tabs = self
            .erd
            .tabs
            .iter()
            .map(|key| {
                let conn = conns
                    .iter()
                    .find(|c| c.ulid == key.0)
                    .map(|c| c.name.clone())
                    .unwrap_or_default();
                let (open, close) = (key.clone(), key.clone());
                crate::doc_tabs::Tab {
                    label: key.1.clone(),
                    tip: format!("{conn} / {}", key.1),
                    active: self.erd.selected.as_ref() == Some(key),
                    open: Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.open_erd_schema(&open.0, &open.1, cx);
                        cx.notify();
                    })),
                    close: Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.close_erd_tab(&close, cx);
                        cx.notify();
                    })),
                }
            })
            .collect();
        let on_move = cx.listener(|this, &(from, to): &(usize, usize), _, cx| {
            crate::doc_tabs::move_tab(&mut this.erd.tabs, from, to);
            cx.notify();
        });
        Some(crate::doc_tabs::strip("erd-tabs", tabs, on_move, k))
    }

    /// 접힌 오류 — 끝에 [오류 복사](복사 표시 §8.5, 복사는 컬럼 이름 복사와 같은 길)를 붙인다
    fn erd_error_fold(
        &self,
        mut fold: crate::error_fold::Fold,
        text: String,
        k: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let reduce = cx.reduce_motion();
        let copied = self.erd.copied.as_deref() == Some(text.as_str());
        let copy_key: &'static str = if fold.key == "erd-sync-fail" {
            "erd-sync-copy"
        } else {
            "erd-build-copy"
        };
        let copy = crate::day_card::button(copy_key, k, false, false)
            .child(crate::copy_button::label(
                copy_key,
                copied,
                t("erd.fold.copy"),
                t("erd.fold.copied"),
                12.,
                k.text_2,
                18.,
                reduce,
            ))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.erd_copy(text.clone(), cx);
                cx.notify();
            }));
        fold.actions.push(copy.into_any_element());
        crate::error_fold::view(fold, k, reduce).into_any_element()
    }

    /// 탭의 X — 지금 것이면 오른쪽(없으면 왼쪽) 스키마로. 마지막이면 빈 안내(다시 들어와도 되살리지 않는다)
    pub(crate) fn close_erd_tab(&mut self, key: &(String, String), cx: &mut Context<Self>) {
        let tabs = &mut self.erd.tabs;
        let Some(i) = tabs.iter().position(|t| t == key) else {
            return;
        };
        tabs.remove(i);
        if self.erd.selected.as_ref() != Some(key) {
            return;
        }
        match crate::doc_tabs::neighbor(&self.erd.tabs, i) {
            Some((ulid, schema)) => self.open_erd_schema(&ulid, &schema, cx),
            None => {
                self.erd.selected = None;
                self.erd.fullscreen = false;
                amber_gpui::prefs::set(&self.db, SELECTED_KEY, "");
            }
        }
    }

    fn erd_tree(&self, width: f32, body_w: f32, k: &Tokens, cx: &mut Context<Self>) -> Div {
        let (bg, text) = (k.surface_2, k.text);
        let head = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(12.))
            .py(px(10.))
            .child(
                div()
                    .flex_1()
                    .text_size(px(13.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(k.text)
                    .child(t("erd.tree.title")),
            )
            .child(
                div()
                    .id("erd-tree-find")
                    .tag("erd-tree-find")
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(bg).text_color(text))
                    .tooltip(tip(t("common.find.treeTip")))
                    .child(icon("search", 14.).text_color(k.text_2))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.start_tree_find(crate::note_find::FindIn::Erd, window, cx);
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("erd-add-conn")
                    .tag("erd-add-conn")
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(bg).text_color(text))
                    .tooltip(tip(t("erd.db.tooltip.add")))
                    .child(icon("plus", 14.).text_color(k.text_2))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_conn_modal(None, window, cx);
                        cx.notify();
                    })),
            )
            .child(self.tree_fold_btn(k, cx));
        let view = self.erd_tree_view();
        let count = self.tree_find_matches(crate::note_find::FindIn::Erd).len();
        let body: AnyElement = match &self.erd.connections {
            None => div().into_any_element(),
            Some(list) if list.is_empty() => div()
                .p(px(14.))
                .flex()
                .flex_col()
                .items_start()
                .gap(px(10.))
                .text_size(px(12.5))
                .text_color(k.text_3)
                .child(t("erd.empty.noConnection"))
                .child(
                    crate::day_card::primary_button("erd-connect", k, false)
                        .child(icon("database", 14.).text_color(k.surface))
                        .child(t("erd.empty.connect"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_conn_modal(None, window, cx);
                            cx.notify();
                        })),
                )
                .into_any_element(),
            Some(_) if view.kept.as_ref().is_some_and(|k| k.is_empty()) => div()
                .px(px(14.))
                .py(px(10.))
                .text_size(px(12.5))
                .text_color(k.text_3)
                .child(t("common.find.treeEmpty"))
                .into_any_element(),
            Some(list) => div()
                .id("erd-tree")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px(px(6.))
                .pb(px(8.))
                .children(
                    list.iter()
                        .filter(|c| view.keeps(&conn_path(c)))
                        .flat_map(|c| self.erd_conn_rows(c, &view, k, cx)),
                )
                .into_any_element(),
        };
        let focus = self.etree_focus.clone();
        div()
            .relative()
            .w(px(width))
            .flex_shrink_0()
            .h_full()
            .pt(px(8.))
            .pb(px(8.))
            .pl(px(8.))
            .pr(px(4.))
            .child(
                // 트리 판 — 누르면 포커스를 가져가 그 뒤의 ⌘F 가 트리 찾기로 온다(캔버스의 ⌘F 와 안 겹치게)
                div()
                    .track_focus(&focus)
                    .size_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .border_1()
                    .border_color(k.glass_edge)
                    .rounded(px(16.))
                    .bg(k.box_fill)
                    .shadow(k.glass_shadow(false))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            let f = this.etree_focus.clone();
                            if !f.contains_focused(window, cx) {
                                f.focus(window, cx);
                            }
                        }),
                    )
                    .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                        if this.etree_focus.is_focused(window) {
                            this.focus.focus(window, cx);
                        }
                    }))
                    .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                        let m = &e.keystroke.modifiers;
                        if m.platform && !m.alt && e.keystroke.key == "f" {
                            this.start_tree_find(crate::note_find::FindIn::Erd, window, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }))
                    .child(head)
                    .children(self.tree_find_bar(crate::note_find::FindIn::Erd, count, k, cx))
                    .children(self.erd_legacy_banner(k, cx))
                    .child(body),
            )
            .child(self.pane_resizer(LIST_PANE, width, body_w, k, cx))
    }

    fn erd_row(id: String, depth: usize, selected: bool, k: &Tokens) -> Stateful<Div> {
        let fill = |pair: (Hsla, Hsla)| {
            linear_gradient(
                150.,
                linear_color_stop(pair.0, 0.),
                linear_color_stop(pair.1, 1.),
            )
        };
        div()
            .id(SharedString::from(id.clone()))
            .tag(id)
            .group("tree-row")
            .relative()
            .flex()
            .items_center()
            .gap(px(6.))
            .pl(px(8. + depth as f32 * 14.))
            .pr(px(6.))
            .py(px(4.))
            .rounded(px(6.))
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .text_size(px(13.5))
            .when(!selected, |d| {
                let bg = fill(k.glass_fill);
                d.hover(move |s| s.bg(bg))
            })
            .when(selected, |d| {
                d.bg(fill(k.glass_fill_accent))
                    .border_color(k.glass_edge_accent)
                    .shadow(k.glass_shadow(true)[..1].to_vec())
            })
    }

    fn erd_conn_rows(
        &self,
        c: &DbConnection,
        view: &TreeView,
        k: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let path = conn_path(c);
        let open = self.erd.expanded.contains(&path) || view.expand.contains(&path);
        let current = view.current.as_deref() == Some(path.as_str());
        let dot = conn_status_dot(conn_status(c));
        let folders: Vec<String> = enabled_schemas(c)
            .iter()
            .map(|p| schema_folder(c, &p.name))
            .collect();
        let running = folders
            .iter()
            .filter(|f| self.erd.syncing.contains(*f) || self.erd.queued.contains(*f))
            .count();
        let progress = (running > 0).then(|| (folders.len() - running, folders.len()));
        let dot_color = match dot {
            "ok" => k.success,
            "warn" => k.warning,
            "bad" => k.danger,
            _ => k.text_3,
        };
        let p = path.clone();
        let mut out = vec![
            Self::erd_row(format!("erd-{path}"), 0, false, k)
                .text_color(k.text)
                .font_weight(FontWeight::SEMIBOLD)
                .when(current, |d| {
                    d.shadow(vec![Tokens::ring(k.border_strong, 1.)])
                })
                .child(crate::expand::caret(
                    &format!("erd/{path}"),
                    open,
                    13.,
                    k.text_3,
                    cx.reduce_motion(),
                ))
                .child(icon("database", 14.).text_color(k.text_2))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(crate::note_find::label(
                            &c.name,
                            view.query.as_deref(),
                            current,
                            k,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(k.text_3)
                        // 동기화가 도는 동안은 상태 점 대신 진행 — 기다리는 이유가 여기 보인다
                        .when_some(progress, |d, (done, total)| {
                            d.child(t_with(
                                "erd.db.tree.progress",
                                &[("done", &done.to_string()), ("total", &total.to_string())],
                            ))
                        })
                        .when(progress.is_none(), |d| {
                            d.child(
                                div()
                                    .id(SharedString::from(format!("erd-dot-{path}")))
                                    .size(px(7.))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(dot_color)
                                    .when(!dot.is_empty(), |d| d.bg(dot_color))
                                    .tooltip(tip(amber_gpui::dbconn::conn_status_label(
                                        conn_status(c),
                                    ))),
                            )
                            .child(env_label(&c.env))
                        }),
                )
                .child({
                    let c = c.clone();
                    let edit = c.clone();
                    let gone = c.clone();
                    crate::note_names::row_actions(k)
                        .child(
                            crate::note_names::row_act(
                                format!("erd-sync-all-{path}"),
                                "refresh",
                                false,
                                k,
                            )
                            .tooltip(tip(t("erd.db.tree.syncAll")))
                            .when(progress.is_some(), |d| d.opacity(0.45))
                            .when(progress.is_none(), |d| {
                                d.on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    let todo = enabled_schemas(&c)
                                        .iter()
                                        .map(|p| p.name.clone())
                                        .collect();
                                    this.erd_sync_many(&c, todo, cx).detach();
                                    cx.notify();
                                }))
                            }),
                        )
                        .child(
                            crate::note_names::row_act(
                                format!("erd-edit-{path}"),
                                "settings",
                                false,
                                k,
                            )
                            .tooltip(tip(t("erd.db.tree.edit")))
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.open_conn_modal(Some(edit.clone()), window, cx);
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            crate::note_names::row_act(
                                format!("erd-disconnect-{path}"),
                                "x",
                                true,
                                k,
                            )
                            .tooltip(tip(t("erd.db.tree.disconnect")))
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.erd.confirm_disconnect = Some(gone.clone().into());
                                    cx.notify();
                                },
                            )),
                        )
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.erd.expanded.remove(&p) {
                        this.erd.expanded.insert(p.clone());
                    }
                    cx.notify();
                }))
                .into_any_element(),
        ];
        if !open {
            return out;
        }
        for p in sorted_schemas(c) {
            if view.keeps(&schema_path(c, &p.name)) {
                out.extend(self.erd_schema_rows(c, p, view, k, cx));
            }
        }
        out
    }

    fn erd_schema_rows(
        &self,
        c: &DbConnection,
        p: &DbSchemaPref,
        view: &TreeView,
        k: &Tokens,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let path = schema_path(c, &p.name);
        let open = self.erd.expanded.contains(&path) || view.expand.contains(&path);
        let current = view.current.as_deref() == Some(path.as_str());
        let folder = schema_folder(c, &p.name);
        let snap = self.erd.snaps.get(&folder).cloned().flatten();
        let selected = self.erd.selected.as_ref() == Some(&(c.ulid.clone(), p.name.clone()));
        let syncing = self.erd.syncing.contains(&folder);
        let queued = !syncing && self.erd.queued.contains(&folder);
        let starred = p.starred == Some(true);
        let (ulid, name, toggle) = (c.ulid.clone(), p.name.clone(), path.clone());
        let caret_path = path.clone();
        let mut out = vec![
            Self::erd_row(format!("erd-{path}"), 1, selected, k)
                .text_color(k.text)
                .font_weight(FontWeight::SEMIBOLD)
                .when(current && !selected, |d| {
                    d.shadow(vec![Tokens::ring(k.border_strong, 1.)])
                })
                .child(
                    div()
                        .id(SharedString::from(format!("erd-caret-{path}")))
                        .child(crate::expand::caret(
                            &format!("erd/{path}"),
                            open,
                            13.,
                            k.text_3,
                            cx.reduce_motion(),
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.erd.expanded.remove(&caret_path) {
                                this.erd.expanded.insert(caret_path.clone());
                            }
                            cx.stop_propagation();
                            cx.notify();
                        })),
                )
                .child(icon(if syncing { "refresh" } else { "table" }, 14.).text_color(k.text_2))
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(crate::note_find::label(
                            &p.name,
                            view.query.as_deref(),
                            current,
                            k,
                        )),
                )
                .when(!p.label.is_empty(), |d| {
                    d.child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(k.text_3)
                            .child(p.label.clone()),
                    )
                })
                .child(div().flex_1())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(k.text_3)
                        .when(syncing, |d| d.child(t("erd.db.tree.syncing")))
                        .when(queued, |d| d.child(t("erd.db.tree.queued")))
                        .when(!syncing && !queued, |d| {
                            d.when(starred, |d| {
                                d.child(icon("star-fill", 11.).text_color(k.text_2))
                            })
                            .children(
                                snap.as_ref().map(|s| {
                                    div().tabular_nums().child(s.tables.len().to_string())
                                }),
                            )
                        }),
                )
                .child({
                    let (id, c2, schema) = (c.id, c.clone(), p.name.clone());
                    let schema2 = schema.clone();
                    let star_key = if starred {
                        "erd.db.tree.unstar"
                    } else {
                        "erd.db.tree.star"
                    };
                    crate::note_names::row_actions(k)
                        .child(
                            crate::note_names::row_act(
                                format!("erd-star-{path}"),
                                if starred { "star-fill" } else { "star" },
                                false,
                                k,
                            )
                            .tooltip(tip(t(star_key)))
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.erd_toggle_star(id, &schema);
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            crate::note_names::row_act(
                                format!("erd-sync-{path}"),
                                "refresh",
                                false,
                                k,
                            )
                            .tooltip(tip(t("erd.db.tree.syncHere")))
                            .when(syncing, |d| d.opacity(0.45))
                            .when(!syncing, |d| {
                                d.on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if let Some(task) = this.erd_sync_one(&c2, &schema2, cx) {
                                        task.detach();
                                    }
                                    cx.notify();
                                }))
                            }),
                        )
                })
                // 스키마는 누르면 ERD, 펼침은 셰브론이 맡는다(처음 누를 땐 함께 펼친다)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_erd_schema(&ulid, &name, cx);
                    this.erd.expanded.insert(toggle.clone());
                    cx.notify();
                }))
                .into_any_element(),
        ];
        if !open {
            return out;
        }
        let Some(snap) = snap else {
            return out;
        };
        for tb in sorted_tables(&snap) {
            let leaf = format!("{path}/{}", tb.name);
            if !view.keeps(&leaf) {
                continue;
            }
            let current = view.current.as_deref() == Some(leaf.as_str());
            let (ulid, name) = (c.ulid.clone(), p.name.clone());
            out.push(
                Self::erd_row(format!("erd-{leaf}"), 2, false, k)
                    .text_color(k.text_2)
                    .when(current, |d| {
                        d.shadow(vec![Tokens::ring(k.border_strong, 1.)])
                    })
                    .child(div().w(px(13.)))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(crate::note_find::label(
                                &tb.name,
                                view.query.as_deref(),
                                current,
                                k,
                            )),
                    )
                    .when(!tb.comment.is_empty(), |d| {
                        d.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(11.5))
                                .text_color(k.text_3)
                                .child(tb.comment.clone()),
                        )
                    })
                    .on_click({
                        let table = tb.name.clone();
                        cx.listener(move |this, _, _, cx| {
                            this.erd_reveal_table(&ulid, &name, &table, cx);
                            cx.notify();
                        })
                    })
                    .into_any_element(),
            );
        }
        out
    }

    fn erd_detail(&self, k: &Tokens, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let Some((conn, pref)) = self.erd_current() else {
            let none = self.erd.connections.as_ref().is_some_and(|l| l.is_empty());
            return div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.))
                .child(icon("database", 30.).text_color(k.text_3))
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(k.text)
                        .child(t("erd.title")),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(k.text_3)
                        .child(t(if none {
                            "erd.empty.noConnection"
                        } else {
                            "erd.empty.pick"
                        })),
                )
                .when(none, |d| {
                    d.child(
                        crate::day_card::primary_button("erd-connect-detail", k, false)
                            .child(icon("database", 14.).text_color(k.surface))
                            .child(t("erd.empty.connect"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_conn_modal(None, window, cx);
                                cx.notify();
                            })),
                    )
                })
                .into_any_element();
        };
        let folder = schema_folder(conn, &pref.name);
        let snap = self.erd.snaps.get(&folder).cloned().flatten();
        let chip = |text: String, filled: bool| {
            div()
                .px(px(7.))
                .py(px(1.))
                .rounded(px(4.))
                .border_1()
                .border_color(k.border_strong)
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .when(filled, |d| d.bg(k.text).text_color(k.surface))
                .when(!filled, |d| d.text_color(k.text_2))
                .child(text)
        };
        let head = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(16.))
            .py(px(10.))
            .border_b_1()
            .border_color(k.glass_edge)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .text_size(px(12.))
                            .text_color(k.text_3)
                            .child(icon("database", 12.).text_color(k.text_3))
                            .child(conn.name.clone()),
                    )
                    .child(
                        div()
                            .tag("erd-title")
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(15.))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .text_color(k.text)
                            .child(pref.name.clone())
                            .when(!pref.label.is_empty(), |d| {
                                d.child(chip(pref.label.clone(), false))
                            })
                            .child(chip(env_label(&conn.env), conn.env == "prod")),
                    ),
            )
            .child(div().flex_1())
            .child(
                crate::note_ai_view::segmented(
                    "seg-erd-mode",
                    usize::from(self.erd.overview),
                    k,
                    cx.reduce_motion(),
                )
                .mr(px(4.))
                .child(
                    crate::note_ai_view::seg_tab(
                        "seg-erd-mode",
                        0,
                        "erd-mode-erd",
                        t("erd.mode.erd"),
                        !self.erd.overview,
                        k,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.erd.overview = false;
                        cx.notify();
                    })),
                )
                .child(
                    crate::note_ai_view::seg_tab(
                        "seg-erd-mode",
                        1,
                        "erd-mode-overview",
                        t("erd.mode.overview"),
                        self.erd.overview,
                        k,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.erd_show_overview(window, cx);
                        cx.notify();
                    })),
                ),
            )
            .child({
                // 동기화 — 도는 중, 마지막 동기화 시각, 처음. 실패했으면 단추가 접힌 오류가 된다(다시 시도는 그 안에)
                let syncing = self.erd.syncing.contains(&folder);
                if let Some(f) = self.erd.sync_failed.get(&folder).filter(|_| !syncing) {
                    let (c, p) = (conn.clone(), pref.name.clone());
                    let retry = crate::error_fold::action(
                        "erd-sync-retry",
                        "refresh",
                        t("erd.fold.retry"),
                        k,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(task) = this.erd_sync_one(&c, &p, cx) {
                            task.detach();
                        }
                        cx.notify();
                    }));
                    self.erd_error_fold(
                        crate::error_fold::Fold {
                            key: "erd-sync-fail",
                            title: t("erd.db.syncFailed"),
                            ago: Some(crate::notes_view::time_ago(f.at, self.db.now())),
                            cause: Some(f.cause.clone()),
                            detail: f.detail.clone(),
                            actions: vec![retry.into_any_element()],
                        },
                        f.text(),
                        k,
                        cx,
                    )
                } else {
                    let label = if syncing {
                        t("erd.db.syncingShort")
                    } else if let Some(s) = &snap {
                        t_with(
                            "erd.db.syncAgo",
                            &[(
                                "ago",
                                &crate::notes_view::time_ago(s.synced_at, self.db.now()),
                            )],
                        )
                    } else {
                        t("erd.db.sync")
                    };
                    let (c, p) = (conn.clone(), pref.name.clone());
                    // Loading success(DESIGN §8.7) — 도는 동안 도는 표시만, 막 끝났으면(새 스냅샷) 2초 동안 초록 '동기화됨'
                    let since = crate::motion::since(&format!("erd-sync/{folder}"), syncing);
                    let fresh = snap
                        .as_ref()
                        .is_some_and(|s| self.db.now() - s.synced_at < 10_000);
                    let phase = if syncing {
                        crate::loading_success::Phase::Busy
                    } else if since < crate::loading_success::DONE_SECS && fresh {
                        crate::loading_success::Phase::Done
                    } else {
                        crate::loading_success::Phase::Idle
                    };
                    let (inner, green) = crate::loading_success::content(
                        "erd-sync",
                        phase,
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(icon("refresh", 14.).text_color(k.text_2))
                            .child(label)
                            .into_any_element(),
                        t("erd.db.synced"),
                        k,
                        cx.reduce_motion(),
                    );
                    crate::day_card::button("erd-sync", k, false, false)
                        .h(px(crate::segmented::Size::Regular.height()))
                        .when(green > 0.01, |b| {
                            b.bg(crate::check_motion::mix(k.surface_2, k.success, green))
                                .border_color(crate::check_motion::mix(
                                    k.glass_edge,
                                    k.success,
                                    green,
                                ))
                        })
                        .child(inner)
                        .when(!syncing, |d| {
                            d.on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(task) = this.erd_sync_one(&c, &p, cx) {
                                    task.detach();
                                }
                                cx.notify();
                            }))
                        })
                        .into_any_element()
                }
            });
        let syncing = self.erd.syncing.contains(&folder);
        let body: AnyElement = match &snap {
            _ if self.erd.overview => self.erd_overview(snap.as_deref(), k, cx),
            Some(_) => self.erd_canvas(k, window, cx).into_any_element(),
            None => div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .when(syncing, |d| {
                    d.child(crate::spinner::spinner(k, cx.reduce_motion()))
                })
                .when(!syncing, |d| {
                    d.child(icon("table", 22.).text_color(k.text_3))
                })
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(k.text_3)
                        .child(t(if syncing {
                            "erd.db.syncingShort"
                        } else {
                            "erd.noSnapshot"
                        })),
                )
                .into_any_element(),
        };
        // 바뀐 것 띠 — 동기화가 구조 변화를 찾았을 때. 닫으면 사라진다
        let banner = self.erd.diffs.get(&folder).map(|d| {
            let f = folder.clone();
            div()
                .tag("erd-diff")
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(14.))
                .py(px(8.))
                .bg(k.surface_2)
                .border_b_1()
                .border_color(k.border)
                .text_size(px(12.5))
                .text_color(k.text_2)
                .child(icon("database", 14.).text_color(k.text_2))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(k.text)
                        .child(t("erd.db.banner.changed")),
                )
                .child(t_with(
                    "erd.db.banner.detail",
                    &[
                        ("ta", &d.tables_added.len().to_string()),
                        ("tr", &d.tables_removed.len().to_string()),
                        ("ca", &d.columns_added.len().to_string()),
                        ("cr", &d.columns_removed.len().to_string()),
                        (
                            "cc",
                            &(d.columns_changed.len() + d.constraint_tables.len()).to_string(),
                        ),
                    ],
                ))
                .child(div().flex_1())
                .child(
                    crate::day_card::button("erd-diff-close", k, false, false)
                        .child(t("common.close"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.erd.diffs.remove(&f);
                            cx.notify();
                        })),
                )
        });
        let meta = div()
            .tag("erd-meta")
            .px(px(16.))
            .py(px(8.))
            .border_t_1()
            .border_color(k.glass_edge)
            .text_size(px(11.5))
            .text_color(k.text_3)
            .child(format!(
                "vault/erd/{folder}{}",
                snap.as_ref()
                    .map(|s| format!(
                        " {}",
                        t_with(
                            "erd.db.overview.snapshot",
                            &[("time", &header_time(s.synced_at)), ("server", &s.server)]
                        )
                    ))
                    .unwrap_or_default()
            ));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(head)
            .when_some(self.erd.error.clone(), |d, e| {
                d.child(
                    crate::note_ai_view::note_box(crate::note_ai_view::Note::Error, k)
                        .tag("erd-error")
                        .mx(px(16.))
                        .mt(px(10.))
                        .child(e),
                )
            })
            .children(banner)
            .child(body)
            .child(meta)
            .into_any_element()
    }

    /// 캔버스 — 웹뷰가 이 자리에 뜬다. 자리는 그릴 때마다 맞추고, 덮는 창(대화 상자)이 있으면 숨긴다
    fn erd_canvas(&self, _k: &Tokens, _window: &Window, cx: &mut Context<Self>) -> Div {
        let me = cx.entity().downgrade();
        let covered = self.shielded();
        div()
            .tag("erd-canvas")
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .cursor(self.erd.web_cursor)
            .child(
                canvas(
                    |_, _, _| {},
                    move |b, _, _, cx| {
                        if covered {
                            return;
                        }
                        let _ = me.update(cx, |s, _| {
                            if let Some(w) = s.erd.web.as_mut() {
                                w.place(
                                    f32::from(b.origin.x),
                                    f32::from(b.origin.y),
                                    f32::from(b.size.width),
                                    f32::from(b.size.height),
                                );
                            }
                        });
                    },
                )
                .size_full(),
            )
    }
}

impl Spike {
    /// 옛 ERD 띠(.erd-legacy) — 다이어그램 탭 시절 ERD 파일이 남아 있다. 남기기 | 휴지통으로
    fn erd_legacy_banner(&self, k: &Tokens, cx: &mut Context<Self>) -> Option<Div> {
        let plan = self.erd.legacy.as_ref()?;
        Some(
            div()
                .tag("erd-legacy")
                .mx(px(10.))
                .mt(px(10.))
                .mb(px(4.))
                .px(px(12.))
                .py(px(10.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .rounded(px(8.))
                .bg(k.surface_2)
                .text_size(px(12.5))
                .line_height(relative(1.5))
                .text_color(k.text_2)
                .child(t_with("erd.legacy.body", &[("n", &plan.erds.to_string())]))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(6.))
                        .child(
                            crate::day_card::button("erd-legacy-keep", k, false, false)
                                .child(t("erd.legacy.keep"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.erd_keep_legacy();
                                    cx.notify();
                                })),
                        )
                        .child(
                            crate::day_card::danger_button("erd-legacy-trash", k)
                                .child(t("erd.legacy.trash"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.erd.confirm_legacy = true;
                                    cx.notify();
                                })),
                        ),
                ),
        )
    }

    /// 확인 창 — 연결 끊기(지워지는 것을 그 자리에서 말한다), 옛 ERD 정리(휴지통, 되돌릴 수 있다)
    pub(crate) fn erd_confirm_view(&self, k: &Tokens, cx: &mut Context<Self>) -> Option<Div> {
        use crate::erd_sync::DisconnectStatus;
        if let Some(d) = &self.erd.confirm_disconnect {
            let name = d.connection.name.clone();
            let busy = matches!(d.status, DisconnectStatus::Working);
            let partial = matches!(d.status, DisconnectStatus::SnapshotsLeft);
            let (cancel, confirm) = if self.settings.open {
                ("set-db-del-cancel", "set-db-del-confirm")
            } else {
                ("erd-disconnect-cancel", "erd-disconnect-ok")
            };
            let sentence = format!("{name} {}", t("erd.db.disconnect.body"));
            let body = StyledText::new(sentence).with_highlights(vec![(
                0..name.len(),
                HighlightStyle {
                    font_weight: Some(FontWeight::BOLD),
                    ..Default::default()
                },
            )]);
            let mut buttons = vec![
                crate::day_card::button(cancel, k, false, busy)
                    .child(t(if partial {
                        "common.close"
                    } else {
                        "common.cancel"
                    }))
                    .when(!busy, |b| {
                        b.on_click(cx.listener(|this, _, _, cx| this.close_disconnect(cx)))
                    }),
            ];
            if !partial {
                buttons.push(
                    crate::day_card::danger_button(confirm, k)
                        .when(busy, |b| b.opacity(0.45))
                        .child(t(if busy {
                            "erd.db.disconnect.working"
                        } else {
                            "erd.db.disconnect.confirm"
                        }))
                        .when(!busy, |b| {
                            b.on_click(cx.listener(|this, _, _, cx| {
                                this.erd_disconnect(cx);
                                cx.notify();
                            }))
                        }),
                );
            }
            let mut content = div().flex().flex_col().gap(px(8.));
            if partial {
                content = content.child(t_with(
                    "erd.db.disconnect.snapshotsLeft",
                    &[("name", &name)],
                ));
            } else {
                content = content.child(body);
                if let DisconnectStatus::Failed(msg) = &d.status {
                    content = content.child(
                        crate::note_ai_view::note_box(crate::note_ai_view::Note::Error, k)
                            .tag("disconnect-error")
                            .child(msg.clone()),
                    );
                }
            }
            return Some(crate::dialog::shell(
                k,
                440.,
                t("erd.db.disconnect.title"),
                content.into_any_element(),
                buttons,
                cx.listener(|this, _, _, cx| this.close_disconnect(cx)),
            ));
        }
        if self.section == crate::Section::Erd && self.erd.confirm_legacy {
            let n = self.erd.legacy.as_ref().map_or(0, |p| p.erds);
            return Some(crate::dialog::shell(
                k,
                440.,
                t("erd.legacy.confirmTitle"),
                div()
                    .child(t_with("erd.legacy.confirmBody", &[("n", &n.to_string())]))
                    .into_any_element(),
                vec![
                    crate::day_card::button("erd-legacy-cancel", k, false, false)
                        .child(t("common.cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.erd.confirm_legacy = false;
                            cx.notify();
                        })),
                    crate::day_card::danger_button("erd-legacy-ok", k)
                        .child(t("erd.legacy.confirm"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.erd_trash_legacy();
                            cx.notify();
                        })),
                ],
                cx.listener(|this, _, _, cx| {
                    this.erd.confirm_legacy = false;
                    cx.notify();
                }),
            ));
        }
        None
    }
}

/// 지금 앱 formatHeaderTime — 'YYYY-MM-DD HH:mm'(내 시간대)
pub(crate) fn header_time(ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

/// resin 이 내려받게 한 파일을 ~/Downloads 에 쓴다 — 같은 이름이 있으면 " 2", " 3" 을 붙이고 Finder 에서 보여 준다
fn save_download(name: &str, data: &str) {
    let Some(bytes) = base64_decode(data) else {
        return;
    };
    let Some(dir) = std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Downloads"))
    else {
        return;
    };
    let name = std::path::Path::new(name)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "schema".into());
    let (stem, ext) = match name.rsplit_once('.') {
        Some((a, b)) if !a.is_empty() => (a.to_string(), format!(".{b}")),
        _ => (name.clone(), String::new()),
    };
    let mut path = dir.join(&name);
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem} {n}{ext}"));
        n += 1;
    }
    if std::fs::write(&path, bytes).is_ok() {
        let _ = std::process::Command::new("open").arg("-R").arg(&path).spawn();
    }
}

/// 표준 base64(웹의 btoa) 풀기 — 내려받기 한 곳에서만 쓴다
fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let s = s.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    for chunk in s.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= val(c)? << (18 - 6 * i);
        }
        let bytes = n.to_be_bytes();
        out.extend_from_slice(&bytes[1..chunk.len()]);
    }
    Some(out)
}
