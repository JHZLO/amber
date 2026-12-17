// 화면 조작 시험대 — 헤드리스 창에 실제 시험판 화면(Spike)을 그리고 클릭, 키 입력, 끌기를 보내
// DB 에 남은 결과를 본다. 사람 손이 하던 확인(체크, 편집, 지우기 확인, 끌어 옮기기)을 여기서 한다.

use std::path::PathBuf;
use std::time::Instant;

use amber_gpui::db::{Clock, Db, get_i64};
use amber_gpui::todos;
use gpui_kit::{
    AppContext, Bounds, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point,
    ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, WindowAppearance, WindowBounds,
    WindowOptions, point, px, size,
};

use crate::{Spike, theme};

const DATE: &str = "2026-11-05";

/// 임시 폴더에 마이그레이션을 깐 DB 를 만들고, 할 일을 (내용, 부모 번호) 로 깐다
fn seeded(name: &str, items: &[(&str, Option<usize>)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("amber-ui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("amber.db");
    let db = Db::open(path.to_str().unwrap(), Clock::System).unwrap();
    amber_gpui::migrate::run(&db).unwrap();
    // 첫 실행 안내는 끝낸 것으로 — 안내 창이 다른 시험을 가리지 않게(안내 자체는 따로 시험한다)
    amber_gpui::ai_config::skip_ai_onboarding(&db).unwrap();
    let mut ids = Vec::new();
    for (content, parent) in items {
        let parent = parent.map(|i| ids[i]);
        ids.push(todos::create_todo(&db, content, DATE, parent, "day").unwrap());
    }
    path
}

fn open(cx: &mut TestAppContext, db: &PathBuf) -> VisualTestContext {
    open_with(cx, db, Clock::System)
}

/// 고정 시계 — 지우기가 진짜 휴지통 대신 데이터 폴더의 .trash/<n> 으로 간다
fn open_fixed(cx: &mut TestAppContext, db: &PathBuf) -> VisualTestContext {
    let at = std::sync::Arc::new(std::sync::atomic::AtomicI64::new(1_700_000_000_000));
    open_with(cx, db, Clock::Fixed(at))
}

thread_local! {
    /// 마지막으로 연 화면 — 화면에 안 보이는 상태(찾기 결과 수 등)를 시험이 읽는다
    static LAST: std::cell::RefCell<Option<gpui_kit::Entity<Spike>>> = const { std::cell::RefCell::new(None) };
}

fn spike() -> gpui_kit::Entity<Spike> {
    LAST.with(|l| l.borrow().clone()).expect("연 화면")
}

fn open_with(cx: &mut TestAppContext, db: &PathBuf, clock: Clock) -> VisualTestContext {
    open_at(cx, db, clock, size(px(1440.), px(920.)))
}

/// 창 크기를 정해 연다(넓은 창에서만 보이는 배치)
fn open_at(
    cx: &mut TestAppContext,
    db: &PathBuf,
    clock: Clock,
    win: gpui_kit::Size<Pixels>,
) -> VisualTestContext {
    let db = db.to_str().unwrap().to_string();
    let window = cx.update(|cx| {
        gpui_kit::init(cx);
        crate::app_init(cx);
        amber_gpui::i18n::init(Some("en"));
        theme::apply(Some("dark"), WindowAppearance::Dark, cx);
        let bounds = Bounds {
            origin: Point::default(),
            size: win,
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        let (window, view) = gpui_kit::open_window(options, cx, move |window, cx| {
            let db = Db::open(&db, clock).unwrap();
            let view = cx
                .new(|cx| Spike::new(db, DATE.to_string(), None, None, Instant::now(), window, cx));
            // 시험은 DB 와 키체인에 닿지 않는다 — ERD 동기화는 늘 거절당한다(시험이 바꿔 꽂는다)
            view.update(cx, |s, _| {
                s.erd.db = Some(std::rc::Rc::new(crate::erd_sync::Refuse))
            });
            view
        })
        .unwrap();
        LAST.with(|l| *l.borrow_mut() = Some(view));
        window
    });
    let vcx = VisualTestContext::from_window(window, cx);
    vcx.run_until_parked();
    vcx
}

/// 그 이름(debug_selector)의 요소 가운데를 누른다
fn click(cx: &mut VisualTestContext, name: &'static str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let bounds = cx
        .debug_bounds(name)
        .unwrap_or_else(|| panic!("화면에 {name} 이 없다"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
}

/// 움직임 줄이기 — 펴지는 판(드롭다운, 서랍)을 열자마자 안을 누르는 시험은 다 펴진 판을 본다
fn still(cx: &mut VisualTestContext) {
    cx.update(|_, cx| cx.set_reduce_motion(true));
}

fn bounds(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("화면에 {name} 이 없다"))
}

/// 그 이름의 요소를 눌러 to 까지 네 번에 나눠 끌고 놓는다(첫 움직임이 끌기를 시작한다)
fn drag(cx: &mut VisualTestContext, name: &'static str, to: Point<Pixels>) {
    let from = bounds(cx, name).center();
    drag_points(cx, from, to, Modifiers::none());
}

fn drag_points(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>, m: Modifiers) {
    cx.simulate_mouse_move(from, None, m);
    cx.simulate_mouse_down(from, MouseButton::Left, m);
    for i in 1..=4 {
        let f = i as f32 / 4.;
        let p = point(from.x + (to.x - from.x) * f, from.y + (to.y - from.y) * f);
        cx.simulate_mouse_move(p, MouseButton::Left, m);
        cx.run_until_parked();
    }
    cx.simulate_mouse_up(to, MouseButton::Left, m);
    cx.run_until_parked();
}

/// 타임테이블 그리드에서 그 분(자정부터)의 창 y
fn tt_y(cx: &mut VisualTestContext, min: f64) -> Pixels {
    let grid = bounds(cx, "tt-grid");
    grid.top() + px((min / 60. * crate::tt_card::HOUR_H as f64) as f32)
}

/// 처음 스크롤은 시계(지금 - 1시간)를 따른다 — 그 분이 보이는 판 위쪽에 오게 굴린다
fn scroll_tt_to(cx: &mut VisualTestContext, min: f64) {
    // 펼친 기둥에서는 휠이 먼저 기둥을 접는다 — 시간표만 남긴 뒤 굴린다
    still(cx);
    cx.update(|_, cx| spike().update(cx, |s, _| s.side_fold = true));
    cx.run_until_parked();
    let view = bounds(cx, "tt-scroll");
    let dy = view.top() + px(40.) - tt_y(cx, min);
    cx.simulate_event(ScrollEvent {
        position: view.center(),
        delta: ScrollDelta::Pixels(point(px(0.), dy)),
        ..Default::default()
    });
    cx.run_until_parked();
}

/// (date, start_min, end_min, title) 를 id 순으로
fn blocks_of(db: &PathBuf) -> Vec<(String, i64, i64, String)> {
    let db = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    db.select("SELECT * FROM time_blocks ORDER BY id", &[])
        .unwrap()
        .iter()
        .map(|r| {
            (
                text(r, "date"),
                get_i64(r, "start_min").unwrap(),
                get_i64(r, "end_min").unwrap(),
                text(r, "title"),
            )
        })
        .collect()
}

/// 블록 하나(10:00 - 11:00)를 깔고 연다
fn with_block(cx: &mut TestAppContext, name: &str) -> (PathBuf, VisualTestContext) {
    let db = seeded(name, &[]);
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        amber_gpui::blocks::create_block(&d, DATE, 600, 660, "Meeting", None).unwrap();
    }
    let mut ui = open(cx, &db);
    scroll_tt_to(&mut ui, 570.);
    (db, ui)
}

/// 같은 부모 아래 형제 순서(sort_order)
fn order(db: &PathBuf, parent: Option<i64>) -> Vec<i64> {
    let db = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    db.select(
        "SELECT id FROM todos WHERE parent_id IS ?1 ORDER BY sort_order, id",
        &[parent.map_or(
            rusqlite::types::Value::Null,
            rusqlite::types::Value::Integer,
        )],
    )
    .unwrap()
    .iter()
    .filter_map(|r| get_i64(r, "id"))
    .collect()
}

fn row(db: &PathBuf, id: i64) -> Option<amber_gpui::db::Row> {
    let db = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    db.select(
        "SELECT * FROM todos WHERE id = ?1",
        &[rusqlite::types::Value::Integer(id)],
    )
    .unwrap()
    .into_iter()
    .next()
}

fn text(r: &amber_gpui::db::Row, key: &str) -> String {
    r.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

fn done_of(db: &PathBuf, id: i64) -> Option<i64> {
    let db = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    let rows = db
        .select(
            "SELECT done FROM todos WHERE id = ?1",
            &[rusqlite::types::Value::Integer(id)],
        )
        .unwrap();
    rows.first().and_then(|r| get_i64(r, "done"))
}

#[gpui_kit::test]
fn checking_a_row_marks_it_done(cx: &mut TestAppContext) {
    let db = seeded("check", &[("first", None), ("second", None)]);
    let mut ui = open(cx, &db);
    click(&mut ui, "chk-2-false");
    assert_eq!(done_of(&db, 2), Some(1));
    assert_eq!(done_of(&db, 1), Some(0));
}

#[gpui_kit::test]
fn clicking_the_text_edits_it_and_enter_saves(cx: &mut TestAppContext) {
    let db = seeded("edit", &[("old name", None)]);
    let mut ui = open(cx, &db);
    click(&mut ui, "txt-1-false");
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("new name");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    assert_eq!(text(&row(&db, 1).unwrap(), "content"), "new name");
}

#[gpui_kit::test]
fn clicking_a_group_header_renames_it(cx: &mut TestAppContext) {
    let db = seeded("edit-group", &[("old group", None), ("child", Some(0))]);
    let mut ui = open(cx, &db);
    click(&mut ui, "txt-1-false");
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("new group");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    assert_eq!(text(&row(&db, 1).unwrap(), "content"), "new group");
}

#[gpui_kit::test]
fn deleting_asks_first_and_cancel_keeps_the_row(cx: &mut TestAppContext) {
    let db = seeded(
        "delete",
        &[("group", None), ("child", Some(0)), ("other", None)],
    );
    let mut ui = open(cx, &db);
    click(&mut ui, "del-1");
    click(&mut ui, "confirm-cancel");
    assert!(row(&db, 1).is_some());
    click(&mut ui, "del-1");
    click(&mut ui, "confirm-delete");
    assert!(row(&db, 1).is_none(), "묶음이 지워진다");
    assert!(row(&db, 2).is_none(), "하위도 함께 지워진다");
    assert!(row(&db, 3).is_some());
}

#[gpui_kit::test]
fn adding_a_sub_item_puts_it_under_its_parent(cx: &mut TestAppContext) {
    let db = seeded("child", &[("parent", None)]);
    let mut ui = open(cx, &db);
    click(&mut ui, "add-1");
    ui.simulate_input("kid");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    let kid = row(&db, 2).expect("하위 항목");
    assert_eq!(text(&kid, "content"), "kid");
    assert_eq!(get_i64(&kid, "parent_id"), Some(1));
    assert_eq!(text(&kid, "due_date"), DATE);
}

#[gpui_kit::test]
fn parking_takes_the_date_off(cx: &mut TestAppContext) {
    let db = seeded("park", &[("someday", None)]);
    let mut ui = open(cx, &db);
    click(&mut ui, "park-1");
    assert!(get_i64(&row(&db, 1).unwrap(), "parked_at").is_some());
}

#[gpui_kit::test]
fn bringing_overdue_items_moves_them_to_the_day(cx: &mut TestAppContext) {
    let db = seeded("overdue", &[]);
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        todos::create_todo(&d, "late", "2026-11-01", None, "day").unwrap();
    }
    let mut ui = open(cx, &db);
    click(&mut ui, "bring-all");
    assert_eq!(text(&row(&db, 1).unwrap(), "due_date"), DATE);
}

#[gpui_kit::test]
fn the_calendar_and_week_unit_change_what_is_shown(cx: &mut TestAppContext) {
    let db = seeded("calendar", &[("today item", None)]);
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        todos::create_todo(&d, "next day item", "2026-11-06", None, "day").unwrap();
    }
    let mut ui = open(cx, &db);
    assert!(ui.debug_bounds("txt-1-false").is_some());
    click(&mut ui, "cal-2026-11-06");
    assert!(ui.debug_bounds("txt-2-false").is_some(), "고른 날의 목록");
    assert!(ui.debug_bounds("txt-1-false").is_none());
    click(&mut ui, "unit-week");
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    assert_eq!(
        amber_gpui::prefs::get(&d, "amber.todo.unit").as_deref(),
        Some("week")
    );
    assert!(
        ui.debug_bounds("txt-2-false").is_none(),
        "주 단위는 주 할 일만"
    );
}

#[gpui_kit::test]
fn pulling_from_the_drawer_brings_it_to_today(cx: &mut TestAppContext) {
    let db = seeded("drawer", &[("someday", None)]);
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        todos::park_subtree(&d, 1).unwrap();
    }
    let mut ui = open(cx, &db);
    still(&mut ui);
    click(&mut ui, "drawer");
    click(&mut ui, "tab-parked");
    click(&mut ui, "parked-1");
    let r = row(&db, 1).unwrap();
    assert!(get_i64(&r, "parked_at").is_none());
    let today = amber_gpui::dates::today_str(chrono::Local::now().timestamp_millis());
    assert_eq!(
        text(&r, "due_date"),
        today,
        "서랍에서 꺼내면 보고 있는 날이 아니라 오늘로"
    );
}

#[gpui_kit::test]
fn dragging_a_row_up_puts_it_first(cx: &mut TestAppContext) {
    let db = seeded("drag-order", &[("a", None), ("b", None), ("c", None)]);
    let mut ui = open(cx, &db);
    let grip = bounds(&mut ui, "grip-3").center();
    let first = bounds(&mut ui, "txt-1-false");
    // 첫 줄의 가운데보다 위 = 맨 앞 자리. 가로로는 움직이지 않는다(깊이 그대로)
    drag(&mut ui, "grip-3", point(grip.x, first.top() + px(2.)));
    assert_eq!(order(&db, None), vec![3, 1, 2]);
}

#[gpui_kit::test]
fn dragging_an_overdue_item_into_the_day_moves_it_there(cx: &mut TestAppContext) {
    let db = seeded("drag-overdue", &[("a", None), ("b", None)]);
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        todos::create_todo(&d, "late", "2026-11-01", None, "day").unwrap();
    }
    let mut ui = open(cx, &db);
    still(&mut ui);
    click(&mut ui, "overdue-head");
    // 밀린 줄에도 손잡이가 있다 — 오늘 목록 첫 줄 위에 놓으면 이 날의 맨 앞으로
    let grip = bounds(&mut ui, "grip-3").center();
    let first = bounds(&mut ui, "txt-1-false");
    drag(&mut ui, "grip-3", point(grip.x, first.top() + px(2.)));
    assert_eq!(text(&row(&db, 3).unwrap(), "due_date"), DATE);
    assert_eq!(order(&db, None), vec![3, 1, 2]);
}

#[gpui_kit::test]
fn a_failed_drop_rolls_back_the_move_and_carry(cx: &mut TestAppContext) {
    let db = seeded("drop-rollback", &[("a", None), ("b", None)]);
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    todos::create_todo(&d, "late", "2026-11-01", None, "day").unwrap();
    d.conn
        .execute_batch(
            "CREATE TRIGGER fail_second BEFORE UPDATE OF sort_order ON todos
        WHEN NEW.sort_order = 1 BEGIN SELECT RAISE(ABORT, 'reorder'); END;",
        )
        .unwrap();
    let before = d.select("SELECT * FROM todos ORDER BY id", &[]).unwrap();
    let mut ui = open(cx, &db);
    still(&mut ui);
    click(&mut ui, "overdue-head");
    let grip = bounds(&mut ui, "grip-3").center();
    let first = bounds(&mut ui, "txt-1-false");
    drag(&mut ui, "grip-3", point(grip.x, first.top() + px(2.)));
    assert_eq!(
        d.select("SELECT * FROM todos ORDER BY id", &[]).unwrap(),
        before
    );
    assert!(
        d.select("SELECT * FROM todo_carries", &[])
            .unwrap()
            .is_empty()
    );
}

#[gpui_kit::test]
fn an_overdue_item_dropped_inside_the_strip_stays_put(cx: &mut TestAppContext) {
    let db = seeded("drag-overdue-strip", &[("a", None)]);
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        todos::create_todo(&d, "late 1", "2026-11-01", None, "day").unwrap();
        todos::create_todo(&d, "late 2", "2026-11-02", None, "day").unwrap();
    }
    let mut ui = open(cx, &db);
    click(&mut ui, "overdue-head");
    // 띠 안에서 다른 밀린 줄 위로 끌어 놓는다 — 날짜도 순서도 그대로
    let grip = bounds(&mut ui, "grip-3").center();
    let other = bounds(&mut ui, "txt-2-true");
    drag(&mut ui, "grip-3", point(grip.x, other.top() + px(2.)));
    assert_eq!(text(&row(&db, 3).unwrap(), "due_date"), "2026-11-02");
    assert_eq!(text(&row(&db, 2).unwrap(), "due_date"), "2026-11-01");
    assert_eq!(order(&db, None), vec![1, 2, 3]);
}

#[gpui_kit::test]
fn dragging_right_makes_it_a_sub_item(cx: &mut TestAppContext) {
    let db = seeded("drag-indent", &[("a", None), ("b", None)]);
    let mut ui = open(cx, &db);
    let grip = bounds(&mut ui, "grip-2").center();
    // 한 단(24px) 남짓 오른쪽 = 바로 위 줄의 하위
    drag(&mut ui, "grip-2", point(grip.x + px(30.), grip.y));
    assert_eq!(get_i64(&row(&db, 2).unwrap(), "parent_id"), Some(1));
    assert_eq!(order(&db, None), vec![1]);
}

#[gpui_kit::test]
fn a_failed_parent_recount_rolls_back_the_drop(cx: &mut TestAppContext) {
    let db = seeded("drop-recount", &[("a", None), ("b", None)]);
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    todos::set_subtree_done(&d, 2, 1).unwrap();
    d.conn
        .execute_batch(
            "CREATE TRIGGER fail_parent BEFORE UPDATE OF done ON todos
        WHEN NEW.id = 1 BEGIN SELECT RAISE(ABORT, 'recount'); END;",
        )
        .unwrap();
    let before = d.select("SELECT * FROM todos ORDER BY id", &[]).unwrap();
    let mut ui = open(cx, &db);
    let grip = bounds(&mut ui, "grip-2").center();
    drag(&mut ui, "grip-2", point(grip.x + px(30.), grip.y));
    assert_eq!(
        d.select("SELECT * FROM todos ORDER BY id", &[]).unwrap(),
        before
    );
}

#[gpui_kit::test]
fn a_group_moves_with_its_children(cx: &mut TestAppContext) {
    let db = seeded(
        "drag-group",
        &[("g", None), ("k1", Some(0)), ("k2", Some(0)), ("x", None)],
    );
    let mut ui = open(cx, &db);
    let grip = bounds(&mut ui, "grip-1").center();
    let last = bounds(&mut ui, "txt-4-false");
    drag(&mut ui, "grip-1", point(grip.x, last.bottom() + px(12.)));
    assert_eq!(order(&db, None), vec![4, 1], "묶음이 x 아래로");
    assert_eq!(order(&db, Some(1)), vec![2, 3], "하위는 그대로 따라온다");
}

#[gpui_kit::test]
fn dropping_in_place_changes_nothing(cx: &mut TestAppContext) {
    let db = seeded("drag-noop", &[("a", None), ("b", None)]);
    let mut ui = open(cx, &db);
    let grip = bounds(&mut ui, "grip-1").center();
    // 집은 줄이 빠지면 아래 줄이 그 자리로 올라온다 — 원래 가운데보다 위에서 놓아야 제자리다(지금 앱과 같다)
    drag(&mut ui, "grip-1", point(grip.x, grip.y - px(4.)));
    assert_eq!(order(&db, None), vec![1, 2]);
    assert!(get_i64(&row(&db, 2).unwrap(), "parent_id").is_none());
}

#[gpui_kit::test]
fn dragging_on_the_grid_makes_a_block_and_asks_for_its_title(cx: &mut TestAppContext) {
    let db = seeded("tt-create", &[]);
    let mut ui = open(cx, &db);
    scroll_tt_to(&mut ui, 570.);
    let grid = bounds(&mut ui, "tt-grid");
    let x = grid.center().x;
    let (y0, y1) = (tt_y(&mut ui, 605.), tt_y(&mut ui, 655.));
    drag_points(&mut ui, point(x, y0), point(x, y1), Modifiers::none());
    ui.simulate_input("Focus");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    // 누른 칸의 시작(10:00)부터 놓은 칸의 끝(11:00)까지, 15분 단위
    assert_eq!(
        blocks_of(&db),
        vec![(DATE.into(), 600, 660, "Focus".into())]
    );
}

#[gpui_kit::test]
fn dragging_a_block_moves_it_by_fifteen_minute_steps(cx: &mut TestAppContext) {
    let (db, mut ui) = with_block(cx, "tt-move");
    let from = bounds(&mut ui, "tt-block-1").center();
    let to = point(from.x, from.y + px(44.));
    drag_points(&mut ui, from, to, Modifiers::none());
    assert_eq!(
        blocks_of(&db),
        vec![(DATE.into(), 660, 720, "Meeting".into())]
    );
}

#[gpui_kit::test]
fn dragging_the_bottom_edge_stretches_it(cx: &mut TestAppContext) {
    let (db, mut ui) = with_block(cx, "tt-resize");
    let from = bounds(&mut ui, "tt-resize-1").center();
    let to = point(from.x, tt_y(&mut ui, 750.));
    drag_points(&mut ui, from, to, Modifiers::none());
    assert_eq!(
        blocks_of(&db),
        vec![(DATE.into(), 600, 750, "Meeting".into())]
    );
}

#[gpui_kit::test]
fn clicking_a_block_renames_it_and_a_click_outside_saves(cx: &mut TestAppContext) {
    let (db, mut ui) = with_block(cx, "tt-rename");
    click(&mut ui, "tt-block-1");
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("Standup");
    // Enter 가 아니라 바깥을 눌러도 저장된다(지금 앱의 blur 저장)
    click(&mut ui, "today");
    assert_eq!(blocks_of(&db)[0].3, "Standup");
}

#[gpui_kit::test]
fn deleting_a_block_asks_first(cx: &mut TestAppContext) {
    let (db, mut ui) = with_block(cx, "tt-delete");
    click(&mut ui, "tt-del-1");
    click(&mut ui, "confirm-cancel");
    assert_eq!(blocks_of(&db).len(), 1);
    click(&mut ui, "tt-del-1");
    click(&mut ui, "confirm-delete");
    assert!(blocks_of(&db).is_empty());
}

#[gpui_kit::test]
fn option_drag_on_a_block_makes_a_new_one_over_it(cx: &mut TestAppContext) {
    let (db, mut ui) = with_block(cx, "tt-alt");
    let from = point(
        bounds(&mut ui, "tt-block-1").center().x,
        tt_y(&mut ui, 620.),
    );
    let to = point(from.x, tt_y(&mut ui, 640.));
    drag_points(&mut ui, from, to, Modifiers::alt());
    ui.simulate_keystrokes("escape");
    let got = blocks_of(&db);
    assert_eq!(
        got[0],
        (DATE.into(), 600, 660, "Meeting".into()),
        "아래 블록은 그대로"
    );
    assert_eq!((got[1].1, got[1].2), (615, 645));
}

#[gpui_kit::test]
fn a_click_outside_saves_a_todo_edit(cx: &mut TestAppContext) {
    let db = seeded("edit-out", &[("old name", None)]);
    let mut ui = open(cx, &db);
    click(&mut ui, "txt-1-false");
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("new name");
    click(&mut ui, "cal-2026-11-05");
    assert_eq!(text(&row(&db, 1).unwrap(), "content"), "new name");
}

#[gpui_kit::test]
fn a_click_outside_keeps_a_half_typed_sub_item(cx: &mut TestAppContext) {
    let db = seeded("child-out", &[("parent", None)]);
    let mut ui = open(cx, &db);
    click(&mut ui, "add-1");
    ui.simulate_input("kid");
    click(&mut ui, "cal-2026-11-05");
    let kid = row(&db, 2).expect("바깥을 눌러도 적던 하위 항목은 저장된다");
    assert_eq!(get_i64(&kid, "parent_id"), Some(1));
}

fn vacation_of(db: &PathBuf) -> Option<String> {
    let db = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    amber_gpui::vacations::get_vacation(&db, DATE).unwrap()
}

#[gpui_kit::test]
fn the_vacation_picker_sets_and_clears_the_day(cx: &mut TestAppContext) {
    let db = seeded("vacation", &[]);
    let mut ui = open(cx, &db);
    still(&mut ui);
    click(&mut ui, "vac");
    click(&mut ui, "vac-menu-1");
    assert_eq!(vacation_of(&db).as_deref(), Some("half"));
    assert!(ui.debug_bounds("vac-menu").is_none(), "고르면 닫힌다");
    // 바깥을 누르면 아무것도 바꾸지 않고 닫힌다 — 레일의 빈자리(오늘 단추는 실제 날짜로 옮겨 가서 안 된다)
    click(&mut ui, "vac");
    ui.simulate_click(point(px(34.), px(600.)), Modifiers::none());
    ui.run_until_parked();
    assert!(ui.debug_bounds("vac-menu").is_none());
    assert_eq!(vacation_of(&db).as_deref(), Some("half"));
    // 잡혀 있을 때만 맨 끝에 '해제'
    click(&mut ui, "vac");
    click(&mut ui, "vac-menu-5");
    assert_eq!(vacation_of(&db), None);
}

#[gpui_kit::test]
fn the_calendar_title_drills_up_to_months_and_years(cx: &mut TestAppContext) {
    let db = seeded("cal-pick", &[]);
    let mut ui = open(cx, &db);
    click(&mut ui, "cal-title");
    assert!(ui.debug_bounds("pick-m-3").is_some(), "월 판");
    assert!(
        ui.debug_bounds("unit-day").is_none(),
        "월 판엔 일/주 단위가 없다"
    );
    click(&mut ui, "cal-title");
    // 2020 – 2029 판, 앞뒤 한 칸(2019, 2030)
    assert!(ui.debug_bounds("pick-y-2019").is_some());
    assert!(ui.debug_bounds("pick-y-2030").is_some());
    click(&mut ui, "cal-next");
    click(&mut ui, "pick-y-2031");
    click(&mut ui, "pick-m-3");
    // 2031년 3월의 일 판 — 3/1 칸이 있다
    assert!(ui.debug_bounds("cal-2031-03-01").is_some());
    assert!(ui.debug_bounds("unit-day").is_some());
}

#[gpui_kit::test]
fn dragging_the_pane_edge_resizes_the_calendar_and_remembers_it(cx: &mut TestAppContext) {
    let db = seeded("pane", &[]);
    let mut ui = open(cx, &db);
    let edge = bounds(&mut ui, "resizer-amber.todo.cal-width").center();
    // 기둥은 오른쪽에 있다 — 손잡이를 왼쪽으로 끌면 넓어진다
    drag(
        &mut ui,
        "resizer-amber.todo.cal-width",
        point(edge.x - px(100.), edge.y),
    );
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    // 기본 360 + 100. 잡은 지점을 존중하므로 손잡이 어디를 잡았든 움직인 만큼만
    assert_eq!(
        amber_gpui::prefs::get(&d, "amber.todo.cal-width").as_deref(),
        Some("460")
    );
    let edge = bounds(&mut ui, "resizer-amber.todo.cal-width").center();
    drag(
        &mut ui,
        "resizer-amber.todo.cal-width",
        point(edge.x + px(900.), edge.y),
    );
    assert_eq!(
        amber_gpui::prefs::get(&d, "amber.todo.cal-width").as_deref(),
        Some("260"),
        "최소 폭에서 멈춘다"
    );
}

#[gpui_kit::test]
fn releasing_outside_the_window_still_drops(cx: &mut TestAppContext) {
    let db = seeded("drag-outside", &[("a", None), ("b", None)]);
    let mut ui = open(cx, &db);
    let grip = bounds(&mut ui, "grip-2").center();
    let first = bounds(&mut ui, "txt-1-false");
    // 맨 앞 자리까지 끈 뒤 창 밖(왼쪽)에서 놓는다 — 슬롯은 마지막으로 고른 자리
    let from = grip;
    let mid = point(grip.x, first.top() + px(2.));
    ui.simulate_mouse_move(from, None, Modifiers::none());
    ui.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    for p in [
        point(from.x, from.y - px(5.)),
        mid,
        point(mid.x, mid.y - px(1.)),
    ] {
        ui.simulate_mouse_move(p, MouseButton::Left, Modifiers::none());
        ui.run_until_parked();
    }
    ui.simulate_mouse_up(point(px(-50.), mid.y), MouseButton::Left, Modifiers::none());
    ui.run_until_parked();
    assert_eq!(order(&db, None), vec![2, 1]);
}

/// 보관함(데이터 폴더의 vault/notes)에 노트를 깐다
fn vault_note(db: &PathBuf, rel: &str, body: &str) {
    let path = db.parent().unwrap().join("vault/notes").join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

#[gpui_kit::test]
fn the_tree_opens_folders_and_notes(cx: &mut TestAppContext) {
    let db = seeded("notes-open", &[]);
    vault_note(&db, "Eng/Parity.md", "# Parity\n\nbody\n");
    vault_note(&db, "Inbox.md", "# Inbox\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    assert!(ui.debug_bounds("tree-Inbox.md").is_some());
    assert!(
        ui.debug_bounds("tree-Eng/Parity.md").is_none(),
        "접힌 폴더의 노트는 안 보인다"
    );
    click(&mut ui, "tree-Eng");
    click(&mut ui, "tree-Eng/Parity.md");
    click(&mut ui, "note-copy");
    assert_eq!(
        ui.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        Some("# Parity\n\nbody\n"),
        "복사는 노트 전문"
    );
    // 폴더를 다시 누르면 접힌다
    click(&mut ui, "tree-Eng");
    assert!(ui.debug_bounds("tree-Eng/Parity.md").is_none());
}

#[gpui_kit::test]
fn deleting_a_note_asks_then_moves_it_to_the_trash(cx: &mut TestAppContext) {
    let db = seeded("notes-delete", &[]);
    vault_note(&db, "Inbox.md", "# Inbox\n");
    let mut ui = open_fixed(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-Inbox.md");
    click(&mut ui, "note-delete");
    click(&mut ui, "confirm-cancel");
    let dir = db.parent().unwrap();
    assert!(dir.join("vault/notes/Inbox.md").exists());
    click(&mut ui, "note-delete");
    click(&mut ui, "confirm-delete");
    assert!(!dir.join("vault/notes/Inbox.md").exists());
    assert!(
        dir.join(".trash/1/Inbox.md").exists(),
        "지우지 않고 휴지통으로"
    );
    assert!(
        ui.debug_bounds("note-copy").is_none(),
        "열려 있던 노트는 닫힌다"
    );
    assert!(ui.debug_bounds("tree-Inbox.md").is_none());
}

#[gpui_kit::test]
fn the_contents_list_jumps_to_a_heading(cx: &mut TestAppContext) {
    let db = seeded("notes-toc", &[]);
    let mut long = String::from("# Top\n\nintro\n\n");
    for i in 1..=4 {
        long.push_str(&format!("## {i}. Part\n\n"));
        long.push_str(&"line\n\n".repeat(30));
    }
    vault_note(&db, "Long.md", &long);
    vault_note(&db, "Short.md", "# Only one heading\n\nbody\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-Short.md");
    assert!(
        ui.debug_bounds("toc-0").is_none(),
        "제목이 하나면 목차가 없다"
    );
    click(&mut ui, "tree-Long.md");
    let before = bounds(&mut ui, "note-block-3").top();
    click(&mut ui, "toc-3");
    let view = bounds(&mut ui, "note-scroll").top();
    let after = bounds(&mut ui, "note-block-3").top();
    assert!(after < before, "본문이 그 절까지 굴러간다");
    assert!(
        (f32::from(after - view) - 18.).abs() < 1.,
        "그 절 제목이 판 위 18px 에 온다"
    );
}

#[gpui_kit::test]
fn the_contents_list_stops_at_the_bottom_of_the_note(cx: &mut TestAppContext) {
    let db = seeded("notes-toc-end", &[]);
    let mut long = String::from("# Top\n\nintro\n\n");
    for i in 1..=4 {
        long.push_str(&format!("## {i}. Part\n\n"));
        long.push_str(&"line\n\n".repeat(30));
    }
    vault_note(&db, "Long.md", &long);
    let mut ui = open_at(cx, &db, Clock::System, size(px(2400.), px(1000.)));
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-Long.md");
    let at = bounds(&mut ui, "note-scroll").center();
    // 휠 한 번 — 다시 그리기를 따로 부르지 않는다: 휠 뒤 첫 그림에서 목차가 튀던 버그라서
    let wheel = |ui: &mut VisualTestContext| {
        ui.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.), px(-400.))),
            ..Default::default()
        });
        ui.run_until_parked();
    };
    let toc_top = |ui: &mut VisualTestContext| {
        ui.update(|_, cx| spike().read(cx).notes.dock_geo.toc.get().top())
    };
    for _ in 0..30 {
        wheel(&mut ui);
    }
    ui.update(|window, _| window.refresh());
    ui.run_until_parked();
    let rest = toc_top(&mut ui);
    assert!(rest > px(0.), "목차가 보인다");
    // 끝에서 더 굴려도 목차는 제자리다(휠은 끝을 넘겨 더해 두고 레이아웃에서야 자른다)
    wheel(&mut ui);
    let after = toc_top(&mut ui);
    assert!((after - rest).abs() < px(1.), "{rest:?} -> {after:?}");
}

#[gpui_kit::test]
fn a_details_toggle_opens_and_closes(cx: &mut TestAppContext) {
    let db = seeded("notes-toggle", &[]);
    vault_note(
        &db,
        "T.md",
        "# T\n\n<details>\n<summary>More</summary>\n\n<details open>\n<summary>Inner</summary>\n\ndeep\n\n</details>\n\n</details>\n",
    );
    let mut ui = open(cx, &db);
    still(&mut ui);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-T.md");
    assert!(ui.debug_bounds("toggle-1").is_some(), "접힌 카드");
    assert!(
        ui.debug_bounds("toggle-1/0").is_none(),
        "접힌 카드 안은 안 그린다"
    );
    click(&mut ui, "toggle-1");
    assert!(
        ui.debug_bounds("toggle-1/0").is_some(),
        "펴면 안쪽 토글(open)도 보인다"
    );
    click(&mut ui, "toggle-1");
    assert!(ui.debug_bounds("toggle-1/0").is_none());
}

#[gpui_kit::test]
fn the_path_line_copies_the_note_path(cx: &mut TestAppContext) {
    let db = seeded("notes-crumb", &[]);
    vault_note(&db, "Eng/P.md", "# P\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-Eng");
    click(&mut ui, "tree-Eng/P.md");
    click(&mut ui, "note-crumb");
    // 데이터 폴더는 실제 경로로 풀린다(/var → /private/var)
    let want = std::fs::canonicalize(db.parent().unwrap().join("vault/notes/Eng/P.md")).unwrap();
    assert_eq!(
        ui.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        want.to_str()
    );
    ui.write_to_clipboard(gpui_kit::ClipboardItem::new_string("x".into()));
    ui.simulate_keystrokes("cmd-alt-c");
    assert_eq!(
        ui.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        want.to_str(),
        "⌥⌘C 도 같다"
    );
}

fn read_note(db: &PathBuf, rel: &str) -> String {
    std::fs::read_to_string(db.parent().unwrap().join("vault/notes").join(rel)).unwrap()
}

/// 노트 탭에서 그 노트를 열고 편집을 시작해 본문을 통째로 바꾼다
fn edit_note(ui: &mut VisualTestContext, rel: &'static str, text: &str) {
    click(ui, "app.rail.notes");
    click(ui, rel);
    click(ui, "note-edit");
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input(text);
    ui.run_until_parked();
}

#[gpui_kit::test]
fn editing_and_saving_writes_the_file(cx: &mut TestAppContext) {
    let db = seeded("notes-edit", &[]);
    vault_note(&db, "A.md", "# A\n\nold\n");
    let mut ui = open(cx, &db);
    edit_note(&mut ui, "tree-A.md", "# A\n\nnew body\n");
    assert!(ui.debug_bounds("note-preview").is_some(), "원문 | 미리보기");
    click(&mut ui, "note-save");
    assert_eq!(read_note(&db, "A.md"), "# A\n\nnew body\n");
    assert!(
        ui.debug_bounds("note-save").is_none(),
        "저장하면 읽기로 돌아간다"
    );
    // ⌘S 도 같다
    click(&mut ui, "note-edit");
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("# A\n\nby shortcut\n");
    ui.simulate_keystrokes("cmd-s");
    ui.run_until_parked();
    assert_eq!(read_note(&db, "A.md"), "# A\n\nby shortcut\n");
}

#[gpui_kit::test]
fn typing_gt_gt_space_then_title_enter_writes_a_toggle(cx: &mut TestAppContext) {
    let db = seeded("notes-toggle-key", &[]);
    vault_note(&db, "A.md", "# A\n");
    let mut ui = open(cx, &db);
    edit_note(&mut ui, "tree-A.md", "intro\n>>");
    ui.simulate_keystrokes("space");
    ui.simulate_input("제목");
    ui.simulate_keystrokes("enter");
    ui.simulate_input("본문");
    // 제목 줄이 아니면 평소 Enter(줄바꿈)
    ui.simulate_keystrokes("enter");
    ui.simulate_input("x y");
    ui.simulate_keystrokes("cmd-s");
    ui.run_until_parked();
    assert_eq!(
        read_note(&db, "A.md"),
        "intro\n<details>\n<summary>제목</summary>\n\n본문\nx y\n\n</details>"
    );
}

/// 노트 폴더(보관함 맨 위)의 `_assets/` 에 생긴 파일들
fn assets_of(db: &PathBuf) -> Vec<String> {
    let dir = db.parent().unwrap().join("vault/notes/_assets");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|r| {
            r.filter_map(|e| e.ok()?.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// 친 게 있는 모달에서 Esc 를 누른 뒤 — '입력한 내용을 버릴까요?'에서 버리고 닫는다
fn discard_typed(ui: &mut VisualTestContext) {
    ui.run_until_parked();
    assert!(
        ui.debug_bounds("dirty-keep").is_some(),
        "친 게 있으면 Esc 는 먼저 묻는다"
    );
    click(ui, "dirty-discard");
}

fn draft_of(ui: &mut VisualTestContext) -> String {
    ui.update(|_, cx| spike().read(cx).note_draft(cx).unwrap_or_default())
}

fn image_error_of(ui: &mut VisualTestContext) -> Option<String> {
    ui.update(|_, cx| {
        let n = &spike().read(cx).notes;
        n.edit.as_ref().and_then(|e| e.image_error.clone())
    })
}

#[gpui_kit::test]
fn pasting_an_image_saves_it_beside_the_note_and_links_it(cx: &mut TestAppContext) {
    let db = seeded("notes-paste-image", &[]);
    vault_note(&db, "A.md", "# A\n");
    let mut ui = open(cx, &db);
    edit_note(&mut ui, "tree-A.md", "intro");
    let image = |format, bytes: &[u8]| {
        gpui_kit::ClipboardItem::new_image(&gpui_kit::Image {
            format,
            bytes: bytes.to_vec(),
            id: 1,
        })
    };
    ui.write_to_clipboard(image(gpui_kit::ImageFormat::Png, b"PNG!"));
    ui.simulate_keystrokes("cmd-v");
    ui.run_until_parked();
    let names = assets_of(&db);
    assert_eq!(names.len(), 1, "{names:?}");
    assert!(names[0].ends_with(".png"));
    let saved = db
        .parent()
        .unwrap()
        .join("vault/notes/_assets")
        .join(&names[0]);
    assert_eq!(std::fs::read(saved).unwrap(), b"PNG!");
    assert_eq!(
        draft_of(&mut ui),
        format!("intro\n![](_assets/{})", names[0]),
        "줄 중간이면 줄을 바꿔 혼자 선다"
    );
    // 글자 붙여넣기는 입력칸이 그대로 받는다
    ui.write_to_clipboard(gpui_kit::ClipboardItem::new_string("\ntail".into()));
    ui.simulate_keystrokes("cmd-v");
    ui.run_until_parked();
    assert!(draft_of(&mut ui).ends_with(")\ntail"));
    assert_eq!(image_error_of(&mut ui), None);
    // svg 는 그림으로 들이지 않는다
    ui.write_to_clipboard(image(gpui_kit::ImageFormat::Svg, b"<svg/>"));
    ui.simulate_keystrokes("cmd-v");
    ui.run_until_parked();
    assert_eq!(assets_of(&db).len(), 1);
    assert!(draft_of(&mut ui).ends_with(")\ntail"));
    assert_eq!(
        image_error_of(&mut ui).as_deref(),
        Some("Couldn't save the image: Only PNG, JPG, GIF and WebP images can be added.")
    );
}

#[gpui_kit::test]
fn dropping_image_files_on_the_source_imports_them(cx: &mut TestAppContext) {
    let db = seeded("notes-drop-image", &[]);
    vault_note(&db, "A.md", "# A\n");
    let outside = db.parent().unwrap().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let (png, txt) = (outside.join("shot.PNG"), outside.join("memo.txt"));
    std::fs::write(&png, b"DROP").unwrap();
    std::fs::write(&txt, b"text").unwrap();
    let mut ui = open(cx, &db);
    edit_note(&mut ui, "tree-A.md", "a\n");
    let drop = |ui: &mut VisualTestContext, paths: Vec<PathBuf>| {
        let at = bounds(ui, "note-src").center();
        ui.simulate_event(gpui_kit::FileDropEvent::Entered {
            position: at,
            paths: gpui_kit::ExternalPaths(paths.into()),
        });
        ui.simulate_event(gpui_kit::FileDropEvent::Submit { position: at });
        ui.run_until_parked();
    };
    drop(&mut ui, vec![png.clone(), txt.clone()]);
    let names = assets_of(&db);
    assert_eq!(names.len(), 1, "그림만 받는다: {names:?}");
    assert!(names[0].ends_with(".png"), "{names:?}");
    assert_eq!(draft_of(&mut ui), format!("a\n![](_assets/{})", names[0]));
    // 올렸다가 놓지 않고 창 밖으로 나가면 점선 표시를 거둔다
    let at = bounds(&mut ui, "note-src").center();
    ui.simulate_event(gpui_kit::FileDropEvent::Entered {
        position: at,
        paths: gpui_kit::ExternalPaths(vec![png.clone()].into()),
    });
    let over = |ui: &mut VisualTestContext| {
        ui.update(|_, cx| {
            let n = &spike().read(cx).notes;
            n.edit.as_ref().is_some_and(|e| e.drop.is_some())
        })
    };
    assert!(over(&mut ui), "칸 위 — 점선");
    ui.simulate_event(gpui_kit::FileDropEvent::Exited);
    ui.run_until_parked();
    assert!(!over(&mut ui), "밖으로 나갔다");
    assert_eq!(assets_of(&db).len(), 1, "놓지 않았으니 그대로");
    drop(&mut ui, vec![txt]);
    assert_eq!(
        image_error_of(&mut ui).as_deref(),
        Some("Only PNG, JPG, GIF and WebP images can be added.")
    );
}

/// (원문 결과, 지금 번호, 원문 쪽인가)
fn src_find_of(ui: &mut VisualTestContext) -> Option<(Vec<std::ops::Range<usize>>, usize, bool)> {
    ui.update(|_, cx| {
        let n = &spike().read(cx).notes;
        n.page_find
            .as_ref()
            .map(|f| (f.src.clone(), f.idx, f.in_src))
    })
}

#[gpui_kit::test]
fn find_while_editing_searches_the_source_and_leaves_the_caret_there(cx: &mut TestAppContext) {
    let db = seeded("notes-find-src", &[]);
    vault_note(&db, "A.md", "# A\n\nalpha beta\n");
    let mut ui = open(cx, &db);
    // 읽기에서 연 찾기는 편집으로 들어가면 원문에서 다시 찾는다
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-A.md");
    click(&mut ui, "note-scroll");
    ui.simulate_keystrokes("cmd-f");
    ui.simulate_input("alpha");
    ui.run_until_parked();
    assert_eq!(src_find_of(&mut ui).map(|f| f.2), Some(false));
    click(&mut ui, "note-edit");
    assert_eq!(
        src_find_of(&mut ui),
        Some((vec![5..10], 0, true)),
        "원문 바이트 자리"
    );
    click(&mut ui, "page-find-close");
    // 편집 중에 연다 — 마크다운 기호까지 원문 그대로, 대소문자 무시
    click(&mut ui, "note-src");
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("alpha *Alpha*\n`x alpha`");
    ui.simulate_keystrokes("cmd-f");
    ui.simulate_input("ALPHA");
    ui.run_until_parked();
    assert_eq!(
        src_find_of(&mut ui),
        Some((vec![0..5, 7..12, 17..22], 0, true))
    );
    ui.simulate_keystrokes("enter");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    assert_eq!(src_find_of(&mut ui).map(|f| f.1), Some(2));
    ui.simulate_keystrokes("shift-enter");
    ui.run_until_parked();
    assert_eq!(src_find_of(&mut ui).map(|f| f.1), Some(1));
    let focused = |ui: &mut VisualTestContext| {
        ui.update(|_, cx| {
            let n = &spike().read(cx).notes;
            n.edit.as_ref().is_some_and(|e| e.focused)
        })
    };
    assert!(
        !focused(&mut ui),
        "찾기 줄에 손이 있으면 원문 칸 테두리는 보통"
    );
    // 찾기 줄에서 Esc — 찾던 자리에 커서를 두고 원문 칸으로 돌아간다
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(src_find_of(&mut ui).is_none());
    let sel = ui.update(|_, cx| {
        let n = &spike().read(cx).notes;
        n.edit.as_ref().map(|e| e.state.read(cx).selected_range())
    });
    assert_eq!(sel, Some(7..12));
    assert!(focused(&mut ui), "돌아오면 진한 테두리(.textarea:focus)");
    // 원문을 고치면 다시 찾는다(처음부터)
    ui.simulate_keystrokes("cmd-f");
    ui.simulate_input("alpha");
    ui.run_until_parked();
    ui.update(|window, cx| {
        let n = &spike().read(cx).notes;
        let state = n.edit.as_ref().unwrap().state.clone();
        state.update(cx, |s, cx| s.set_value("alpha", window, cx));
    });
    ui.update(|window, cx| {
        let n = &spike().read(cx).notes;
        let state = n.edit.as_ref().unwrap().state.clone();
        state.update(cx, |s, cx| {
            s.set_selected_range(5..5, cx);
            s.insert(" alpha", window, cx)
        });
    });
    ui.run_until_parked();
    assert_eq!(src_find_of(&mut ui), Some((vec![0..5, 6..11], 0, true)));
}

/// 찾기 결과(굴릴 자리)와 직접 그리는 블록에 넘긴 칠 — (조각 번호, 범위)
fn custom_find_of(
    ui: &mut VisualTestContext,
) -> (
    Vec<std::ops::Range<usize>>,
    Vec<(usize, std::ops::Range<usize>)>,
) {
    ui.update(|_, cx| {
        let hits = spike()
            .read(cx)
            .notes
            .page_find
            .as_ref()
            .map(|f| f.hits.iter().map(|(_, r)| r.clone()).collect())
            .unwrap_or_default();
        let marks = cx
            .global::<crate::markdown::CustomFind>()
            .0
            .iter()
            .flat_map(|b| b.marks.iter().map(|(p, r, _)| (*p, r.clone())))
            .collect();
        (hits, marks)
    })
}

#[gpui_kit::test]
fn find_reaches_inside_callouts_and_code_windows(cx: &mut TestAppContext) {
    let db = seeded("page-find-custom", &[]);
    vault_note(
        &db,
        "T.md",
        "# T\n\nfoo one\n\n> [!NOTE]\n> foo in alert\n\n```rust\nlet foo = 1;\n```\n\nfoo after\n",
    );
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-T.md");
    click(&mut ui, "note-scroll");
    ui.simulate_keystrokes("cmd-f");
    ui.simulate_input("foo");
    ui.run_until_parked();
    let (hits, marks) = custom_find_of(&mut ui);
    assert_eq!(hits.len(), 4, "본문, 알림 본문, 코드, 본문: {hits:?}");
    assert!(
        hits.windows(2).all(|w| w[0].start <= w[1].start),
        "화면 순서: {hits:?}"
    );
    assert_eq!(marks, vec![(1, 4..7)], "코드 본문의 칠");
    // 알림 라벨과 코드 창의 언어 이름도 그려진 글이다
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("note");
    ui.run_until_parked();
    assert_eq!(custom_find_of(&mut ui).1, vec![(0, 0..4)], "알림 라벨");
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("rust");
    ui.run_until_parked();
    assert_eq!(custom_find_of(&mut ui).1, vec![(0, 0..4)], "언어 이름");
    // 닫으면 걷는다
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert_eq!(custom_find_of(&mut ui), (vec![], vec![]));
}

#[gpui_kit::test]
fn switching_notes_with_unsaved_changes_asks_first(cx: &mut TestAppContext) {
    let db = seeded("notes-unsaved", &[]);
    vault_note(&db, "A.md", "# A\n");
    vault_note(&db, "B.md", "# B\n");
    let mut ui = open(cx, &db);
    edit_note(&mut ui, "tree-A.md", "# A changed\n");
    click(&mut ui, "tree-B.md");
    click(&mut ui, "unsaved-keep");
    assert!(ui.debug_bounds("note-save").is_some(), "계속 편집");
    click(&mut ui, "tree-B.md");
    click(&mut ui, "unsaved-discard");
    assert!(ui.debug_bounds("note-save").is_none());
    assert_eq!(read_note(&db, "A.md"), "# A\n", "버린 초안은 쓰지 않는다");
    click(&mut ui, "note-copy");
    assert_eq!(
        ui.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        Some("# B\n"),
        "B 가 열렸다"
    );
}

#[gpui_kit::test]
fn saving_over_a_newer_disk_file_asks_first(cx: &mut TestAppContext) {
    let db = seeded("notes-conflict", &[]);
    vault_note(&db, "A.md", "# A\n");
    let mut ui = open(cx, &db);
    edit_note(&mut ui, "tree-A.md", "# mine\n");
    // 밖(다른 편집기)에서 먼저 고쳤다
    std::thread::sleep(std::time::Duration::from_millis(20));
    vault_note(&db, "A.md", "# theirs\n");
    click(&mut ui, "note-save");
    assert!(
        ui.debug_bounds("conflict-overwrite").is_some(),
        "조용히 덮지 않는다"
    );
    assert_eq!(read_note(&db, "A.md"), "# theirs\n");
    click(&mut ui, "conflict-overwrite");
    assert_eq!(read_note(&db, "A.md"), "# mine\n");
}

fn vault_has(db: &PathBuf, rel: &str) -> bool {
    db.parent().unwrap().join("vault/notes").join(rel).exists()
}

#[gpui_kit::test]
fn a_new_note_path_creates_folders_and_opens_for_editing(cx: &mut TestAppContext) {
    let db = seeded("notes-new", &[]);
    vault_note(&db, "Inbox.md", "# Inbox\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "notes-new-note");
    ui.simulate_input("CS/네트워크");
    click(&mut ui, "name-submit");
    assert_eq!(
        read_note(&db, "CS/네트워크.md"),
        "# 네트워크\n\n",
        "중간 폴더까지, 제목 틀"
    );
    assert!(
        ui.debug_bounds("tree-CS/네트워크.md").is_some(),
        "만든 자리까지 펼친다"
    );
    assert!(ui.debug_bounds("note-save").is_some(), "바로 편집");
}

#[gpui_kit::test]
fn bad_names_and_duplicates_stay_in_the_modal(cx: &mut TestAppContext) {
    let db = seeded("notes-badname", &[]);
    vault_note(&db, "A.md", "# A\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "notes-new-note");
    ui.simulate_input("a:b");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    assert!(
        ui.debug_bounds("name-submit").is_some(),
        "금지 글자면 닫히지 않는다"
    );
    assert!(!vault_has(&db, "a:b.md"));
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("A");
    click(&mut ui, "name-submit");
    assert!(
        ui.debug_bounds("name-submit").is_some(),
        "같은 이름이면 닫히지 않는다"
    );
    click(&mut ui, "name-cancel");
    assert!(ui.debug_bounds("name-submit").is_none());
}

#[gpui_kit::test]
fn a_new_folder_goes_where_the_location_says(cx: &mut TestAppContext) {
    let db = seeded("notes-newfolder", &[]);
    vault_note(&db, "CS/a.md", "# a\n");
    let mut ui = open(cx, &db);
    still(&mut ui);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "notes-new-folder");
    click(&mut ui, "name-dir");
    // 0 = 루트, 1 = /CS
    click(&mut ui, "name-dir-menu-1");
    ui.simulate_input("Sub");
    click(&mut ui, "name-submit");
    assert!(db.parent().unwrap().join("vault/notes/CS/Sub").is_dir());
    assert!(ui.debug_bounds("tree-CS/Sub").is_some(), "펼쳐서 보여 준다");
}

#[gpui_kit::test]
fn opened_notes_stack_up_as_tabs(cx: &mut TestAppContext) {
    let db = seeded("notes-tabs", &[]);
    for n in ["A", "B", "C"] {
        vault_note(&db, &format!("{n}.md"), &format!("# {n}\n"));
    }
    let mut ui = open(cx, &db);
    let sel =
        |ui: &mut VisualTestContext| ui.update(|_, cx| spike().read(cx).notes.selected.clone());
    let tabs = |ui: &mut VisualTestContext| ui.update(|_, cx| spike().read(cx).notes.tabs.clone());
    click(&mut ui, "app.rail.notes");
    for row in ["tree-A.md", "tree-B.md", "tree-C.md"] {
        click(&mut ui, row);
    }
    assert_eq!(tabs(&mut ui), ["A.md", "B.md", "C.md"], "연 차례로 쌓인다");
    click(&mut ui, "note-tabs-0");
    assert_eq!(sel(&mut ui).as_deref(), Some("A.md"));
    click(&mut ui, "tree-B.md");
    assert_eq!(tabs(&mut ui).len(), 3, "연 것을 다시 열면 그 탭으로");
    // 지금 탭을 닫으면 오른쪽 탭
    click(&mut ui, "note-tabs-x-1");
    assert_eq!(sel(&mut ui).as_deref(), Some("C.md"));
    assert_eq!(tabs(&mut ui), ["A.md", "C.md"]);
    // 고치던 게 있으면 닫기 전에 묻고, 그동안 탭은 남는다
    click(&mut ui, "note-edit");
    ui.simulate_input("more");
    ui.run_until_parked();
    click(&mut ui, "note-tabs-x-1");
    assert!(ui.update(|_, cx| spike().read(cx).notes.prompt.is_some()));
    assert_eq!(tabs(&mut ui), ["A.md", "C.md"]);
    assert_eq!(sel(&mut ui).as_deref(), Some("C.md"));
    ui.update(|_, cx| {
        spike().update(cx, |s, _| {
            s.notes.prompt = None;
            s.notes.edit = None;
        })
    });
    // 이름을 바꾸면 탭이 따라가고, 밖에서 지운 파일의 탭은 다시 읽을 때 걷힌다
    click(&mut ui, "row-rename-A.md");
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("Z");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    assert_eq!(tabs(&mut ui), ["Z.md", "C.md"]);
    std::fs::remove_file(db.parent().unwrap().join("vault/notes/Z.md")).unwrap();
    click(&mut ui, "app.rail.erd");
    click(&mut ui, "app.rail.notes");
    assert_eq!(tabs(&mut ui), ["C.md"]);
    // 마지막 탭을 닫으면 빈 안내
    click(&mut ui, "note-tabs-x-0");
    assert_eq!(sel(&mut ui), None);
    assert!(ui.debug_bounds("note-tabs").is_none());
}

// 탭을 끌어 다른 탭 위에 놓으면 그 자리로 옮긴다(여는 탭은 그대로)
#[gpui_kit::test]
fn dragging_a_tab_reorders_the_strip(cx: &mut TestAppContext) {
    let db = seeded("tabs-drag", &[]);
    for n in ["A", "B", "C"] {
        vault_note(&db, &format!("{n}.md"), &format!("# {n}\n"));
    }
    let mut ui = open(cx, &db);
    still(&mut ui);
    let state = |ui: &mut VisualTestContext| {
        ui.update(|_, cx| {
            let s = spike().read(cx);
            (s.notes.tabs.clone(), s.notes.selected.clone())
        })
    };
    click(&mut ui, "app.rail.notes");
    for row in ["tree-A.md", "tree-B.md", "tree-C.md"] {
        click(&mut ui, row);
    }
    let last = bounds(&mut ui, "note-tabs-2").center();
    drag(&mut ui, "note-tabs-0", last);
    assert_eq!(
        state(&mut ui),
        (
            vec!["B.md".to_string(), "C.md".into(), "A.md".into()],
            Some("C.md".into())
        ),
        "끌어 놓은 자리로, 고른 탭은 그대로"
    );
    let first = bounds(&mut ui, "note-tabs-0").center();
    drag(&mut ui, "note-tabs-2", first);
    assert_eq!(state(&mut ui).0, ["A.md", "B.md", "C.md"]);
}

#[gpui_kit::test]
fn opened_diagrams_stack_up_as_tabs(cx: &mut TestAppContext) {
    let db = seeded("dgm-tabs", &[]);
    vault_diagram(&db, "x.mmd", "graph TD\n  A-->B\n");
    vault_diagram(&db, "y.mmd", "graph TD\n  C-->D\n");
    let mut ui = open(cx, &db);
    let sel =
        |ui: &mut VisualTestContext| ui.update(|_, cx| spike().read(cx).diagrams.selected.clone());
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-x.mmd");
    click(&mut ui, "dtree-y.mmd");
    click(&mut ui, "dgm-tabs-0");
    assert_eq!(sel(&mut ui).as_deref(), Some("x.mmd"));
    click(&mut ui, "dgm-tabs-x-0");
    assert_eq!(sel(&mut ui).as_deref(), Some("y.mmd"), "닫으면 남은 탭으로");
}

#[gpui_kit::test]
fn renaming_from_the_row_keeps_the_open_note(cx: &mut TestAppContext) {
    let db = seeded("notes-rename", &[]);
    vault_note(&db, "A.md", "# A\n\nbody\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-A.md");
    click(&mut ui, "row-rename-A.md");
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("B");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    assert!(!vault_has(&db, "A.md") && vault_has(&db, "B.md"));
    assert!(ui.debug_bounds("tree-B.md").is_some());
    // 제목을 눌러도 같은 모달
    click(&mut ui, "note-title");
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("C");
    click(&mut ui, "name-submit");
    assert!(vault_has(&db, "C.md"));
    click(&mut ui, "note-copy");
    assert_eq!(
        ui.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        Some("# A\n\nbody\n"),
        "열린 노트가 새 이름을 따라간다"
    );
}

#[gpui_kit::test]
fn a_note_move_keeps_the_new_path_when_either_sidecar_is_blocked(cx: &mut TestAppContext) {
    for (blocked, other) in [("comments", "concepts"), ("concepts", "comments")] {
        let db = seeded(&format!("sidecar-{blocked}"), &[]);
        vault_note(&db, "A.md", "# A");
        vault_note(&db, "CS/x.md", "# x");
        vault_note(&db, "A.comments.json", "[]");
        vault_note(&db, "A.concepts.json", "[]");
        let notes = db.parent().unwrap().join("vault/notes");
        let file = format!("A.{blocked}.json");
        std::fs::create_dir(notes.join("CS").join(&file)).unwrap();
        let mut ui = open(cx, &db);
        click(&mut ui, "app.rail.notes");
        click(&mut ui, "tree-A.md");
        let to = bounds(&mut ui, "tree-CS").center();
        drag(&mut ui, "tree-A.md", to);
        assert!(vault_has(&db, "CS/A.md") && !vault_has(&db, "A.md"));
        assert!(vault_has(&db, &file));
        assert!(vault_has(&db, &format!("CS/A.{other}.json")));
        assert!(ui.debug_bounds("note-move-warning").is_some());
        ui.update(|_, cx| {
            let n = &spike().read(cx).notes;
            assert_eq!(n.selected.as_deref(), Some("CS/A.md"));
            assert!(n.tabs.iter().any(|t| t == "CS/A.md"));
            assert!(n.asset_base.as_deref().unwrap().ends_with("/CS"));
            assert!(n.read_error.is_none());
            assert!(n.move_warning.as_ref().unwrap().contains(&file));
        });
    }
}

#[gpui_kit::test]
fn deleting_a_note_detaches_its_pending_answer(cx: &mut TestAppContext) {
    let db = seeded("delete-question", &[]);
    vault_note(&db, "A.md", "# A");
    let mut ui = open_fixed(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-A.md");
    ui.update(|_, cx| {
        spike().update(cx, |s, _| {
            let pop = crate::note_comments::Pop::Ask {
                anchor: "A".into(),
                occurrence: 0,
            };
            s.notes.cmts.asking = Some(("A".into(), 0, pop));
            s.notes.cmts.pending_q = Some(("id".into(), "why?".into()));
            s.notes.question_paths.insert("first".into(), "A.md".into());
            s.delete_note("A.md").unwrap();
            assert!(s.notes.cmts.asking.is_none() && s.notes.cmts.pending_q.is_none());
            assert!(s.finish_question("first").is_none());
        })
    });
    assert!(!vault_has(&db, "A.md") && !vault_has(&db, "A.comments.json"));
}

#[gpui_kit::test]
fn a_note_cannot_take_over_another_notes_comments(_cx: &mut TestAppContext) {
    let db = seeded("orphan-comments", &[]);
    vault_note(&db, "A.md", "# A");
    vault_note(&db, "CS/A.comments.json", "[]");
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    assert!(amber_gpui::vault::move_note_entry(&d, "A.md", "CS").is_err());
    assert!(vault_has(&db, "A.md") && !vault_has(&db, "CS/A.md"));
    assert!(vault_has(&db, "CS/A.comments.json"));
}

#[gpui_kit::test]
fn dragging_a_note_onto_a_folder_moves_it(cx: &mut TestAppContext) {
    let db = seeded("tree-dnd", &[]);
    vault_note(&db, "A.md", "# A\n");
    vault_note(&db, "CS/x.md", "# x\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    let to = bounds(&mut ui, "tree-CS").center();
    drag(&mut ui, "tree-A.md", to);
    assert!(!vault_has(&db, "A.md") && vault_has(&db, "CS/A.md"));
    assert!(
        ui.debug_bounds("tree-CS/A.md").is_some(),
        "옮겨 간 자리를 펼친다"
    );
}

#[gpui_kit::test]
fn the_tree_margin_is_the_root_and_a_folder_cannot_go_inside_itself(cx: &mut TestAppContext) {
    let db = seeded("tree-dnd-root", &[]);
    vault_note(&db, "CS/x.md", "# x\n");
    vault_note(&db, "CS/Sub/y.md", "# y\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-CS");
    // 폴더를 자기 안의 파일 위로 = 자기 자신 — 옮기지 않는다
    let inside = bounds(&mut ui, "tree-CS/x.md").center();
    drag(&mut ui, "tree-CS", inside);
    assert!(vault_has(&db, "CS/x.md"));
    // 트리 아래 여백 = 루트
    let tree = bounds(&mut ui, "notes-tree");
    let x = tree.center().x;
    drag(&mut ui, "tree-CS/x.md", point(x, tree.bottom() - px(12.)));
    assert!(vault_has(&db, "x.md") && !vault_has(&db, "CS/x.md"));
}

#[gpui_kit::test]
fn the_root_picker_switches_workspace_folders(cx: &mut TestAppContext) {
    let db = seeded("notes-root", &[]);
    vault_note(&db, "Inbox.md", "# Inbox\n");
    // 전에 열었던 작업 폴더(최근 목록에 있다)
    let ws = db.parent().unwrap().join("work-folder");
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(ws.join("Ext.md"), "# Ext\n").unwrap();
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        let recents = serde_json::to_string(&[ws.to_str().unwrap()]).unwrap();
        amber_gpui::prefs::set(&d, "amber.recent-roots.notes", &recents);
    }
    let mut ui = open(cx, &db);
    still(&mut ui);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-Inbox.md");
    click(&mut ui, "note-edit");
    ui.simulate_input("dirty ");
    ui.run_until_parked();
    // 기본 보관함이면 판에 [최근 폴더, 폴더 열기]
    click(&mut ui, "root-picker");
    click(&mut ui, "root-menu-0");
    assert!(
        ui.debug_bounds("unsaved-discard").is_some(),
        "고치던 초안이 있으면 먼저 묻는다"
    );
    click(&mut ui, "unsaved-discard");
    assert!(ui.debug_bounds("tree-Ext.md").is_some(), "고른 폴더의 트리");
    assert!(ui.debug_bounds("tree-Inbox.md").is_none());
    // 다른 폴더면 맨 위에 기본 보관함
    click(&mut ui, "root-picker");
    click(&mut ui, "root-menu-0");
    assert!(
        ui.debug_bounds("tree-Inbox.md").is_some(),
        "기본 보관함으로 돌아왔다"
    );
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    assert_eq!(
        amber_gpui::prefs::get(&d, "amber.root.notes").as_deref(),
        Some("")
    );
}

#[gpui_kit::test]
fn tree_find_reaches_into_collapsed_folders(cx: &mut TestAppContext) {
    let db = seeded("tree-find", &[]);
    vault_note(&db, "CS/Network/TCP 혼잡 제어.md", "# TCP\n\nbody\n");
    vault_note(&db, "CS/tcp-handshake.md", "# hs\n");
    vault_note(&db, "Inbox.md", "# Inbox\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    // 트리 판을 누르면 그 뒤의 ⌘F 가 트리 찾기로 온다
    click(&mut ui, "tree-Inbox.md");
    ui.simulate_keystrokes("cmd-f");
    ui.simulate_input("tcp");
    ui.run_until_parked();
    assert!(
        ui.debug_bounds("tree-CS/Network/TCP 혼잡 제어.md")
            .is_some(),
        "접힌 폴더 안까지 찾아 조상을 펼친다"
    );
    assert!(
        ui.debug_bounds("tree-Inbox.md").is_none(),
        "안 맞는 것은 숨긴다"
    );
    // 전위 순서: CS/Network/TCP… 다음 CS/tcp-handshake
    ui.simulate_keystrokes("down");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    click(&mut ui, "note-copy");
    assert_eq!(
        ui.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        Some("# hs\n"),
        "두 번째 결과를 열었다"
    );
    assert!(
        ui.debug_bounds("tree-find-count").is_none(),
        "파일을 열면 찾기를 닫는다"
    );
    assert!(ui.debug_bounds("tree-Inbox.md").is_some());
    // 맞는 게 없으면 안내
    click(&mut ui, "notes-find");
    ui.simulate_input("zzz");
    ui.run_until_parked();
    assert!(ui.debug_bounds("tree-Inbox.md").is_none());
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(
        ui.debug_bounds("tree-Inbox.md").is_some(),
        "Esc 로 닫으면 원래 트리"
    );
}

#[gpui_kit::test]
fn command_f_in_the_note_finds_rendered_text(cx: &mut TestAppContext) {
    let db = seeded("page-find", &[]);
    vault_note(
        &db,
        "T.md",
        "# Title\n\nfoo **bar** foo\n\n## 2. Next\n\nFOO end\n",
    );
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-T.md");
    // 트리를 누른 뒤 본문을 누르면 ⌘F 는 노트 안 찾기
    click(&mut ui, "note-scroll");
    ui.simulate_keystrokes("cmd-f");
    ui.simulate_input("foo");
    ui.run_until_parked();
    assert!(ui.debug_bounds("page-find-count").is_some());
    assert!(
        ui.debug_bounds("tree-find-count").is_none(),
        "트리 찾기가 아니다"
    );
    let hits = |ui: &mut VisualTestContext| {
        ui.update(|_, cx| {
            let n = &spike().read(cx).notes;
            let f = n.page_find.as_ref().unwrap();
            (f.hits.len(), f.idx)
        })
    };
    assert_eq!(hits(&mut ui), (3, 0), "대소문자 무시, 덩어리를 넘어");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    assert_eq!(hits(&mut ui), (3, 1));
    ui.simulate_keystrokes("shift-enter");
    ui.simulate_keystrokes("shift-enter");
    ui.run_until_parked();
    assert_eq!(hits(&mut ui), (3, 2), "앞으로 돌면 끝으로");
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(ui.debug_bounds("page-find-count").is_none());
}

/// 바깥(다른 편집기)이 고친 것을 감시가 받을 때까지 — FSEvents 는 실제 시간으로 온다
fn let_watch_fire(ui: &mut VisualTestContext) {
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        ui.executor()
            .advance_clock(std::time::Duration::from_millis(300));
        ui.run_until_parked();
    }
}

fn copied_text(ui: &mut VisualTestContext) -> Option<String> {
    click(ui, "note-copy");
    ui.read_from_clipboard().and_then(|c| c.text())
}

#[gpui_kit::test]
fn an_outside_edit_reloads_the_open_note(cx: &mut TestAppContext) {
    let db = seeded("watch-read", &[]);
    vault_note(&db, "A.md", "# A\n\nold\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-A.md");
    ui.run_until_parked();
    std::thread::sleep(std::time::Duration::from_millis(300));
    vault_note(&db, "A.md", "# A\n\nfrom vim\n");
    vault_note(&db, "B.md", "# B\n");
    let_watch_fire(&mut ui);
    assert_eq!(
        copied_text(&mut ui).as_deref(),
        Some("# A\n\nfrom vim\n"),
        "읽던 노트가 바뀐다"
    );
    assert!(ui.debug_bounds("tree-B.md").is_some(), "트리도 다시 읽는다");
}

#[gpui_kit::test]
fn an_outside_edit_during_unsaved_edits_asks_first(cx: &mut TestAppContext) {
    let db = seeded("watch-edit", &[]);
    vault_note(&db, "A.md", "# A\n");
    let mut ui = open(cx, &db);
    edit_note(&mut ui, "tree-A.md", "# mine\n");
    vault_note(&db, "A.md", "# theirs\n");
    // 창으로 돌아온 것처럼 맞춘다
    ui.update(|_, cx| {
        spike().update(cx, |s, cx| {
            s.sync_from_disk(cx);
            cx.notify();
        })
    });
    ui.run_until_parked();
    assert!(
        ui.debug_bounds("disk-load").is_some(),
        "초안을 덮지 않고 묻는다"
    );
    click(&mut ui, "disk-load");
    ui.update(|_, cx| {
        let d = spike().read(cx).note_draft(cx);
        assert_eq!(
            d.as_deref(),
            Some("# theirs\n"),
            "새 내용으로 편집을 이어 간다"
        );
    });
    assert!(ui.debug_bounds("note-save").is_some());
}

/// 사이드카(<이름>.comments.json)를 노트 옆에 깐다
fn vault_sidecar(db: &PathBuf, rel: &str, json: &str) {
    let note = db.parent().unwrap().join("vault/notes").join(rel);
    let path = note.with_file_name(format!(
        "{}.comments.json",
        note.file_stem().unwrap().to_str().unwrap()
    ));
    std::fs::write(path, json).unwrap();
}

fn sidecar_ids(db: &PathBuf, rel: &str) -> Vec<String> {
    let note = db.parent().unwrap().join("vault/notes").join(rel);
    let path = note.with_file_name(format!(
        "{}.comments.json",
        note.file_stem().unwrap().to_str().unwrap()
    ));
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let d: serde_json::Value = serde_json::from_str(&text).unwrap();
    d["comments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap().to_string())
        .collect()
}

#[gpui_kit::test]
fn the_question_panel_docks_between_the_body_and_the_toc(cx: &mut TestAppContext) {
    let db = seeded("cmt-dock", &[]);
    vault_note(
        &db,
        "Q.md",
        "# Q\n\nalpha beta\n\n## 1. One\n\ntext\n\n## 2. Two\n\nmore\n",
    );
    vault_sidecar(
        &db,
        "Q.md",
        r#"{"version":1,"comments":[{"id":"c1","anchor":"alpha","occurrence":0,"question":"q","answer":"a","createdAt":1}]}"#,
    );
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-Q.md");
    // 좁으면(본문과 목차 사이가 260 미만) 오른쪽 위 폴백
    let card = |ui: &mut VisualTestContext| ui.update(|_, cx| spike().read(cx).scroll.bounds());
    let narrow = bounds(&mut ui, "cmt-trigger");
    assert!(
        (card(&mut ui).right() - narrow.right() - px(16.)).abs() < px(1.),
        "폴백은 판 오른쪽 16"
    );
    // 넓은 창 — 본문 오른쪽 끝 + 24 에, 폭은 여백만큼(최대 380)
    let mut ui = open_at(cx, &db, Clock::System, size(px(2400.), px(1000.)));
    still(&mut ui);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-Q.md");
    let (col, toc) = ui.update(|_, cx| {
        let g = &spike().read(cx).notes.dock_geo;
        (g.col.get(), g.toc.get())
    });
    assert!(toc.size.width > px(0.), "목차가 보인다");
    let trig = bounds(&mut ui, "cmt-trigger");
    assert!(
        (trig.left() - (col.right() + px(24.))).abs() < px(1.),
        "{trig:?} {col:?}"
    );
    click(&mut ui, "cmt-trigger");
    let pop = bounds(&mut ui, "cmt-pop");
    assert!((pop.left() - (col.right() + px(24.))).abs() < px(1.));
    let avail = toc.left() - px(24.) - (col.right() + px(24.));
    assert!(
        (pop.size.width - avail.min(px(380.))).abs() < px(1.),
        "{pop:?}"
    );
}

#[gpui_kit::test]
fn note_questions_list_in_text_order_and_open_threads(cx: &mut TestAppContext) {
    let db = seeded("cmt-list", &[]);
    vault_note(&db, "Q.md", "# Q\n\nalpha beta gamma\n\nbeta again\n");
    vault_sidecar(
        &db,
        "Q.md",
        r#"{"version":1,"comments":[
  {"id":"c1","anchor":"beta","occurrence":1,"question":"second beta?","answer":"yes","createdAt":3},
  {"id":"c2","anchor":"not in the text","occurrence":0,"question":"lost?","answer":"gone","createdAt":1},
  {"id":"c3","anchor":"alpha","occurrence":0,"question":"why alpha?","answer":"**first**","createdAt":2,
   "followUps":[{"question":"more?","answer":"more","createdAt":4}]}
]}"#,
    );
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-Q.md");
    ui.update(|_, cx| {
        let c = &spike().read(cx).notes.cmts;
        assert_eq!(c.list.len(), 3);
        assert!(c.at.contains_key("c1") && c.at.contains_key("c3"));
        assert!(!c.at.contains_key("c2"), "본문에 없는 앵커");
        // 두 번째 beta = 'beta again' 의 것(앞 덩어리의 beta 보다 뒤)
        assert!(c.at["c1"].2 > c.at["c3"].2);
    });
    ui.update(|_, cx| {
        // 형광펜 범위가 그 덩어리의 그려진 글자에서 'beta again' 의 beta 를 가리킨다
        let s = spike().read(cx);
        let (bi, r, _) = s.notes.cmts.at["c1"].clone();
        let state = crate::notes_view::text_states(&s.notes.blocks)[bi].clone();
        let text = state.read(cx).rendered_text();
        assert_eq!(&text.as_str()[r.clone()], "beta");
        assert!(text.as_str()[r.start..].starts_with("beta again"));
    });
    click(&mut ui, "cmt-trigger");
    // 본문 등장 순서: alpha(c3), beta again(c1), 사라진 것(c2)은 끝
    let y = |ui: &mut VisualTestContext, n: &'static str| bounds(ui, n).origin.y;
    let (y3, y1, y2) = (
        y(&mut ui, "cmt-open-c3"),
        y(&mut ui, "cmt-open-c1"),
        y(&mut ui, "cmt-open-c2"),
    );
    assert!(y3 < y1 && y1 < y2, "{y3:?} {y1:?} {y2:?}");
    click(&mut ui, "cmt-open-c3");
    assert!(ui.debug_bounds("cmt-thread").is_some());
    assert!(ui.debug_bounds("cmt-back").is_some(), "목록에서 왔다");
    ui.update(|_, cx| {
        let c = &spike().read(cx).notes.cmts;
        assert_eq!(
            c.pop,
            Some(crate::note_comments::Pop::View {
                id: "c3".into(),
                from_list: true
            })
        );
        assert!(c.input.is_some(), "이어 묻기 입력칸");
    });
    click(&mut ui, "cmt-back");
    assert!(ui.debug_bounds("cmt-open-c1").is_some(), "다시 목록");
    // 스레드에서 지운다 — 확인 뒤 사이드카에서 빠진다
    click(&mut ui, "cmt-open-c1");
    click(&mut ui, "cmt-delete");
    assert_eq!(sidecar_ids(&db, "Q.md").len(), 3, "확인 전엔 그대로");
    click(&mut ui, "confirm-delete");
    assert_eq!(sidecar_ids(&db, "Q.md"), vec!["c2", "c3"]);
    assert!(
        ui.debug_bounds("cmt-thread").is_none(),
        "지운 스레드는 닫힌다"
    );
    assert!(ui.debug_bounds("cmt-trigger").is_some());
}

/// 가짜 claude — 받은 입력을 옆 파일에 남기고 정해진 답을 봉투로 낸다
fn fake_claude(dir: &std::path::Path, answer: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("fake-claude");
    let log = dir.join("fake-claude.in");
    std::fs::write(
        &bin,
        format!(
            "#!/bin/sh\ncat >> '{}'\nprintf '%s' '{{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":\"{answer}\",\"session_id\":\"s\"}}'\n",
            log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

/// AI 는 진짜 스레드(tokio)에서 돈다 — 답이 올 때까지 실제 시간을 기다린다(다른 시험이 함께 돌면 느려져 10초까지)
fn wait_answer(ui: &mut VisualTestContext) {
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        ui.executor()
            .advance_clock(std::time::Duration::from_millis(100));
        ui.run_until_parked();
        if ui.update(|_, cx| spike().read(cx).notes.cmts.asking.is_none()) {
            return;
        }
    }
    panic!("답이 오지 않았다");
}

#[gpui_kit::test]
fn dragging_over_text_asks_ai_and_keeps_the_thread(cx: &mut TestAppContext) {
    let db = seeded("cmt-ask", &[]);
    vault_note(
        &db,
        "A.md",
        "# A\n\nThe quick brown fox jumps over the lazy dog\n",
    );
    let dir = db.parent().unwrap().to_path_buf();
    let bin = fake_claude(&dir, "Because it is quick.");
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        amber_gpui::ai_config::connect_provider(&d, "claude", bin.to_str().unwrap(), None).unwrap();
    }
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-A.md");
    // 첫 덩어리(제목 + 문단)의 문단 줄을 왼쪽에서 가운데까지 끈다
    let b = bounds(&mut ui, "note-block-0");
    let y = b.origin.y + b.size.height - px(14.);
    let from = point(b.origin.x + px(2.), y);
    let to = point(b.origin.x + px(120.), y);
    drag_points(&mut ui, from, to, Modifiers::none());
    let sel = ui.update(|_, cx| spike().read(cx).notes.cmts.sel.clone());
    let sel = sel.expect("선택하면 [질문] 버튼");
    assert!(
        "The quick brown fox jumps over the lazy dog".starts_with(&sel.anchor),
        "앵커는 그려진 글자: {:?}",
        sel.anchor
    );
    assert_eq!(sel.occurrence, 0);
    click(&mut ui, "cmt-fab");
    assert!(ui.debug_bounds("cmt-submit").is_some(), "질문 패널");
    ui.simulate_input("why quick?");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    wait_answer(&mut ui);
    ui.update(|_, cx| {
        let c = &spike().read(cx).notes.cmts;
        assert_eq!(c.error, None);
        assert_eq!(c.list.len(), 1);
        assert_eq!(c.list[0]["answer"], "Because it is quick.");
        assert_eq!(c.list[0]["question"], "why quick?");
        assert_eq!(c.list[0]["anchor"].as_str(), Some(sel.anchor.as_str()));
        assert!(
            matches!(
                &c.pop,
                Some(crate::note_comments::Pop::View {
                    from_list: false,
                    ..
                })
            ),
            "답이 오면 그 스레드"
        );
        assert!(
            c.at.contains_key(c.list[0]["id"].as_str().unwrap()),
            "형광펜"
        );
    });
    assert_eq!(sidecar_ids(&db, "A.md").len(), 1, "사이드카에 남는다");
    // 이어 묻기 — 이전 문답을 문맥으로 싣는다
    ui.simulate_input("and lazy?");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    wait_answer(&mut ui);
    let sent = std::fs::read_to_string(dir.join("fake-claude.in")).unwrap();
    assert!(
        sent.contains("[이전 문답]\nQ: why quick?\nA: Because it is quick."),
        "{sent}"
    );
    ui.update(|_, cx| {
        let c = &spike().read(cx).notes.cmts;
        assert_eq!(c.list[0]["followUps"][0]["question"], "and lazy?");
    });
}

#[gpui_kit::test]
fn questions_and_find_reach_inside_toggles(cx: &mut TestAppContext) {
    let db = seeded("cmt-toggle", &[]);
    vault_note(
        &db,
        "T.md",
        "# T\n\nouter line\n\n<details>\n<summary>More</summary>\n\ninner secret line\n\n</details>\n",
    );
    vault_sidecar(
        &db,
        "T.md",
        r#"{"version":1,"comments":[
  {"id":"t1","anchor":"inner secret","occurrence":0,"question":"q?","answer":"a","createdAt":1}
]}"#,
    );
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-T.md");
    ui.update(|_, cx| {
        let s = spike().read(cx);
        let (bi, r, _) = s
            .notes
            .cmts
            .at
            .get("t1")
            .cloned()
            .expect("닫힌 토글 안도 찾는다");
        let state = crate::notes_view::text_states(&s.notes.blocks)[bi].clone();
        assert_eq!(&state.read(cx).rendered_text().as_str()[r], "inner secret");
    });
    click(&mut ui, "note-scroll");
    ui.simulate_keystrokes("cmd-f");
    ui.simulate_input("line");
    ui.run_until_parked();
    let n = ui.update(|_, cx| {
        spike()
            .read(cx)
            .notes
            .page_find
            .as_ref()
            .unwrap()
            .hits
            .len()
    });
    assert_eq!(n, 2, "토글 안 글도 찾는다");
}

#[gpui_kit::test]
fn revising_an_answer_replaces_it_in_place(cx: &mut TestAppContext) {
    let db = seeded("cmt-revise", &[]);
    vault_note(&db, "R.md", "# R\n\nalpha beta\n");
    vault_sidecar(
        &db,
        "R.md",
        r#"{"version":1,"comments":[
  {"id":"r1","anchor":"alpha","occurrence":0,"question":"q0","answer":"first answer","createdAt":1,
   "followUps":[{"question":"q1","answer":"second answer","createdAt":2}]}
]}"#,
    );
    let dir = db.parent().unwrap().to_path_buf();
    let bin = fake_claude(&dir, "Shorter.");
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        amber_gpui::ai_config::connect_provider(&d, "claude", bin.to_str().unwrap(), None).unwrap();
    }
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-R.md");
    click(&mut ui, "cmt-trigger");
    click(&mut ui, "cmt-open-r1");
    // Esc 로 접힌다
    click(&mut ui, "cmt-revise-0");
    assert!(ui.debug_bounds("cmt-revise-send").is_some());
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(ui.debug_bounds("cmt-revise-send").is_none());
    // 둘째 답을 고친다 — 덧붙이지 않고 그 자리에서
    click(&mut ui, "cmt-revise-1");
    ui.simulate_input("make it shorter");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    wait_answer(&mut ui);
    let sent = std::fs::read_to_string(dir.join("fake-claude.in")).unwrap();
    assert!(sent.contains("[고쳐 쓸 답변]\nsecond answer"), "{sent}");
    assert!(
        sent.contains("[질문]\nmake it shorter"),
        "지시가 질문 자리에"
    );
    ui.update(|_, cx| {
        let c = &spike().read(cx).notes.cmts;
        assert_eq!(c.error, None);
        assert_eq!(c.list[0]["answer"], "first answer");
        assert_eq!(c.list[0]["followUps"][0]["answer"], "Shorter.");
        assert_eq!(
            c.list[0]["followUps"].as_array().unwrap().len(),
            1,
            "덧붙지 않는다"
        );
        assert!(c.revise.is_none(), "다 고치면 지시 줄이 닫힌다");
    });
    assert_eq!(sidecar_ids(&db, "R.md"), vec!["r1"]);
}

/// 가짜 claude(stream-json) — 받은 입력을 남기고, 입력의 [초안 폴더] 에 절 파일을 써서 실제 파일 모드처럼 끝낸다.
/// files 가 비면 초안 없이 reply 를 본문으로 낸다. delay 초만큼 기다렸다 끝낸다(진행 중을 보려고)
fn fake_claude_stream(
    dir: &std::path::Path,
    files: &[(&str, &str)],
    reply: &str,
    delay: u32,
) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("fake-claude-stream");
    let log = dir.join("fake-claude.in");
    let mut writes = String::new();
    for (name, body) in files {
        let quoted = body.replace('\'', "'\\''");
        writes.push_str(&format!("  printf '%s' '{quoted}' > \"$d/{name}\"\n"));
    }
    let json = |s: &str| serde_json::to_string(s).unwrap().replace('\'', "'\\''");
    std::fs::write(
        &bin,
        format!(
            "#!/bin/sh\ninput=$(cat)\nprintf '%s\\n----\\n' \"$input\" >> '{log}'\n\
d=$(printf '%s\\n' \"$input\" | awk 'f {{ print; exit }} /^\\[초안 폴더\\]$/ {{ f = 1 }}')\n\
if [ -n \"$d\" ] && [ -d \"$d\" ]; then\n  :\n{writes}fi\n\
printf '%s\\n' '{{\"type\":\"stream_event\",\"event\":{{\"type\":\"content_block_start\",\"content_block\":{{\"type\":\"text\"}}}}}}'\n\
printf '%s\\n' '{{\"type\":\"stream_event\",\"event\":{{\"type\":\"content_block_delta\",\"delta\":{{\"type\":\"text_delta\",\"text\":{r}}}}}}}'\n\
sleep {delay}\n\
printf '%s\\n' '{{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":{r},\"session_id\":\"s\"}}'\n",
            log = log.display(),
            r = json(reply),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

fn connect_fake(db: &PathBuf, bin: &std::path::Path) {
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    amber_gpui::ai_config::connect_provider(&d, "claude", bin.to_str().unwrap(), None).unwrap();
}

/// 그 노트의 AI 실행이 끝날 때까지(실제 시간)
fn wait_note_ai(ui: &mut VisualTestContext, path: &str) {
    for _ in 0..80 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        ui.executor()
            .advance_clock(std::time::Duration::from_millis(150));
        ui.run_until_parked();
        if !ui.update(|_, cx| spike().read(cx).notes.ai.running(path)) {
            return;
        }
    }
    panic!("AI 가 끝나지 않았다");
}

#[gpui_kit::test]
fn the_eye_on_a_saved_prompt_shows_it_and_toggles_it(cx: &mut TestAppContext) {
    let db = seeded("ai-peek", &[]);
    vault_note(&db, "C.md", "# C\n");
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        amber_gpui::ai_config::connect_provider(&d, "claude", "/usr/bin/false", None).unwrap();
        amber_gpui::prefs::set(
            &d,
            "note_ai_prompts",
            r#"[{"id":"p1","label":"Team style","text":"Short sentences."}]"#,
        );
    }
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-C.md");
    click(&mut ui, "note-ai");
    let state = |ui: &mut VisualTestContext| {
        ui.update(|_, cx| {
            let m = spike()
                .read(cx)
                .notes
                .ai_modal
                .as_ref()
                .map(|m| (m.peek.as_ref().map(|p| p.id.clone()), m.chosen.clone()));
            m
        })
    };
    click(&mut ui, "ai-peek-s:p1");
    assert_eq!(state(&mut ui), Some((Some("p1".into()), vec![])));
    assert!(ui.debug_bounds("ai-peek-text").is_some(), "지시문을 보인다");
    // 포함 — 켜고 닫힌다
    click(&mut ui, "ai-peek-toggle");
    assert_eq!(state(&mut ui), Some((None, vec!["s:p1".to_string()])));
    // 다시 보면 '빼기', 닫기는 그대로 둔다
    click(&mut ui, "ai-peek-s:p1");
    click(&mut ui, "ai-peek-close");
    assert_eq!(state(&mut ui), Some((None, vec!["s:p1".to_string()])));
    click(&mut ui, "ai-peek-s:p1");
    click(&mut ui, "ai-peek-toggle");
    assert_eq!(state(&mut ui), Some((None, vec![])));
    // 칩 본체는 그대로 토글
    click(&mut ui, "ai-chip-s:p1");
    assert_eq!(state(&mut ui), Some((None, vec!["s:p1".to_string()])));
    // Esc 는 위에 뜬 것부터 — 내용 보기, 그다음 작성 모달
    click(&mut ui, "ai-peek-s:p1");
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert_eq!(state(&mut ui), Some((None, vec!["s:p1".to_string()])));
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert_eq!(state(&mut ui), None, "작성 모달을 숨긴다");
}

#[gpui_kit::test]
fn note_writing_switches_from_steps_to_text_then_review(cx: &mut TestAppContext) {
    use crate::note_ai::{Live, Outcome, StartCompose};
    let db = seeded("ai-stream", &[]);
    vault_note(&db, "C.md", "");
    connect_fake(&db, std::path::Path::new("/usr/bin/false"));
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-C.md");
    click(&mut ui, "note-ai");
    assert!(ui.debug_bounds("ai-run").is_some());
    let seq = ui.update(|_, cx| {
        spike().update(cx, |s, _| {
            let start = StartCompose {
                path: "C.md".into(),
                title: "C".into(),
                markdown: String::new(),
                typed: "write".into(),
                chosen: vec![],
                ref_dirs: vec![],
                instruction: "write".into(),
            };
            s.notes.ai.begin_compose(&start, "k", 0).unwrap()
        })
    });
    let pump = |ui: &mut VisualTestContext, draft: Option<&str>| {
        ui.update(|_, cx| {
            spike().update(cx, |s, cx| {
                let live = Live {
                    activity: Some((("writing".into(), None), 1)),
                    stream: "DONE 1".into(),
                    draft: draft.map(str::to_owned),
                    changed: true,
                    ..Live::default()
                };
                assert!(s.notes.ai.pump(seq, &live));
                cx.notify();
            })
        });
        ui.run_until_parked();
    };
    pump(&mut ui, None);
    assert!(ui.debug_bounds("ai-modal-steps").is_some());
    assert!(ui.debug_bounds("ai-stream").is_none());
    pump(&mut ui, Some("서문"));
    assert!(ui.debug_bounds("ai-modal-steps").is_none());
    assert!(ui.debug_bounds("ai-stream").is_some());
    assert!(ui.debug_bounds("report-stream").is_none());
    let mut body = format!("서문\n# 제목\n{}", "새 문장\n".repeat(60));
    pump(&mut ui, Some(&body));
    let scroll = ui.update(|_, cx| {
        let m = spike();
        m.read(cx)
            .notes
            .ai_modal
            .as_ref()
            .unwrap()
            .stream_scroll
            .clone()
    });
    assert!(scroll.max_offset().y > px(100.));
    assert!((scroll.max_offset().y + scroll.offset().y).abs() < px(2.));
    scroll.set_offset(point(px(0.), px(-80.)));
    body.push_str("추가한 줄");
    pump(&mut ui, Some(&body));
    assert_eq!(scroll.offset().y, px(-80.));
    click(&mut ui, "ai-keep");
    still(&mut ui);
    ui.update(|_, cx| theme::apply(Some("light"), WindowAppearance::Light, cx));
    click(&mut ui, "ai-bg-open");
    assert!(ui.debug_bounds("ai-stream").is_some());
    assert!(ui.debug_bounds("ai-stop").is_some());
    ui.update(|_, cx| {
        spike().update(cx, |s, cx| {
            let done = Outcome::Compose {
                markdown: body,
                truncated: true,
                continued: false,
                model: "test".into(),
            };
            assert!(s.notes.ai.finish_ok(seq, done, 2));
            cx.notify();
        })
    });
    ui.run_until_parked();
    assert!(ui.debug_bounds("ai-stream").is_none());
    assert!(ui.debug_bounds("ai-preview").is_some());
    assert!(ui.debug_bounds("ai-continue").is_some());
    ui.update(|_, cx| {
        spike().update(cx, |s, cx| {
            let (seq, _, _) = s.notes.ai.begin_continue("C.md", "next", 3).unwrap();
            let live = Live {
                stream: "이어서 쓴 문장".into(),
                changed: true,
                ..Live::default()
            };
            assert!(s.notes.ai.pump(seq, &live));
            cx.notify();
        })
    });
    ui.run_until_parked();
    assert!(ui.debug_bounds("ai-stream").is_some());
    click(&mut ui, "ai-stop");
    assert!(ui.debug_bounds("ai-preview").is_some());
    assert_eq!(read_note(&db, "C.md"), "");
}

#[gpui_kit::test]
fn writing_a_note_with_ai_reviews_the_diff_then_applies_a_draft(cx: &mut TestAppContext) {
    let db = seeded("ai-compose", &[]);
    vault_note(&db, "C.md", "# C\n\nold body\n");
    let dir = db.parent().unwrap().to_path_buf();
    let bin = fake_claude_stream(
        &dir,
        &[
            ("01.md", "# C\n\nnew body"),
            ("02.md", "## 2. More\n\nextra"),
        ],
        "DONE 2",
        0,
    );
    connect_fake(&db, &bin);
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-C.md");
    click(&mut ui, "note-ai");
    assert!(ui.debug_bounds("ai-run").is_some(), "지시 화면");
    ui.simulate_input("rewrite it");
    click(&mut ui, "ai-chip-p:0");
    click(&mut ui, "ai-run");
    wait_note_ai(&mut ui, "C.md");
    let sent = std::fs::read_to_string(dir.join("fake-claude.in")).unwrap();
    let preset = amber_gpui::i18n::t("notes.ai.preset1");
    assert!(
        sent.contains(&format!("[작성 요청]\nrewrite it\n\n{preset}")),
        "내가 친 말 → 빠른 지시: {sent}"
    );
    assert!(
        sent.contains("[현재 본문 (Markdown)]\n# C\n\nold body"),
        "{sent}"
    );
    ui.update(|_, cx| {
        let r = spike().read(cx).notes.ai.get("C.md").cloned().unwrap();
        assert_eq!(r.phase, crate::note_ai::Phase::Done);
        assert_eq!(
            r.result.as_deref(),
            Some("# C\n\nnew body\n\n## 2. More\n\nextra"),
            "초안 파일을 이름순으로 잇는다"
        );
        assert!(!r.truncated, "DONE 이 왔다");
    });
    // 기존 노트라 변경점부터
    assert!(ui.debug_bounds("ai-diff").is_some());
    click(&mut ui, "ai-tab-source");
    assert!(ui.debug_bounds("ai-diff").is_none());
    click(&mut ui, "ai-apply");
    ui.update(|_, cx| {
        let s = spike().read(cx);
        assert!(s.notes.ai_modal.is_none(), "적용하면 닫힌다");
        assert!(s.notes.ai.get("C.md").is_none(), "기다리던 결과는 끝");
        assert_eq!(
            s.note_draft(cx).as_deref(),
            Some("# C\n\nnew body\n\n## 2. More\n\nextra"),
            "편집 초안으로"
        );
        assert!(s.notes.edit.as_ref().unwrap().dirty, "저장은 사용자가 한다");
    });
    assert_eq!(read_note(&db, "C.md"), "# C\n\nold body\n", "파일은 그대로");
}

#[gpui_kit::test]
fn closing_keeps_the_ai_running_with_a_banner_and_stop_ends_it(cx: &mut TestAppContext) {
    let db = seeded("ai-bg", &[]);
    vault_note(&db, "B.md", "# B\n");
    vault_note(&db, "Other.md", "# O\n");
    let dir = db.parent().unwrap().to_path_buf();
    let bin = fake_claude_stream(&dir, &[], "# B\n\nslow", 30);
    connect_fake(&db, &bin);
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-B.md");
    click(&mut ui, "note-ai");
    ui.simulate_input("write");
    click(&mut ui, "ai-run");
    assert!(ui.debug_bounds("ai-stop").is_some(), "쓰는 중");
    assert!(
        ui.debug_bounds("ai-banner").is_none(),
        "모달이 진행을 보이는 동안 배너는 없다"
    );
    click(&mut ui, "ai-keep");
    assert!(ui.debug_bounds("ai-stop").is_none(), "닫기는 숨기기");
    assert!(ui.debug_bounds("ai-banner").is_some(), "노트 위 배너");
    assert!(ui.debug_bounds("ai-banner-time").is_some(), "걸린 시간");
    // 다른 노트로 가도 계속 돈다 — 배너는 그 노트에만
    click(&mut ui, "tree-Other.md");
    assert!(ui.debug_bounds("ai-banner").is_none());
    assert!(ui.update(|_, cx| spike().read(cx).notes.ai.running("B.md")));
    click(&mut ui, "tree-B.md");
    click(&mut ui, "ai-bg-stop");
    ui.update(|_, cx| {
        assert!(
            spike().read(cx).notes.ai.get("B.md").is_none(),
            "받은 결과가 없으니 실행이 사라진다"
        );
    });
    assert!(ui.debug_bounds("ai-banner").is_none());
}

#[gpui_kit::test]
fn a_run_finished_on_another_tab_lights_the_rail(cx: &mut TestAppContext) {
    let db = seeded("ai-rail", &[]);
    vault_note(&db, "R.md", "");
    let dir = db.parent().unwrap().to_path_buf();
    let bin = fake_claude_stream(&dir, &[], "# R\n\nwritten", 1);
    connect_fake(&db, &bin);
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-R.md");
    click(&mut ui, "note-ai");
    ui.simulate_input("write");
    click(&mut ui, "ai-run");
    click(&mut ui, "ai-keep");
    click(&mut ui, "app.rail.todo");
    wait_note_ai(&mut ui, "R.md");
    ui.update(|_, cx| {
        let s = spike().read(cx);
        let r = s.notes.ai.get("R.md").cloned().unwrap();
        assert_eq!(
            (r.phase, r.error.clone()),
            (crate::note_ai::Phase::Done, None)
        );
        assert!(s.notes.rail_done, "완료 점이 켜졌다");
    });
    assert!(ui.debug_bounds("rail-done").is_some(), "다른 탭에서 끝났다");
    click(&mut ui, "app.rail.notes");
    assert!(
        ui.debug_bounds("rail-done").is_none(),
        "그 탭에 들어가면 꺼진다"
    );
    // 빈 노트라 변경점 없이 미리보기, 배너는 '초안 준비됨'
    assert!(ui.debug_bounds("ai-banner").is_some());
    click(&mut ui, "ai-bg-review");
    assert!(ui.debug_bounds("ai-diff").is_none());
    assert!(ui.debug_bounds("ai-preview").is_some());
}

#[gpui_kit::test]
fn escape_closes_the_section_ai_modal(cx: &mut TestAppContext) {
    let db = seeded("span-esc", &[]);
    vault_note(&db, "S.md", "# 1. A\n\nold a\n\n## 2. B\n\nold b\n");
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        amber_gpui::ai_config::connect_provider(&d, "claude", "/usr/bin/false", None).unwrap();
    }
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-S.md");
    click(&mut ui, "note-span-ai");
    assert!(ui.update(|_, cx| spike().read(cx).notes.span_modal.is_some()));
    // 지시를 치고 절 고르기로 돌아갔다 와도 지시는 그대로
    click(&mut ui, "span-pick-1");
    click(&mut ui, "span-next");
    ui.simulate_input("tighten");
    click(&mut ui, "span-back-pick");
    click(&mut ui, "span-next");
    let typed = ui.update(|_, cx| {
        let m = spike()
            .read(cx)
            .notes
            .span_modal
            .as_ref()
            .unwrap()
            .input
            .clone();
        m.map(|i| i.read(cx).value().to_string())
    });
    assert_eq!(typed.as_deref(), Some("tighten"));
    click(&mut ui, "span-back-pick");
    ui.simulate_keystrokes("escape");
    discard_typed(&mut ui);
    assert!(ui.update(|_, cx| spike().read(cx).notes.span_modal.is_none()));
}

#[gpui_kit::test]
fn dragging_in_the_read_view_offers_edit_for_that_block(cx: &mut TestAppContext) {
    let db = seeded("span-read-drag", &[]);
    let body = "# A\n\nfirst [[1]] para\n\n## 2. B\n\nsecond para here\n\nlast\n";
    vault_note(&db, "R.md", body);
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        amber_gpui::ai_config::connect_provider(&d, "claude", "/usr/bin/false", None).unwrap();
    }
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-R.md");
    // 둘째 덩어리(## 2. B 부터)의 문단을 끈다 — 첫 덩어리는 절 링크가 바뀌어 글이 짧아졌다
    let b = bounds(&mut ui, "note-block-1");
    let heading_h = px(44.);
    let y = b.origin.y + heading_h + px(14.);
    drag_points(
        &mut ui,
        point(b.origin.x + px(2.), y),
        point(b.origin.x + px(60.), y),
        Modifiers::none(),
    );
    let sel = ui.update(|_, cx| spike().read(cx).notes.cmts.sel.clone());
    let sel = sel.expect("선택하면 단추 줄");
    let start = body.find("second").unwrap();
    assert_eq!(
        sel.block,
        Some(start..start + "second para here".len()),
        "그 문단의 본문 구간: {:?}",
        sel.anchor
    );
    click(&mut ui, "cmt-edit");
    let runs = ui.update(|_, cx| {
        spike().read(cx).notes.span_modal.as_ref().map(|m| {
            (
                m.mode,
                m.runs.iter().map(|r| r.start..r.end).collect::<Vec<_>>(),
            )
        })
    });
    assert_eq!(
        runs,
        Some((
            crate::note_span_ai::SpanMode::Selection,
            vec![start..start + "second para here".len()]
        ))
    );
}

#[gpui_kit::test]
fn editing_one_section_with_ai_splices_it_back(cx: &mut TestAppContext) {
    let db = seeded("span-sec", &[]);
    let body = "# 1. A\n\nold a\n\n## 2. B\n\nold b\n\n## 3. C\n\nold c\n";
    vault_note(&db, "S.md", body);
    let dir = db.parent().unwrap().to_path_buf();
    let bin = fake_claude_stream(&dir, &[], "## 2. B\n\nnew b", 0);
    connect_fake(&db, &bin);
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-S.md");
    click(&mut ui, "note-span-ai");
    assert!(ui.debug_bounds("span-pick-1").is_some(), "절 고르기부터");
    click(&mut ui, "span-pick-1");
    click(&mut ui, "span-next");
    ui.simulate_input("make it new");
    ui.simulate_keystrokes("cmd-enter");
    ui.run_until_parked();
    wait_note_ai(&mut ui, "S.md");
    let sent = std::fs::read_to_string(dir.join("fake-claude.in")).unwrap();
    assert!(sent.contains("[대상 종류]\n절 전체"), "{sent}");
    assert!(sent.contains("[선택한 부분]\n## 2. B\n\nold b"), "{sent}");
    let want = "# 1. A\n\nold a\n\n## 2. B\n\nnew b\n\n## 3. C\n\nold c\n";
    ui.update(|_, cx| {
        let r = spike().read(cx).notes.ai.get("S.md").cloned().unwrap();
        assert_eq!(r.phase, crate::note_ai::Phase::Done);
        assert_eq!(r.result.as_deref(), Some(want), "절 사이 빈 줄은 그대로");
    });
    assert!(ui.debug_bounds("ai-diff").is_some(), "조각별 변경점");
    click(&mut ui, "span-apply");
    ui.update(|_, cx| {
        let s = spike().read(cx);
        assert!(s.notes.span_modal.is_none());
        assert_eq!(s.note_draft(cx).as_deref(), Some(want));
    });
}

#[gpui_kit::test]
fn editing_the_selected_source_with_ai_uses_its_bytes(cx: &mut TestAppContext) {
    let db = seeded("span-sel", &[]);
    vault_note(&db, "E.md", "# E\n\nfix this\n");
    let dir = db.parent().unwrap().to_path_buf();
    let bin = fake_claude_stream(&dir, &[], "# E\n\nfixed", 0);
    connect_fake(&db, &bin);
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-E.md");
    click(&mut ui, "note-edit");
    ui.update(|_, cx| assert!(!spike().read(cx).notes.edit.as_ref().unwrap().has_sel));
    ui.simulate_keystrokes("cmd-a");
    ui.run_until_parked();
    ui.update(|_, cx| {
        assert!(
            spike().read(cx).notes.edit.as_ref().unwrap().has_sel,
            "고르면 단추가 켜진다"
        )
    });
    click(&mut ui, "note-span-ai");
    assert!(
        ui.debug_bounds("span-pick-0").is_none(),
        "고른 구간이면 바로 지시"
    );
    ui.simulate_input("fix it");
    click(&mut ui, "span-run");
    wait_note_ai(&mut ui, "E.md");
    let sent = std::fs::read_to_string(dir.join("fake-claude.in")).unwrap();
    assert!(sent.contains("[대상 종류]\n선택 영역"), "{sent}");
    ui.update(|_, cx| {
        let r = spike().read(cx).notes.ai.get("E.md").cloned().unwrap();
        assert_eq!(
            r.result.as_deref(),
            Some("# E\n\nfixed\n"),
            "끝 개행은 원래 조각의 것"
        );
    });
}

#[gpui_kit::test]
fn separate_sections_run_one_after_another(cx: &mut TestAppContext) {
    let db = seeded("span-runs", &[]);
    vault_note(&db, "M.md", "# A\n\na\n\n# B\n\nb\n\n# C\n\nc\n");
    let dir = db.parent().unwrap().to_path_buf();
    let bin = fake_claude_stream(&dir, &[], "# X\n\nx", 0);
    connect_fake(&db, &bin);
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-M.md");
    click(&mut ui, "note-span-ai");
    click(&mut ui, "span-pick-0");
    click(&mut ui, "span-pick-2");
    click(&mut ui, "span-next");
    ui.update(|_, cx| {
        let m = spike().read(cx);
        let runs = &m.notes.span_modal.as_ref().unwrap().runs;
        assert_eq!(runs.len(), 2, "떨어진 절은 따로");
    });
    ui.simulate_input("redo");
    click(&mut ui, "span-run");
    wait_note_ai(&mut ui, "M.md");
    ui.update(|_, cx| {
        let r = spike().read(cx).notes.ai.get("M.md").cloned().unwrap();
        assert_eq!(r.span_results.len(), 2);
        assert_eq!(
            r.result.as_deref(),
            Some("# X\n\nx\n\n# B\n\nb\n\n# X\n\nx\n"),
            "뒤에서부터 되끼운다"
        );
    });
    let sent = std::fs::read_to_string(dir.join("fake-claude.in")).unwrap();
    assert_eq!(sent.matches("[수정 지시]").count(), 2, "묶음마다 한 번");
}

/// 다이어그램 보관함(데이터 폴더의 vault/diagrams)에 파일을 깐다
fn vault_diagram(db: &PathBuf, rel: &str, body: &str) {
    let path = db.parent().unwrap().join("vault/diagrams").join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn diagram_has(db: &PathBuf, rel: &str) -> bool {
    db.parent()
        .unwrap()
        .join("vault/diagrams")
        .join(rel)
        .exists()
}

#[gpui_kit::test]
fn the_diagrams_tree_opens_creates_renames_and_moves(cx: &mut TestAppContext) {
    let db = seeded("dgm-tree", &[]);
    vault_diagram(
        &db,
        "ERD/order.mmd",
        "erDiagram\n  USER ||--o{ ORDER : places\n",
    );
    vault_diagram(&db, "flow.mmd", "flowchart LR\n  A --> B\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    assert!(ui.debug_bounds("dtree-flow.mmd").is_some());
    assert!(
        ui.debug_bounds("tree-flow.mmd").is_none(),
        "노트 트리가 아니다"
    );
    click(&mut ui, "dtree-ERD");
    click(&mut ui, "dtree-ERD/order.mmd");
    ui.update(|_, cx| {
        let d = &spike().read(cx).diagrams;
        assert_eq!(d.selected.as_deref(), Some("ERD/order.mmd"));
        assert!(d.canvas.tree.is_some(), "그렸다");
    });
    assert!(ui.debug_bounds("dgm-canvas").is_some());
    // 새 다이어그램 — 여러 단 경로, 끌어 그리는 .flow 가 기본이고 열면 바로 편집기다
    click(&mut ui, "dnotes-new-note");
    ui.simulate_input("New/one");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    assert!(
        diagram_has(&db, "ERD/New/one.flow"),
        "고른 폴더(ERD) 아래에"
    );
    ui.update(|_, cx| {
        let d = &spike().read(cx).diagrams;
        assert_eq!(d.selected.as_deref(), Some("ERD/New/one.flow"));
        assert_eq!(
            d.flow.as_ref().map(|f| f.flow.nodes.len()),
            Some(3),
            "시작, 단계, 끝"
        );
    });
    // 이름을 .mmd 로 끝내면 Mermaid 파일
    click(&mut ui, "dnotes-new-note");
    ui.simulate_input("two.mmd");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    assert!(diagram_has(&db, "ERD/New/two.mmd") && !diagram_has(&db, "ERD/New/two.mmd.flow"));
    // 이름 바꾸기 — 칸에는 확장자 없는 이름
    click(&mut ui, "drow-rename-flow.mmd");
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("flow2");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    assert!(diagram_has(&db, "flow2.mmd") && !diagram_has(&db, "flow.mmd"));
    // 끌어서 폴더로
    let to = bounds(&mut ui, "dtree-ERD").center();
    drag(&mut ui, "dtree-flow2.mmd", to);
    assert!(diagram_has(&db, "ERD/flow2.mmd"));
    assert!(
        !db.parent().unwrap().join("vault/notes/ERD").exists(),
        "노트 보관함은 그대로"
    );
}

#[gpui_kit::test]
fn deleting_a_diagram_asks_then_trashes_it(cx: &mut TestAppContext) {
    let db = seeded("dgm-delete", &[]);
    vault_diagram(&db, "x.mmd", "flowchart LR\n  A --> B\n");
    let mut ui = open_fixed(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-x.mmd");
    click(&mut ui, "dgm-delete");
    click(&mut ui, "confirm-delete");
    let dir = db.parent().unwrap();
    assert!(!diagram_has(&db, "x.mmd"));
    assert!(
        dir.join(".trash/1/x.mmd").exists(),
        "지우지 않고 휴지통으로"
    );
    assert!(
        ui.debug_bounds("dgm-delete").is_none(),
        "열려 있던 파일은 닫힌다"
    );
}

#[gpui_kit::test]
fn diagrams_have_their_own_find_and_work_folder(cx: &mut TestAppContext) {
    let db = seeded("dgm-root", &[]);
    vault_diagram(&db, "Deep/Deeper/target.mmd", "flowchart LR\n  A --> B\n");
    vault_note(&db, "note.md", "# n\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    // 트리 판을 누르면 ⌘F 가 그 트리의 찾기 — 접힌 폴더까지
    click(&mut ui, "dnotes-tree");
    ui.simulate_keystrokes("cmd-f");
    ui.simulate_input("targ");
    ui.run_until_parked();
    assert!(ui.debug_bounds("dtree-find-count").is_some());
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    ui.update(|_, cx| {
        assert_eq!(
            spike().read(cx).diagrams.selected.as_deref(),
            Some("Deep/Deeper/target.mmd")
        );
    });
    // 작업 폴더는 탭마다 — 다이어그램만 다른 폴더로
    let other = db.parent().unwrap().join("elsewhere");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("there.mmd"), "flowchart LR\n  X --> Y\n").unwrap();
    ui.update(|_, cx| {
        spike().update(cx, |s, cx| {
            s.apply_root(
                crate::vault_pane::Which::Diagrams,
                Some(other.to_string_lossy().into_owned()),
            );
            cx.notify();
        })
    });
    ui.run_until_parked();
    assert!(ui.debug_bounds("dtree-there.mmd").is_some());
    click(&mut ui, "app.rail.notes");
    assert!(
        ui.debug_bounds("tree-note.md").is_some(),
        "노트 보관함은 그대로"
    );
}

fn canvas_state(ui: &mut VisualTestContext) -> (f32, f32, (f32, f32), bool, bool) {
    // 판을 잰 다음 그림에서 맞추고 굽는다 — 시험 창은 스스로 다시 그리지 않으니 한 번 더 그린다
    for _ in 0..2 {
        ui.update(|window, _| window.refresh());
        ui.run_until_parked();
    }
    ui.update(|_, cx| {
        let c = &spike().read(cx).diagrams.canvas;
        (
            c.base,
            c.zoom,
            (f32::from(c.pan.x), f32::from(c.pan.y)),
            c.raster.full.is_some(),
            c.fullscreen,
        )
    })
}

#[gpui_kit::test]
fn the_diagram_canvas_fits_zooms_pans_and_goes_fullscreen(cx: &mut TestAppContext) {
    let db = seeded("dgm-canvas", &[]);
    vault_diagram(
        &db,
        "flow.mmd",
        "flowchart LR\n  A[Start] --> B[Middle] --> C[End]\n",
    );
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-flow.mmd");
    ui.run_until_parked();
    let (base, zoom, _, full, _) = canvas_state(&mut ui);
    assert!(base > 0., "판에 맞췄다");
    assert_eq!(zoom, 1., "맞춘 크기가 100%");
    assert!(full, "전체 그림을 구웠다");
    click(&mut ui, "dgm-zoom-in");
    assert!((canvas_state(&mut ui).1 - 1.4).abs() < 1e-4);
    click(&mut ui, "dgm-pct");
    assert_eq!(canvas_state(&mut ui).1, 1., "배율 단추 = 100%");
    // 휠 — 커서 자리를 붙잡고
    let stage = bounds(&mut ui, "dgm-canvas");
    let at = stage.center();
    ui.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.), px(90.))),
        ..Default::default()
    });
    ui.run_until_parked();
    let (_, zoom, pan, _, _) = canvas_state(&mut ui);
    assert!((zoom - 1.4).abs() < 1e-3, "아래로 90px = 1.4배: {zoom}");
    // 끌어서 옮기기
    drag_points(
        &mut ui,
        at,
        point(at.x + px(40.), at.y + px(25.)),
        Modifiers::none(),
    );
    let (_, _, pan2, _, _) = canvas_state(&mut ui);
    assert!(
        (pan2.0 - pan.0 - 40.).abs() < 0.5 && (pan2.1 - pan.1 - 25.).abs() < 0.5,
        "{pan:?} → {pan2:?}"
    );
    click(&mut ui, "dgm-fit");
    assert_eq!(canvas_state(&mut ui).1, 1.);
    // 전체 화면 — 창 전체를 덮고, Esc 로 닫는다
    click(&mut ui, "dgm-fullscreen");
    ui.run_until_parked();
    assert!(canvas_state(&mut ui).4);
    assert!(
        bounds(&mut ui, "dgm-canvas").size.width > stage.size.width,
        "더 넓은 판"
    );
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(!canvas_state(&mut ui).4);
}

#[gpui_kit::test]
fn the_layout_engine_is_saved_and_redraws(cx: &mut TestAppContext) {
    let db = seeded("dgm-layout", &[]);
    vault_diagram(&db, "flow.mmd", "flowchart LR\n  A --> B\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-flow.mmd");
    // 엔진은 프로세스에 하나라 시험끼리 겹친다(다른 시험의 화면도 저마다 설정을 읽어 바꾼다) — 저장된 설정으로 본다
    let saved = |db: &PathBuf| {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        amber_gpui::prefs::get(&d, "amber.diagram.layout")
    };
    click(&mut ui, "dgm-layout-dagre");
    assert_eq!(saved(&db).as_deref(), Some("dagre"));
    ui.update(|_, cx| {
        assert!(
            spike().read(cx).diagrams.canvas.tree.is_some(),
            "다시 그렸다"
        )
    });
    click(&mut ui, "dgm-layout-elk");
    assert_eq!(saved(&db).as_deref(), Some("elk"));
}

#[gpui_kit::test]
fn a_broken_diagram_shows_the_error_line(cx: &mut TestAppContext) {
    let db = seeded("dgm-broken", &[]);
    vault_diagram(&db, "bad.mmd", "flowchart LR\n  A -->\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-bad.mmd");
    assert!(ui.debug_bounds("dgm-error").is_some());
    click(&mut ui, "dgm-error-copy");
    assert!(
        ui.read_from_clipboard()
            .and_then(|c| c.text())
            .is_some_and(|t| !t.is_empty())
    );
}

fn read_diagram(db: &PathBuf, rel: &str) -> String {
    std::fs::read_to_string(db.parent().unwrap().join("vault/diagrams").join(rel)).unwrap()
}

#[gpui_kit::test]
fn editing_a_diagram_previews_then_saves_with_cmd_s(cx: &mut TestAppContext) {
    let db = seeded("dgm-edit", &[]);
    vault_diagram(&db, "a.mmd", "flowchart LR\n  A --> B\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-a.mmd");
    click(&mut ui, "dgm-edit");
    ui.simulate_keystrokes("cmd-down");
    ui.simulate_input("  B --> C\n");
    ui.run_until_parked();
    ui.update(|_, cx| assert!(spike().read(cx).diagram_dirty(cx)));
    // 미리보기는 350ms 늦춰 그린다
    ui.executor()
        .advance_clock(std::time::Duration::from_millis(400));
    ui.run_until_parked();
    ui.update(|_, cx| {
        assert!(
            spike().read(cx).diagrams.canvas.chart.contains("B --> C"),
            "캔버스가 초안을 그린다"
        );
    });
    ui.simulate_keystrokes("cmd-s");
    ui.run_until_parked();
    assert_eq!(
        read_diagram(&db, "a.mmd"),
        "flowchart LR\n  A --> B\n  B --> C\n"
    );
    ui.update(|_, cx| assert!(spike().read(cx).diagrams.edit.is_none(), "저장하면 읽기로"));
    // 취소 — 캔버스는 저장된 본문으로 돌아온다
    click(&mut ui, "dgm-edit");
    ui.simulate_keystrokes("cmd-down");
    ui.simulate_input("  C --> D\n");
    ui.executor()
        .advance_clock(std::time::Duration::from_millis(400));
    ui.run_until_parked();
    click(&mut ui, "dgm-cancel");
    ui.update(|_, cx| {
        let d = &spike().read(cx).diagrams;
        assert!(!d.canvas.chart.contains("C --> D"));
    });
}

#[gpui_kit::test]
fn switching_diagrams_with_unsaved_edits_asks_first(cx: &mut TestAppContext) {
    let db = seeded("dgm-unsaved", &[]);
    vault_diagram(&db, "a.mmd", "flowchart LR\n  A --> B\n");
    vault_diagram(&db, "b.mmd", "flowchart LR\n  X --> Y\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-a.mmd");
    click(&mut ui, "dgm-edit");
    ui.simulate_input("%% mine\n");
    ui.run_until_parked();
    click(&mut ui, "dtree-b.mmd");
    assert!(ui.debug_bounds("unsaved-discard").is_some(), "먼저 묻는다");
    click(&mut ui, "unsaved-keep");
    ui.update(|_, cx| assert_eq!(spike().read(cx).diagrams.selected.as_deref(), Some("a.mmd")));
    click(&mut ui, "dtree-b.mmd");
    click(&mut ui, "unsaved-discard");
    ui.update(|_, cx| {
        let d = &spike().read(cx).diagrams;
        assert_eq!(d.selected.as_deref(), Some("b.mmd"));
        assert!(d.edit.is_none());
    });
    assert_eq!(
        read_diagram(&db, "a.mmd"),
        "flowchart LR\n  A --> B\n",
        "버린 초안은 저장하지 않는다"
    );
}

#[gpui_kit::test]
fn saving_over_an_outside_edit_asks_to_overwrite_or_reread(cx: &mut TestAppContext) {
    let db = seeded("dgm-conflict", &[]);
    vault_diagram(&db, "a.mmd", "flowchart LR\n  A --> B\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-a.mmd");
    click(&mut ui, "dgm-edit");
    ui.simulate_input("%% mine\n");
    ui.run_until_parked();
    // 밖에서 먼저 고쳤다(더 새로운 시각)
    let path = db.parent().unwrap().join("vault/diagrams/a.mmd");
    std::fs::write(&path, "flowchart LR\n  theirs --> B\n").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(60))
        .unwrap();
    ui.simulate_keystrokes("cmd-s");
    ui.run_until_parked();
    assert!(
        ui.debug_bounds("conflict-overwrite").is_some(),
        "조용히 덮지 않는다"
    );
    assert_eq!(read_diagram(&db, "a.mmd"), "flowchart LR\n  theirs --> B\n");
    click(&mut ui, "conflict-reload");
    ui.update(|_, cx| {
        let d = &spike().read(cx).diagrams;
        assert!(d.edit.is_none());
        assert_eq!(d.body, "flowchart LR\n  theirs --> B\n", "다시 읽었다");
    });
    // 이번엔 덮어쓴다
    click(&mut ui, "dgm-edit");
    ui.simulate_input("%% mine\n");
    ui.run_until_parked();
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(120))
        .unwrap();
    ui.simulate_keystrokes("cmd-s");
    ui.run_until_parked();
    click(&mut ui, "conflict-overwrite");
    assert!(read_diagram(&db, "a.mmd").starts_with("%% mine\n"));
}

fn click_node(ui: &mut VisualTestContext, key_text: &str) {
    canvas_state(ui);
    let at = ui.update(|_, cx| {
        let c = &spike().read(cx).diagrams.canvas;
        let key = c
            .graph
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .find(|n| n.text == key_text)
            .unwrap_or_else(|| panic!("{key_text}"))
            .key
            .clone();
        c.node_center(&key).unwrap()
    });
    ui.simulate_click(at, Modifiers::none());
    ui.run_until_parked();
}

fn selected(ui: &mut VisualTestContext) -> Option<(String, String, i64, usize)> {
    ui.update(|_, cx| {
        spike()
            .read(cx)
            .diagrams
            .canvas
            .sel
            .as_ref()
            .map(|s| (s.text.clone(), s.id.clone(), s.line, s.columns.len()))
    })
}

const ERD: &str = "erDiagram\n  USER ||--o{ ORDER : places\n  ORDER ||--|{ ITEM : contains\n  PRODUCT ||--o{ ITEM : listed\n  USER {\n    bigint id PK\n    varchar name \"NOT NULL\"\n  }\n";

#[gpui_kit::test]
fn selecting_an_er_node_shows_its_card_columns_and_focus(cx: &mut TestAppContext) {
    let db = seeded("dgm-select", &[]);
    vault_diagram(&db, "erd.mmd", ERD);
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-erd.mmd");
    click_node(&mut ui, "USER");
    let (text, id, line, cols) = selected(&mut ui).expect("골랐다");
    assert_eq!(text, "USER");
    // id 로는 원문에 없어 이름으로 찾는다 — 처음 나오는 줄
    assert_eq!((id.as_str(), line, cols), ("entity-USER", 2, 2));
    assert!(ui.debug_bounds("dgm-node-info").is_some(), "카드");
    assert!(ui.debug_bounds("dgm-sel-ring").is_some(), "고리");
    // 포커스 — 다시 구운 그림이 나올 때까지 옛 그림을 둔다
    canvas_state(&mut ui);
    ui.update(|_, cx| {
        let c = &spike().read(cx).diagrams.canvas;
        assert!(c.raster.full.is_some(), "흐린 그림을 구웠다");
        let st = c.graph.as_ref().unwrap();
        let tree = c.tree.as_ref().unwrap();
        let op = |name: &str| {
            let n = st.nodes.iter().find(|n| n.text == name).unwrap();
            match tree.node_by_id(&n.dom_id) {
                Some(resvg::usvg::Node::Group(g)) => g.opacity().get(),
                _ => 1.,
            }
        };
        assert_eq!(op("ORDER"), 1.);
        assert!(op("PRODUCT") < 0.2);
    });
    // 컬럼 패널
    click(&mut ui, "dgm-cols-toggle");
    assert!(ui.debug_bounds("dgm-cols").is_some());
    click(&mut ui, "dgm-cols-close");
    assert!(ui.debug_bounds("dgm-cols").is_none());
    // 이름 = 복사, 1.5초 뒤 원래대로
    click(&mut ui, "dgm-node-name");
    assert_eq!(
        ui.read_from_clipboard().and_then(|c| c.text()).as_deref(),
        Some("USER")
    );
    ui.update(|_, cx| assert!(spike().read(cx).diagrams.canvas.copied.is_some()));
    ui.executor()
        .advance_clock(std::time::Duration::from_millis(1600));
    ui.run_until_parked();
    ui.update(|_, cx| assert!(!spike().read(cx).diagrams.canvas.copied.is_some()));
    // 다른 노드를 고르면 그 노드로, 빈 곳을 누르면 풀린다
    click_node(&mut ui, "PRODUCT");
    assert_eq!(selected(&mut ui).unwrap().0, "PRODUCT");
    let stage = bounds(&mut ui, "dgm-canvas");
    ui.simulate_click(
        point(stage.origin.x + px(4.), stage.origin.y + px(4.)),
        Modifiers::none(),
    );
    ui.run_until_parked();
    assert_eq!(selected(&mut ui), None);
    assert!(ui.debug_bounds("dgm-node-info").is_none());
    ui.update(|_, cx| {
        let c = &spike().read(cx).diagrams.canvas;
        let st = c.graph.as_ref().unwrap();
        let n = st.nodes.iter().find(|n| n.text == "PRODUCT").unwrap();
        assert!(
            matches!(c.tree.as_ref().unwrap().node_by_id(&n.dom_id), Some(resvg::usvg::Node::Group(g)) if g.opacity().get() == 1.),
            "흐림이 풀렸다"
        );
    });
    // Esc 도 푼다(캔버스에 손이 올라가 있을 때)
    click_node(&mut ui, "ORDER");
    ui.simulate_mouse_move(stage.center(), None, Modifiers::none());
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert_eq!(selected(&mut ui), None);
}

#[gpui_kit::test]
fn a_dragged_pan_does_not_select(cx: &mut TestAppContext) {
    let db = seeded("dgm-drag-sel", &[]);
    vault_diagram(&db, "erd.mmd", ERD);
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-erd.mmd");
    canvas_state(&mut ui);
    let at = ui.update(|_, cx| {
        let c = &spike().read(cx).diagrams.canvas;
        let key = c.graph.as_ref().unwrap().nodes[0].key.clone();
        c.node_center(&key).unwrap()
    });
    drag_points(
        &mut ui,
        at,
        point(at.x + px(30.), at.y + px(10.)),
        Modifiers::none(),
    );
    assert_eq!(selected(&mut ui), None);
}

#[gpui_kit::test]
fn the_line_button_opens_the_editor_on_that_line(cx: &mut TestAppContext) {
    let db = seeded("dgm-line", &[]);
    vault_diagram(
        &db,
        "flow.mmd",
        "flowchart LR\n  %% start\n  A[Start] --> B[Middle]\n  B --> C[End]\n",
    );
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-flow.mmd");
    canvas_state(&mut ui);
    let before = ui.update(|_, cx| spike().read(cx).diagrams.canvas.tree.clone().unwrap());
    click_node(&mut ui, "Middle");
    let (text, id, line, cols) = selected(&mut ui).unwrap();
    assert_eq!(
        (text.as_str(), id.as_str(), line, cols),
        ("Middle", "B", 3, 0)
    );
    assert!(
        ui.debug_bounds("dgm-node-id").is_some(),
        "id 가 이름과 다르면 보인다"
    );
    assert!(ui.debug_bounds("dgm-cols-toggle").is_none(), "컬럼이 없다");
    ui.update(|_, cx| {
        let after = spike().read(cx).diagrams.canvas.tree.clone().unwrap();
        assert!(
            std::sync::Arc::ptr_eq(&before, &after),
            "흐름도는 연결을 못 읽어 흐리지 않는다(다시 읽지 않는다)"
        )
    });
    click(&mut ui, "dgm-node-line");
    ui.run_until_parked();
    ui.update(|_, cx| {
        let s = spike().read(cx);
        let e = s.diagrams.edit.as_ref().expect("편집이 열렸다");
        assert_eq!(
            e.state.read(cx).selected_value().as_ref(),
            "  A[Start] --> B[Middle]"
        );
        assert!(
            s.diagrams.canvas.sel.is_none(),
            "편집 캔버스로 바뀌며 풀린다"
        );
    });
}

fn search_state(ui: &mut VisualTestContext) -> Option<(usize, usize)> {
    ui.update(|_, cx| {
        spike()
            .read(cx)
            .diagrams
            .canvas
            .search
            .as_ref()
            .map(|f| (f.hits.len(), f.idx))
    })
}

#[gpui_kit::test]
fn diagram_search_finds_labels_steps_and_closes(cx: &mut TestAppContext) {
    let db = seeded("dgm-search", &[]);
    vault_diagram(&db, "erd.mmd", ERD);
    vault_diagram(&db, "flow.mmd", "flowchart LR\n  A[Server] --> B[Client]\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-erd.mmd");
    canvas_state(&mut ui);
    // 트리 행을 누른 뒤라 ⌘F 는 트리 찾기다 — 판을 누르면 캔버스 찾기
    ui.simulate_keystrokes("cmd-f");
    ui.run_until_parked();
    assert_eq!(search_state(&mut ui), None, "트리가 먼저 받는다");
    ui.simulate_keystrokes("escape");
    let stage = bounds(&mut ui, "dgm-canvas");
    ui.simulate_click(
        point(stage.origin.x + px(4.), stage.origin.y + px(4.)),
        Modifiers::none(),
    );
    ui.simulate_keystrokes("cmd-f");
    ui.run_until_parked();
    assert_eq!(search_state(&mut ui), Some((0, 0)), "⌘F 로 열린다");
    ui.simulate_input("er");
    ui.run_until_parked();
    // USER, ORDER — 대소문자 무시
    assert_eq!(search_state(&mut ui), Some((2, 0)));
    assert!(ui.debug_bounds("dgm-search-count").is_some());
    assert!(ui.debug_bounds("dgm-hit-box-cur").is_some());
    assert!(ui.debug_bounds("dgm-hit-box").is_some(), "다른 결과의 상자");
    // 지금 결과가 판 가운데로
    let centered = |ui: &mut VisualTestContext| {
        canvas_state(ui);
        ui.update(|_, cx| {
            let c = &spike().read(cx).diagrams.canvas;
            let st = c.graph.as_ref().unwrap();
            let f = c.search.as_ref().unwrap();
            let l = &st.labels[f.hits[f.idx]];
            let key = l.node.clone().unwrap();
            let p = c.node_center(&key).unwrap();
            let v = c.viewport.get();
            (
                l.text.clone(),
                (f32::from(p.y - v.center().y)).abs() < f32::from(v.size.height) / 4.,
            )
        })
    };
    let (first, mid) = centered(&mut ui);
    assert!(mid, "가운데 근처");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    assert_eq!(search_state(&mut ui), Some((2, 1)));
    let (second, mid) = centered(&mut ui);
    assert_ne!(first, second);
    assert!(mid);
    ui.simulate_keystrokes("shift-enter");
    ui.run_until_parked();
    assert_eq!(search_state(&mut ui), Some((2, 0)));
    click(&mut ui, "dgm-search-prev");
    assert_eq!(search_state(&mut ui), Some((2, 1)), "처음에서 뒤로 = 끝");
    // 없는 말
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("zzz");
    ui.run_until_parked();
    assert_eq!(search_state(&mut ui), Some((0, 0)));
    click(&mut ui, "dgm-search-next");
    assert_eq!(search_state(&mut ui), Some((0, 0)));
    // Esc 로 닫으면 칠도 풀린다
    ui.simulate_input("user");
    ui.run_until_parked();
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert_eq!(search_state(&mut ui), None);
    assert!(ui.debug_bounds("dgm-hit-box-cur").is_none());
    ui.update(|w, cx| assert!(spike().read(cx).focus.is_focused(w)));
    // 단추로도 열고 닫는다
    click(&mut ui, "dgm-search-btn");
    assert!(search_state(&mut ui).is_some());
    click(&mut ui, "dgm-search-btn");
    assert!(search_state(&mut ui).is_none());
    // 다른 그림을 열어도 찾기 바는 남고, 새 그림에서 다시 찾는다
    click(&mut ui, "dgm-search-btn");
    ui.simulate_input("er");
    ui.run_until_parked();
    assert_eq!(search_state(&mut ui), Some((2, 0)));
    click(&mut ui, "dtree-flow.mmd");
    assert_eq!(search_state(&mut ui), Some((1, 0)), "Server 하나");
}

#[gpui_kit::test]
fn canvas_keys_do_not_eat_typing_in_the_source(cx: &mut TestAppContext) {
    let db = seeded("dgm-typing", &[]);
    vault_diagram(&db, "a.mmd", "flowchart LR\n  A --> B\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-a.mmd");
    click(&mut ui, "dgm-edit");
    canvas_state(&mut ui);
    // 원문 칸에 포커스를 둔 채 손은 캔버스 위
    let stage = bounds(&mut ui, "dgm-canvas");
    ui.simulate_mouse_move(stage.center(), None, Modifiers::none());
    ui.simulate_keystrokes("cmd-down");
    ui.simulate_keystrokes("- 0 /");
    ui.run_until_parked();
    let (_, zoom, ..) = canvas_state(&mut ui);
    assert_eq!(zoom, 1., "캔버스가 받지 않았다");
    ui.update(|_, cx| {
        let s = spike().read(cx);
        assert!(s.diagrams.canvas.search.is_none());
        let v = s.diagrams.edit.as_ref().unwrap().state.read(cx).value();
        assert!(v.ends_with("-0/"), "{v:?}");
    });
    // 캔버스를 누르면 원문 칸에서 빠진다 — 이제 캔버스가 받는다
    ui.simulate_click(
        point(stage.origin.x + px(4.), stage.origin.y + px(4.)),
        Modifiers::none(),
    );
    ui.simulate_keystrokes("-");
    ui.run_until_parked();
    assert!(canvas_state(&mut ui).1 < 1.);
    ui.simulate_keystrokes("/");
    ui.run_until_parked();
    assert!(
        ui.update(|_, cx| spike().read(cx).diagrams.canvas.search.is_some()),
        "'/' 로 찾기"
    );
}

fn dgm_ai_step(ui: &mut VisualTestContext) -> Option<crate::diagram_ai::Step> {
    ui.update(|_, cx| spike().read(cx).diagrams.ai.as_ref().map(|a| a.step))
}

/// DDL → ERD 실행이 끝날 때까지(실제 시간)
fn wait_dgm_ai(ui: &mut VisualTestContext) {
    for _ in 0..80 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        ui.executor()
            .advance_clock(std::time::Duration::from_millis(150));
        ui.run_until_parked();
        if dgm_ai_step(ui) != Some(crate::diagram_ai::Step::Loading) {
            return;
        }
    }
    panic!("변환이 끝나지 않았다");
}

const ERD_REPLY: &str =
    "```mermaid\nerDiagram\n  USER ||--o{ ORDER : places\n  ORDER ||--|{ ITEM : contains\n```";

#[gpui_kit::test]
fn ddl_to_erd_converts_previews_and_applies_a_draft(cx: &mut TestAppContext) {
    use crate::diagram_ai::{Step, View};
    let db = seeded("dgm-ai", &[]);
    let before = "erDiagram\n  USER ||--o{ ORDER : places\n";
    vault_diagram(&db, "erd.mmd", before);
    let dir = db.parent().unwrap().to_path_buf();
    let bin = fake_claude_stream(&dir, &[], ERD_REPLY, 0);
    connect_fake(&db, &bin);
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-erd.mmd");
    canvas_state(&mut ui);
    click(&mut ui, "dgm-ai");
    assert_eq!(dgm_ai_step(&mut ui), Some(Step::Prompt));
    // 20자 미만이면 막혀 있다
    click(&mut ui, "dgm-ai-run");
    assert_eq!(dgm_ai_step(&mut ui), Some(Step::Prompt));
    // 모달이 캔버스를 덮고 있으니 '-' 는 DDL 칸 글자다
    let stage = bounds(&mut ui, "dgm-canvas");
    ui.simulate_mouse_move(stage.center(), None, Modifiers::none());
    ui.simulate_keystrokes("-");
    ui.simulate_input(" CREATE TABLE item (id BIGINT PRIMARY KEY);");
    ui.run_until_parked();
    assert_eq!(canvas_state(&mut ui).1, 1., "캔버스는 받지 않았다");
    // 판 키가 고정이라 빠른 지시는 본문을 굴려야 보인다(지금 앱도 같다) — DDL 이름표 위에서 굴린다
    let ddl = bounds(&mut ui, "dgm-ai-ddl");
    ui.simulate_event(ScrollEvent {
        position: point(ddl.center().x, ddl.origin.y - px(10.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-400.))),
        ..Default::default()
    });
    ui.run_until_parked();
    click(&mut ui, "dgm-ai-chip-4");
    ui.update(|_, cx| {
        assert_eq!(
            spike().read(cx).diagrams.ai.as_ref().unwrap().chosen,
            vec![4]
        );
    });
    click(&mut ui, "dgm-ai-run");
    assert_eq!(dgm_ai_step(&mut ui), Some(Step::Loading));
    wait_dgm_ai(&mut ui);
    assert_eq!(dgm_ai_step(&mut ui), Some(Step::Preview));
    let sent = std::fs::read_to_string(dir.join("fake-claude.in")).unwrap();
    assert!(sent.contains("[스키마 DDL]\n- CREATE TABLE item"), "{sent}");
    assert!(
        sent.contains("[현재 다이어그램 (Mermaid)]\nerDiagram"),
        "이어 붙일 기준"
    );
    assert!(
        sent.contains(&amber_gpui::i18n::t("diagrams.ai.preset.append")),
        "빠른 지시: {sent}"
    );
    ui.update(|_, cx| {
        let a = spike().read(cx).diagrams.ai.as_ref().unwrap();
        assert_eq!(a.view, View::Diagram);
        assert!(
            a.result.starts_with("erDiagram") && a.result.contains("ITEM"),
            "펜스를 벗겼다"
        );
    });
    assert!(ui.debug_bounds("dgm-ai-preview").is_some(), "그림");
    click(&mut ui, "dgm-ai-tab-diff");
    assert!(
        ui.debug_bounds("dgm-ai-tab-diff").is_some(),
        "기존 그림이 있어 변경점 탭"
    );
    // 소스 탭에서 고친 글이 적용된다
    click(&mut ui, "dgm-ai-tab-source");
    ui.update(|window, cx| {
        let src = spike()
            .read(cx)
            .diagrams
            .ai
            .as_ref()
            .unwrap()
            .source
            .clone()
            .unwrap();
        src.update(cx, |s, cx| {
            let v = format!("{}\n  ITEM ||--o{{ TAG : has", s.value());
            s.set_value(v, window, cx);
        });
    });
    ui.run_until_parked();
    click(&mut ui, "dgm-ai-apply");
    ui.update(|_, cx| {
        let s = spike().read(cx);
        assert!(s.diagrams.ai.is_none(), "닫혔다");
        let e = s.diagrams.edit.as_ref().expect("편집 초안으로");
        let v = e.state.read(cx).value();
        assert!(v.contains("ITEM") && v.ends_with("TAG : has"), "{v:?}");
        assert!(e.dirty);
        assert!(
            s.diagrams.canvas.chart.ends_with("TAG : has"),
            "캔버스도 초안"
        );
    });
    assert_eq!(
        read_diagram(&db, "erd.mmd"),
        before,
        "파일은 ⌘S 전까지 그대로"
    );
}

#[gpui_kit::test]
fn closing_the_erd_modal_asks_and_stop_drops_a_late_result(cx: &mut TestAppContext) {
    use crate::diagram_ai::Step;
    let db = seeded("dgm-ai-close", &[]);
    vault_diagram(&db, "erd.mmd", "erDiagram\n  A ||--o{ B : has\n");
    let dir = db.parent().unwrap().to_path_buf();
    let bin = fake_claude_stream(&dir, &[], ERD_REPLY, 2);
    connect_fake(&db, &bin);
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-erd.mmd");
    // 아무것도 없으면 묻지 않고 닫힌다
    click(&mut ui, "dgm-ai");
    click(&mut ui, "dgm-ai-cancel");
    assert_eq!(dgm_ai_step(&mut ui), None);
    click(&mut ui, "dgm-ai");
    ui.simulate_input("CREATE TABLE a (id BIGINT PRIMARY KEY);");
    click(&mut ui, "dgm-ai-run");
    // 글자가 흐르기 시작하면 중단 — 늦게 온 결과가 화면을 덮지 않는다(시험이 몰리면 가짜 CLI 가 늦게 뜬다)
    for _ in 0..80 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        ui.executor()
            .advance_clock(std::time::Duration::from_millis(150));
        ui.run_until_parked();
        if ui.update(|_, cx| {
            spike()
                .read(cx)
                .diagrams
                .ai
                .as_ref()
                .is_some_and(|a| !a.stream.is_empty())
        }) {
            break;
        }
    }
    assert!(ui.debug_bounds("dgm-ai-stream").is_some(), "흐르는 글");
    click(&mut ui, "dgm-ai-stop");
    assert_eq!(dgm_ai_step(&mut ui), Some(Step::Prompt));
    for _ in 0..25 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        ui.executor()
            .advance_clock(std::time::Duration::from_millis(150));
        ui.run_until_parked();
    }
    assert_eq!(dgm_ai_step(&mut ui), Some(Step::Prompt), "버린 실행");
    // 다시 돌려 결과를 받은 뒤 닫으면 묻는다
    let bin = fake_claude_stream(&dir, &[], ERD_REPLY, 0);
    connect_fake(&db, &bin);
    click(&mut ui, "dgm-ai-run");
    wait_dgm_ai(&mut ui);
    assert_eq!(dgm_ai_step(&mut ui), Some(Step::Preview));
    click(&mut ui, "dgm-ai-close");
    assert!(ui.debug_bounds("dgm-ai-keep").is_some(), "버릴지 묻는다");
    click(&mut ui, "dgm-ai-keep");
    assert_eq!(dgm_ai_step(&mut ui), Some(Step::Preview), "계속 보기");
    click(&mut ui, "dgm-ai-close");
    click(&mut ui, "dgm-ai-discard");
    assert_eq!(dgm_ai_step(&mut ui), None);
    ui.update(|_, cx| {
        assert!(
            spike().read(cx).diagrams.edit.is_none(),
            "초안이 생기지 않았다"
        )
    });
}

fn zoom_pct(ui: &mut VisualTestContext) -> Option<u32> {
    ui.update(|_, cx| spike().read(cx).mmd_zoom.as_ref().map(|z| z.pct()))
}

#[gpui_kit::test]
fn a_note_mermaid_figure_opens_the_zoom_viewer(cx: &mut TestAppContext) {
    let db = seeded("mmd-zoom", &[]);
    vault_note(
        &db,
        "M.md",
        "# M\n\n```mermaid\nflowchart LR\n  A --> B\n```\n\n```mermaid\nflowchart LR\n  A -->\n```\n",
    );
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-M.md");
    assert!(
        ui.debug_bounds("mmd-fail").is_some(),
        "깨진 그림은 원문으로"
    );
    click(&mut ui, "mmd-card");
    ui.update(|window, _| window.refresh());
    ui.run_until_parked();
    // 작은 그림은 판의 90% 가 120% 를 넘어 120% 로 맞춘다
    assert_eq!(zoom_pct(&mut ui), Some(120));
    click(&mut ui, "mmd-zoom-out");
    assert_eq!(zoom_pct(&mut ui), Some(100));
    click(&mut ui, "mmd-zoom-in");
    click(&mut ui, "mmd-zoom-in");
    assert_eq!(zoom_pct(&mut ui), Some(120), "120% 까지");
    // 휠 — 아래로 굴리면 1/1.1
    let stage = bounds(&mut ui, "mmd-zoom-canvas");
    ui.simulate_event(ScrollEvent {
        position: stage.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-3.))),
        ..Default::default()
    });
    ui.run_until_parked();
    assert_eq!(zoom_pct(&mut ui), Some(109));
    // 끌어 옮기기
    drag_points(
        &mut ui,
        stage.center(),
        point(stage.center().x + px(30.), stage.center().y),
        Modifiers::none(),
    );
    ui.update(|_, cx| {
        let t = spike().read(cx).mmd_zoom.as_ref().unwrap().t;
        assert!((t.0 - 30.).abs() < 0.5, "{t:?}");
    });
    click(&mut ui, "mmd-zoom-fit");
    ui.update(|_, cx| assert_eq!(spike().read(cx).mmd_zoom.as_ref().unwrap().t, (0., 0.)));
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert_eq!(zoom_pct(&mut ui), None, "Esc 로 닫힌다");
}

#[gpui_kit::test]
fn the_erd_preview_zooms_above_the_modal(cx: &mut TestAppContext) {
    let db = seeded("dgm-ai-zoom", &[]);
    vault_diagram(&db, "erd.mmd", "erDiagram\n  A ||--o{ B : has\n");
    let dir = db.parent().unwrap().to_path_buf();
    let bin = fake_claude_stream(&dir, &[], ERD_REPLY, 0);
    connect_fake(&db, &bin);
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-erd.mmd");
    click(&mut ui, "dgm-ai");
    ui.simulate_input("CREATE TABLE a (id BIGINT PRIMARY KEY);");
    click(&mut ui, "dgm-ai-run");
    wait_dgm_ai(&mut ui);
    click(&mut ui, "dgm-ai-preview");
    assert!(zoom_pct(&mut ui).is_some(), "뷰어");
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert_eq!(zoom_pct(&mut ui), None);
    assert!(
        ui.update(|_, cx| spike().read(cx).diagrams.ai.is_some()),
        "모달은 그대로"
    );
}

/// DB 연결 하나와 그 스키마의 스냅샷 — ERD 탭은 스냅샷만 보고 그린다(DB 에 붙지 않는다)
fn seed_erd(db: &PathBuf) {
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    amber_gpui::dbconn::create_connection(
        &d,
        &amber_gpui::dbconn::ConnectionInput {
            name: "Local DB".into(),
            kind: "mysql".into(),
            env: "prod".into(),
            host: "127.0.0.1".into(),
            port: 3306.,
            username: "u".into(),
            tls: "preferred".into(),
            credential_command: String::new(),
            folder_path: "Local DB".into(),
            schemas: serde_json::json!([
                {"name": "svc_shop", "label": "Shop", "enabled": true, "starred": true},
                {"name": "svc_empty", "label": "", "enabled": true},
                {"name": "svc_off", "label": "", "enabled": false},
            ]),
        },
    )
    .unwrap();
    let col = |name: &str, ty: &str, key: &str, comment: &str| {
        serde_json::json!({"name": name, "data_type": ty, "column_type": ty, "nullable": false, "key": key,
            "default_value": null, "extra": "", "comment": comment})
    };
    let snap = serde_json::json!({
        "amber": 1, "connection": "x", "schema": "svc_shop", "server": "MySQL 8.0.36", "synced_at": 0, "fingerprint": "f1",
        "tables": [
            {"name": "orders", "comment": "주문", "rows_estimate": null,
             "columns": [col("id", "bigint", "PRI", ""), col("user_id", "bigint", "MUL", "")],
             "indexes": [], "foreign_keys": [], "checks": []},
            {"name": "users", "comment": "", "rows_estimate": null,
             "columns": [col("id", "bigint", "PRI", ""), col("email", "varchar", "UNI", "이메일")],
             "indexes": [], "foreign_keys": [], "checks": []},
        ]
    });
    let path = db.parent().unwrap().join("vault/erd/Local DB/svc_shop");
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(path.join("schema.json"), snap.to_string()).unwrap();
}

/// 그릴 원문을 웹에 보냈는가(웹뷰는 시험 창에 붙지 않는다 — 그리기는 resin 뷰어의 몫)
fn erd_drawn(ui: &mut VisualTestContext) -> String {
    ui.run_until_parked();
    ui.update(|_, cx| spike().read(cx).erd.web_key.clone())
}

/// 시험용 DB — 스키마마다 읽을 답, 연결 확인의 답을 정하고 키체인에 넣고 뺀 것을 적어 둔다
struct FakeDb {
    introspect: Box<
        dyn Fn(&str) -> Result<amber_gpui::schema_snapshot::RawSnapshot, amber_core::ai::AiError>,
    >,
    test: Box<
        dyn Fn(
            &amber_core::dbconn::DbProfile,
            Option<&str>,
            Option<&[String]>,
        ) -> Result<amber_core::dbconn::DbTestResult, amber_core::ai::AiError>,
    >,
    secret_response: std::cell::RefCell<
        Option<futures::channel::oneshot::Receiver<Result<(), amber_core::ai::AiError>>>,
    >,
    /// (ulid, Some(비밀번호) = 넣음 | None = 뺌)
    secrets: std::rc::Rc<std::cell::RefCell<Vec<(String, Option<String>)>>>,
}

impl FakeDb {
    fn new(
        introspect: impl Fn(
            &str,
        )
            -> Result<amber_gpui::schema_snapshot::RawSnapshot, amber_core::ai::AiError>
        + 'static,
    ) -> Self {
        FakeDb {
            introspect: Box::new(introspect),
            test: Box::new(|_, _, _| Err(amber_core::ai::AiError::new("DB_REFUSED", ""))),
            secrets: Default::default(),
            secret_response: Default::default(),
        }
    }
}

impl crate::erd_sync::DbBackend for FakeDb {
    fn introspect(
        &self,
        _: amber_core::dbconn::DbProfile,
        schema: String,
    ) -> futures::channel::oneshot::Receiver<
        Result<amber_gpui::schema_snapshot::RawSnapshot, amber_core::ai::AiError>,
    > {
        crate::erd_sync::ready((self.introspect)(&schema))
    }
    fn test(
        &self,
        profile: amber_core::dbconn::DbProfile,
        password: Option<String>,
        schemas: Option<Vec<String>>,
    ) -> futures::channel::oneshot::Receiver<
        Result<amber_core::dbconn::DbTestResult, amber_core::ai::AiError>,
    > {
        crate::erd_sync::ready((self.test)(
            &profile,
            password.as_deref(),
            schemas.as_deref(),
        ))
    }
    fn secret_set(
        &self,
        ulid: String,
        password: String,
    ) -> futures::channel::oneshot::Receiver<Result<(), amber_core::ai::AiError>> {
        self.secrets.borrow_mut().push((ulid, Some(password)));
        self.secret_response
            .borrow_mut()
            .take()
            .unwrap_or_else(|| crate::erd_sync::ready(Ok(())))
    }
    fn secret_delete(
        &self,
        ulid: String,
    ) -> futures::channel::oneshot::Receiver<Result<(), amber_core::ai::AiError>> {
        self.secrets.borrow_mut().push((ulid, None));
        self.secret_response
            .borrow_mut()
            .take()
            .unwrap_or_else(|| crate::erd_sync::ready(Ok(())))
    }
}

fn plug_db(ui: &mut VisualTestContext, db: FakeDb) {
    ui.update(|_, cx| spike().update(cx, |s, _| s.erd.db = Some(std::rc::Rc::new(db))));
}

#[gpui_kit::test]
fn the_erd_tab_lists_schemas_and_draws_the_snapshot(cx: &mut TestAppContext) {
    let db = seeded("erd-tab", &[]);
    seed_erd(&db);
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.erd");
    // 들어오면 스냅샷 없는 스키마(svc_empty)를 채우느라 연결이 펼쳐진다 — 켜 둔 스키마만, 별표가 맨 위
    let conn = ui.update(|_, cx| spike().read(cx).erd.connections.as_ref().unwrap()[0].id);
    assert_eq!(conn, 1, "새 DB 의 첫 연결 — 시험 이름은 c1");
    assert!(ui.debug_bounds("erd-c1/svc_shop").is_some());
    assert!(ui.debug_bounds("erd-c1/svc_off").is_none(), "꺼 둔 스키마");
    // 스냅샷이 없는 스키마는 안내만
    click(&mut ui, "erd-c1/svc_empty");
    ui.run_until_parked();
    assert_eq!(erd_drawn(&mut ui), "", "그릴 것이 없다");
    // 스냅샷이 있으면 그 원문을 웹에 보낸다 — 표 행도 펼쳐진다
    click(&mut ui, "erd-c1/svc_shop");
    assert!(erd_drawn(&mut ui).contains("/svc_shop/f1/"));
    assert!(ui.debug_bounds("erd-canvas").is_some());
    assert!(ui.debug_bounds("erd-c1/svc_shop/orders").is_some());
    let saved = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    assert!(
        amber_gpui::prefs::get(&saved, "amber.erd.selected")
            .unwrap()
            .contains("svc_shop"),
        "고른 스키마를 기억한다"
    );
}

#[gpui_kit::test]
fn reentering_the_erd_tab_reuses_unchanged_snapshots(cx: &mut TestAppContext) {
    let db = seeded("erd-reenter", &[]);
    seed_erd(&db);
    let mut ui = open(cx, &db);
    let snap = |ui: &mut VisualTestContext| {
        ui.update(|_, cx| {
            let e = &spike().read(cx).erd;
            e.snaps.get("Local DB/svc_shop").cloned().flatten().unwrap()
        })
    };
    let reenter = |ui: &mut VisualTestContext| {
        click(ui, "app.rail.notes");
        click(ui, "app.rail.erd");
    };
    click(&mut ui, "app.rail.erd");
    let first = snap(&mut ui);
    // 탭에 다시 들어와도 안 바뀐 스냅샷은 다시 풀지 않는다(59개 9MB 를 매번 풀어 탭 이동이 걸렸다)
    reenter(&mut ui);
    assert!(std::sync::Arc::ptr_eq(&first, &snap(&mut ui)));
    // 파일이 바뀌면 다시 읽는다
    let path = db
        .parent()
        .unwrap()
        .join("vault/erd/Local DB/svc_shop/schema.json");
    let body = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, body.replace("\"f1\"", "\"f1-changed\"")).unwrap();
    reenter(&mut ui);
    assert_eq!(snap(&mut ui).fingerprint, "f1-changed");
}

#[gpui_kit::test]
fn erd_schemas_open_as_tabs_and_the_board_goes_full_screen(cx: &mut TestAppContext) {
    let db = seeded("erd-tabs", &[]);
    seed_erd(&db);
    let mut ui = open(cx, &db);
    still(&mut ui);
    let sel = |ui: &mut VisualTestContext| {
        ui.update(|_, cx| spike().read(cx).erd.selected.clone().map(|s| s.1))
    };
    let full = |ui: &mut VisualTestContext| ui.update(|_, cx| spike().read(cx).erd.fullscreen);
    click(&mut ui, "app.rail.erd");
    click(&mut ui, "erd-c1/svc_shop");
    click(&mut ui, "erd-c1/svc_empty");
    assert_eq!(sel(&mut ui).as_deref(), Some("svc_empty"));
    click(&mut ui, "erd-tabs-0");
    assert_eq!(sel(&mut ui).as_deref(), Some("svc_shop"));
    // 전체 화면 — 판이 레일과 트리까지 덮고, Esc 로 닫는다
    let tree_left = ui.debug_bounds("erd-c1/svc_shop").unwrap().left();
    // 단추는 웹(resin 뷰어 둘레)에 있다 — 누르면 웹이 'fullscreen' 을 보낸다
    ui.update(|window, cx| {
        spike().update(cx, |s, cx| s.erd_web_message(r#"{"kind":"fullscreen"}"#, window, cx))
    });
    ui.run_until_parked();
    assert!(full(&mut ui));
    assert!(ui.debug_bounds("erd-tabs").unwrap().left() < tree_left);
    ui.simulate_keystrokes("escape");
    assert!(!full(&mut ui));
    // 지금 탭을 닫으면 옆 탭, 마지막을 닫으면 빈 안내(다시 들어와도 되살리지 않는다)
    click(&mut ui, "erd-tabs-x-0");
    assert_eq!(sel(&mut ui).as_deref(), Some("svc_empty"));
    click(&mut ui, "erd-tabs-x-0");
    assert_eq!(sel(&mut ui), None);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "app.rail.erd");
    assert_eq!(sel(&mut ui), None);
    assert!(ui.debug_bounds("erd-tabs").is_none());
}

#[gpui_kit::test]
fn the_erd_overview_lists_tables_and_opens_one_in_the_erd(cx: &mut TestAppContext) {
    let db = seeded("erd-overview", &[]);
    seed_erd(&db);
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.erd");
    click(&mut ui, "erd-c1/svc_shop");
    assert!(!erd_drawn(&mut ui).is_empty());
    click(&mut ui, "erd-mode-overview");
    assert!(ui.debug_bounds("erd-overview").is_some());
    assert!(ui.debug_bounds("erd-canvas").is_none(), "캔버스 대신 개요");
    assert!(
        ui.debug_bounds("erd-ov-orders").is_some() && ui.debug_bounds("erd-ov-users").is_some()
    );
    // 찾기 — 컬럼 코멘트까지(이메일)
    click(&mut ui, "erd-ov-search");
    ui.simulate_input("이메일");
    ui.run_until_parked();
    assert!(ui.debug_bounds("erd-ov-orders").is_none());
    assert!(ui.debug_bounds("erd-ov-users").is_some());
    // 행을 누르면 ERD 보기로 돌아가 그 표의 패널
    click(&mut ui, "erd-ov-users");
    assert!(ui.debug_bounds("erd-canvas").is_some());
    ui.update(|_, cx| assert_eq!(spike().read(cx).erd.pending_table.as_deref(), Some("users")));
}

#[gpui_kit::test]
fn finding_in_the_erd_tree_filters_and_opens_a_table(cx: &mut TestAppContext) {
    let db = seeded("erd-tree-find", &[]);
    seed_erd(&db);
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.erd");
    // 접힌 연결 안의 표까지 찾고, 조상은 임시로 펼친다
    assert!(
        ui.debug_bounds("erd-c1/svc_shop/users").is_none(),
        "처음엔 스키마가 접혀 있다"
    );
    click(&mut ui, "erd-tree-find");
    ui.simulate_input("user");
    ui.run_until_parked();
    assert!(ui.debug_bounds("erd-c1/svc_shop/users").is_some());
    assert!(
        ui.debug_bounds("erd-c1/svc_shop/orders").is_none(),
        "안 맞은 표는 숨긴다"
    );
    // Enter — 표를 열고 찾기를 닫는다
    ui.simulate_keystrokes("enter");
    assert!(!erd_drawn(&mut ui).is_empty());
    ui.update(|_, cx| assert_eq!(spike().read(cx).erd.pending_table.as_deref(), Some("users")));
    ui.update(|_, cx| assert!(spike().read(cx).erd.tree_find.is_none()));
    // 임시로 펼친 것은 걷힌다 — 웹도 표를 열 때 연결만 펼친다
    assert!(ui.debug_bounds("erd-c1/svc_shop").is_some());
    assert!(ui.debug_bounds("erd-c1/svc_shop/orders").is_none());
    // ⌘F — 트리에 포커스가 있으면 트리 찾기, 캔버스를 눌렀으면 캔버스 찾기(웹뷰의 찾기 바)
    click(&mut ui, "erd-c1/svc_shop");
    ui.simulate_keystrokes("cmd-f");
    ui.update(|_, cx| assert!(spike().read(cx).erd.tree_find.is_some()));
    ui.simulate_keystrokes("escape");
    let stage = bounds(&mut ui, "erd-canvas");
    ui.simulate_click(stage.origin + point(px(4.), px(4.)), Modifiers::none());
    ui.simulate_keystrokes("cmd-f");
    ui.update(|_, cx| assert!(spike().read(cx).erd.tree_find.is_none()));
}

// 동기화 실패는 띠가 아니라 그 스키마의 동기화 단추가 접힌 오류가 된다 — 손이 닿으면 펴지고, 다시 시도와 오류 복사
#[gpui_kit::test]
fn a_failed_sync_folds_into_the_sync_button(cx: &mut TestAppContext) {
    let db = seeded("erd-fold", &[]);
    seed_erd(&db);
    let mut ui = open(cx, &db);
    still(&mut ui);
    let fake = FakeDb::new(|_| {
        Err(amber_core::ai::AiError {
            code: "DB_CREDENTIAL".into(),
            message: String::new(),
            detail: Some("no read grant".into()),
        })
    });
    plug_db(&mut ui, fake);
    click(&mut ui, "app.rail.erd");
    // 오래된 스냅샷이라 열면 다시 읽는다 — 가짜 DB 는 늘 실패한다
    click(&mut ui, "erd-c1/svc_shop");
    erd_drawn(&mut ui);
    assert!(
        ui.update(|_, cx| spike().read(cx).erd.error.is_none()),
        "띠는 없다"
    );
    let pill = bounds(&mut ui, "erd-sync-fail");
    assert!(ui.debug_bounds("erd-sync-fail-card").is_none(), "접혀 있다");
    let seg = bounds(&mut ui, "erd-mode-erd");
    assert!(
        (pill.size.height - seg.size.height - px(6.)).abs() <= px(0.5),
        "분절 선택과 같은 높이"
    );
    // 손이 닿으면 판으로 펴진다 — 원인과 내용이 갈라져 보인다
    ui.simulate_mouse_move(pill.center(), None, Modifiers::none());
    ui.run_until_parked();
    let card = bounds(&mut ui, "erd-sync-fail-card");
    assert!(card.size.width > pill.size.width * 2., "판으로 펴졌다");
    assert!(
        (card.right() - pill.right()).abs() <= px(1.) && (card.top() - pill.top()).abs() <= px(1.),
        "오른쪽 위를 축으로"
    );
    let fail = ui.update(|_, cx| {
        let s = spike().read(cx);
        let f = s.erd.sync_failed.values().next().unwrap();
        (f.cause.clone(), f.detail.clone(), f.text())
    });
    assert_eq!(fail.0, "The credential command failed");
    assert_eq!(fail.1.as_deref(), Some("no read grant"));
    // 오류 복사는 한 줄 그대로
    click(&mut ui, "erd-sync-copy");
    assert_eq!(
        ui.read_from_clipboard().and_then(|c| c.text()),
        Some(fail.2.clone())
    );
    assert!(
        fail.2
            .starts_with("Sync failed — The credential command failed — ")
    );
    // 바깥으로 나가면 다시 접힌다
    ui.simulate_mouse_move(point(px(5.), px(5.)), None, Modifiers::none());
    ui.run_until_parked();
    assert!(ui.debug_bounds("erd-sync-fail-card").is_none());
    // 다시 시도 — 그 판 안에서 동기화를 다시 돌린다(또 실패하면 다시 접힌 오류)
    let pill = bounds(&mut ui, "erd-sync-fail");
    ui.simulate_mouse_move(pill.center(), None, Modifiers::none());
    ui.run_until_parked();
    let before = ui.update(|_, cx| {
        spike()
            .read(cx)
            .erd
            .sync_failed
            .values()
            .next()
            .map(|f| f.at)
    });
    click(&mut ui, "erd-sync-retry");
    erd_drawn(&mut ui);
    let after = ui.update(|_, cx| {
        spike()
            .read(cx)
            .erd
            .sync_failed
            .values()
            .next()
            .map(|f| f.at)
    });
    assert!(after.is_some() && after >= before, "다시 돌았다");
    // 누르면 펴진 채로 남고, Esc 로 접는다
    click(&mut ui, "erd-sync-fail");
    ui.simulate_mouse_move(point(px(5.), px(5.)), None, Modifiers::none());
    ui.run_until_parked();
    assert!(ui.debug_bounds("erd-sync-fail-card").is_some(), "고정됐다");
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(
        ui.debug_bounds("erd-sync-fail-card").is_none(),
        "Esc 로 접힌다"
    );
}

#[gpui_kit::test]
fn syncing_an_erd_schema_writes_the_snapshot_and_shows_what_changed(cx: &mut TestAppContext) {
    let db = seeded("erd-sync", &[]);
    seed_erd(&db);
    let mut ui = open(cx, &db);
    // svc_shop 은 표 하나가 늘었다(coupons), 나머지는 비밀번호가 틀렸다
    let fake = FakeDb::new(|schema| {
        if schema != "svc_shop" {
            return Err(amber_core::ai::AiError::new("DB_AUTH", ""));
        }
        let col = |name: &str, key: &str| {
            serde_json::json!({"name": name, "data_type": "bigint", "column_type": "bigint", "nullable": false,
                "key": key, "default_value": null, "extra": "", "comment": ""})
        };
        let table = |name: &str, cols: Vec<serde_json::Value>| {
            serde_json::json!({"name": name, "comment": "", "rows_estimate": 1200, "columns": cols,
                "indexes": [], "foreign_keys": [], "checks": []})
        };
        Ok(serde_json::from_value(serde_json::json!({
            "connection": "c", "schema": "svc_shop", "server": "MySQL 8.0.36", "synced_at": 1_800_000_000_000i64,
            "tables": [
                table("orders", vec![col("id", "PRI"), col("user_id", "MUL")]),
                table("users", vec![col("id", "PRI"), col("email", "UNI")]),
                table("coupons", vec![col("id", "PRI")]),
            ]
        }))
        .unwrap())
    });
    plug_db(&mut ui, fake);
    // 들어오면 스냅샷이 없는 스키마(svc_empty)를 한 번 채워 본다 — 실패는 연결 행과 띠에
    click(&mut ui, "app.rail.erd");
    erd_drawn(&mut ui);
    let err = ui.update(|_, cx| {
        let s = spike().read(cx);
        s.erd
            .sync_failed
            .iter()
            .find(|(f, _)| f.ends_with("svc_empty"))
            .map(|(_, f)| f.text())
    });
    assert!(
        err.is_some_and(|e| e.starts_with("Sync failed")),
        "그 스키마의 동기화 실패"
    );
    let saved = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    let row = || {
        amber_gpui::dbconn::get_connection(&saved, 1)
            .unwrap()
            .unwrap()
    };
    assert_eq!(row()["last_error"], "DB_AUTH");
    // 오래된 스냅샷(synced_at 0)을 열면 다시 읽는다 — 파일을 쓰고, 바뀐 것을 띠로
    click(&mut ui, "erd-c1/svc_shop");
    erd_drawn(&mut ui);
    let file = db
        .parent()
        .unwrap()
        .join("vault/erd/Local DB/svc_shop/schema.json");
    let text = std::fs::read_to_string(&file).unwrap();
    let snap = amber_gpui::schema_snapshot::parse_snapshot(&text).unwrap();
    assert_eq!(snap.tables.len(), 3);
    assert_eq!(
        snap.fingerprint,
        amber_gpui::schema_snapshot::fingerprint_of(&snap.tables)
    );
    assert_eq!(
        text,
        amber_gpui::schema_snapshot::snapshot_text(&snap),
        "JSON.stringify(snap, null, 2) 모양"
    );
    assert!(text.contains("\"rows_estimate\": 1200,"), "정수는 정수로");
    assert!(ui.debug_bounds("erd-diff").is_some(), "바뀐 것 띠");
    // 동기화 단추는 옆 분절 선택(ERD / 개요)과 같은 높이 — 틀 여백 3px 위아래
    let (sync, seg) = (bounds(&mut ui, "erd-sync"), bounds(&mut ui, "erd-mode-erd"));
    assert!((sync.size.height - seg.size.height - px(6.)).abs() <= px(0.5));
    assert!((sync.center().y - seg.center().y).abs() <= px(0.5));
    assert!(row()["last_error"].is_null() && row()["last_sync_at"].is_number());
    click(&mut ui, "erd-diff-close");
    assert!(ui.debug_bounds("erd-diff").is_none());
    // 즐겨찾기 — 저장하고, 트리에서 위로
    click(&mut ui, "erd-star-c1/svc_empty");
    let schemas = row()["schemas"].clone();
    let empty = schemas
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "svc_empty")
        .unwrap()
        .clone();
    assert_eq!(empty["starred"], true);
    let order = ui.update(|_, cx| {
        let s = spike().read(cx);
        let nodes = s.erd_nodes();
        nodes[0]
            .children
            .as_ref()
            .unwrap()
            .iter()
            .map(|n| n.name.clone())
            .collect::<Vec<_>>()
    });
    assert_eq!(order, ["svc_empty", "svc_shop"], "별표가 둘 다면 이름순");
}

/// CLI 요청 하나를 앱에 넘긴다(소켓 대신 바로). 토큰이 비면 싣지 않는다. 답은 나중에 채워진다
fn cli_start(
    ui: &mut VisualTestContext,
    token: &str,
    mut req: serde_json::Value,
) -> std::rc::Rc<std::cell::RefCell<Option<serde_json::Value>>> {
    if !token.is_empty() {
        req["token"] = serde_json::json!(token);
    }
    let out = std::rc::Rc::new(std::cell::RefCell::new(None));
    ui.update(|_, cx| {
        let task = spike().update(cx, |s, cx| s.cli_run(&req, cx));
        let out = out.clone();
        cx.spawn(async move |_| *out.borrow_mut() = Some(task.await))
            .detach();
    });
    ui.run_until_parked();
    out
}

/// 바로 답하는 요청
fn cli(ui: &mut VisualTestContext, token: &str, req: serde_json::Value) -> serde_json::Value {
    cli_start(ui, token, req).take().expect("CLI 답")
}

fn pair_req(machine: &str) -> serde_json::Value {
    serde_json::json!({ "cmd": "pair", "machine": machine, "peer": { "kind": "claude", "program": "Claude Code" } })
}

/// 설정 › CLI › [기기 추가] → amber connect → 판 안의 [허용] → 토큰
fn connect_cli(ui: &mut VisualTestContext, machine: &str) -> String {
    click(ui, "app.rail.settings");
    click(ui, "set-tab-cli");
    click(ui, "set-cli-add");
    let out = cli_start(ui, "", pair_req(machine));
    click(ui, "set-cli-allow");
    let out = out.take().expect("허용한 답");
    out["token"].as_str().expect("토큰").to_string()
}

#[gpui_kit::test]
fn the_cli_connects_only_while_add_device_waits_and_a_person_allows(cx: &mut TestAppContext) {
    let db = seeded("cli-pair", &[]);
    let mut ui = open(cx, &db);
    let list = serde_json::json!({ "cmd": "erd.list" });
    assert_eq!(cli(&mut ui, "", list.clone())["ok"], false, "토큰 없이");
    assert_eq!(
        cli(&mut ui, "nope", list.clone())["ok"],
        false,
        "모르는 토큰"
    );
    assert_eq!(
        cli(&mut ui, "", pair_req("work mac"))["ok"],
        false,
        "[기기 추가] 를 누르기 전엔 요청을 받지 않는다"
    );
    click(&mut ui, "app.rail.settings");
    click(&mut ui, "set-tab-cli");
    assert!(ui.debug_bounds("set-cli-none").is_some(), "빈 목록");
    click(&mut ui, "set-cli-add");
    assert!(ui.debug_bounds("set-cli-steps").is_some(), "단계 판");
    assert!(ui.debug_bounds("set-cli-waiting").is_some(), "기다리는 중");
    // 요청이 오면 같은 판 안에 뜨고, 답은 사람이 고를 때까지 기다린다. 그동안 다른 요청은 받지 않는다
    let denied = cli_start(&mut ui, "", pair_req("work mac"));
    assert!(ui.debug_bounds("set-cli-request").is_some(), "판 안의 요청");
    assert!(denied.borrow().is_none(), "고를 때까지 기다린다");
    assert_eq!(
        cli(&mut ui, "", pair_req("other"))["ok"],
        false,
        "한 번에 하나"
    );
    click(&mut ui, "set-cli-deny");
    assert_eq!(denied.take().unwrap()["ok"], false);
    assert!(
        ui.debug_bounds("set-cli-waiting").is_some(),
        "거절하면 다시 기다린다"
    );
    // 허용하면 토큰을 한 번 돌려주고 판을 닫는다 — 앱은 지문만 남긴다
    let out = cli_start(&mut ui, "", pair_req("work mac"));
    click(&mut ui, "set-cli-allow");
    let out = out.take().unwrap();
    assert_eq!(out["ok"], true, "{out}");
    assert_eq!(out["program"], "Claude Code");
    let token = out["token"].as_str().unwrap().to_string();
    assert!(ui.debug_bounds("set-cli-steps").is_none(), "판이 닫힌다");
    let device = ui.update(|_, cx| crate::cli::devices(&spike().read(cx).db)[0].clone());
    assert_eq!(
        (device.program.as_str(), device.name.as_str()),
        ("Claude Code", "work mac")
    );
    let stored = ui
        .update(|_, cx| amber_gpui::prefs::get(&spike().read(cx).db, "amber.cli.devices").unwrap());
    assert!(!stored.contains(&token), "토큰은 남기지 않는다");
    assert_eq!(cli(&mut ui, &token, list.clone())["ok"], true);
    assert!(
        ui.update(|_, cx| crate::cli::devices(&spike().read(cx).db)[0]
            .last_used
            .is_some()),
        "마지막 사용"
    );
    // 연결 해제하면 그 토큰은 더 못 쓴다
    click(
        &mut ui,
        Box::leak(format!("set-cli-revoke-{}", device.id).into_boxed_str()),
    );
    assert!(ui.debug_bounds("set-cli-none").is_some());
    assert_eq!(cli(&mut ui, &token, list)["ok"], false);
    // 기다리는 중에 설정을 닫으면 요청은 거절로 끝난다
    click(&mut ui, "set-cli-add");
    let closed = cli_start(&mut ui, "", pair_req("work mac"));
    click(&mut ui, "set-close");
    assert_eq!(closed.take().unwrap()["ok"], false);
}

#[gpui_kit::test]
fn schema_errors_keep_the_queue_moving_and_connection_errors_stop_it(cx: &mut TestAppContext) {
    use serde_json::json;
    let db = seeded("cli-batch", &[]);
    seed_erd(&db);
    let saved = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    let names = ["a", "b", "c", "d", "e", "f"];
    let schemas = names.map(|name| json!({"name":name,"enabled":true,"label":""}));
    amber_gpui::dbconn::update_connection(
        &saved,
        1,
        &amber_gpui::dbconn::ConnectionPatch {
            schemas: Some(json!(schemas)),
            ..Default::default()
        },
    )
    .unwrap();
    let mut ui = open(cx, &db);
    let token = connect_cli(&mut ui, "batch");
    let req = json!({"cmd":"erd.sync","connection":"Local DB"});
    plug_db(
        &mut ui,
        FakeDb::new(|_| Err(amber_core::ai::AiError::new("DB_AUTH", ""))),
    );
    let stopped = cli(&mut ui, &token, req.clone());
    assert_eq!(stopped["failed"], json!(["a", "b", "c"]));
    assert_eq!(stopped["skipped"], json!(["d", "e", "f"]));
    assert_eq!(stopped["not_synced"], json!(names));
    ui.update(|_, cx| {
        let erd = &spike().read(cx).erd;
        assert_eq!(erd.attempted.len(), 3);
        assert!(erd.queued.is_empty());
    });
    plug_db(
        &mut ui,
        FakeDb::new(|name| {
            if name == "a" {
                return Err(amber_core::ai::AiError::new("DB_SCHEMA_DENIED", ""));
            }
            Ok(serde_json::from_value(json!({
                "connection":"c","schema":name,"server":"MySQL 8.0.36",
                "synced_at":1_800_000_000_000i64,"tables":[]
            }))
            .unwrap())
        }),
    );
    let partial = cli(&mut ui, &token, req);
    assert_eq!(partial["failed"], json!(["a"]));
    assert_eq!(partial["skipped"], json!([]));
    assert_eq!(partial["synced"], json!(["b", "c", "d", "e", "f"]));
    let row = amber_gpui::dbconn::get_connection(&saved, 1)
        .unwrap()
        .unwrap();
    assert_eq!(row["last_error"], "DB_SCHEMA_DENIED");
    assert!(row["last_sync_at"].is_number());
    let path = db.parent().unwrap().join("vault/erd/Local DB/b/schema.json");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let write_failed = cli(&mut ui, &token, json!({
        "cmd":"erd.sync", "connection":"Local DB", "schemas":["b","c","c","d","e","f"]
    }));
    assert_eq!(write_failed["failed"], json!(["b"]));
    assert_eq!(write_failed["synced"], json!(["c","d","e","f"]));
}

#[gpui_kit::test]
fn the_cli_lists_and_syncs_erd_schemas_through_the_app(cx: &mut TestAppContext) {
    let db = seeded("cli-erd", &[]);
    seed_erd(&db);
    let mut ui = open(cx, &db);
    // svc_shop 만 읽힌다, svc_empty 는 비밀번호가 틀렸다
    plug_db(
        &mut ui,
        FakeDb::new(|schema| {
            if schema != "svc_shop" {
                return Err(amber_core::ai::AiError::new("DB_AUTH", ""));
            }
            Ok(serde_json::from_value(serde_json::json!({
                "connection": "c", "schema": "svc_shop", "server": "MySQL 8.0.36",
                "synced_at": 1_800_000_000_000i64, "tables": []
            }))
            .unwrap())
        }),
    );
    let token = connect_cli(&mut ui, "test");
    let list = cli(&mut ui, &token, serde_json::json!({ "cmd": "erd.list" }));
    assert_eq!(list["ok"], true);
    assert_eq!(list["connections"][0]["name"], "Local DB");
    assert_eq!(
        list["connections"][0]["schemas"],
        serde_json::json!(["svc_shop", "svc_empty"]),
        "꺼 둔 스키마는 빠진다"
    );
    // 이름은 대소문자를 가리지 않는다 — 고른 스키마만 읽고 파일을 쓴다
    let one = cli(
        &mut ui,
        &token,
        serde_json::json!({ "cmd": "erd.sync", "connection": "local db", "schemas": ["svc_shop"] }),
    );
    assert_eq!(one["ok"], true, "{one}");
    assert_eq!(one["synced"], serde_json::json!(["svc_shop"]));
    let file = db
        .parent()
        .unwrap()
        .join("vault/erd/Local DB/svc_shop/schema.json");
    let snap =
        amber_gpui::schema_snapshot::parse_snapshot(&std::fs::read_to_string(&file).unwrap())
            .unwrap();
    assert_eq!(snap.synced_at, 1_800_000_000_000);
    // 스키마를 안 주면 켜 둔 전부 — 실패한 것은 not_synced 와 오류로
    let all = cli(
        &mut ui,
        &token,
        serde_json::json!({ "cmd": "erd.sync", "connection": "Local DB", "schemas": [] }),
    );
    assert_eq!(all["ok"], false);
    assert_eq!(all["not_synced"], serde_json::json!(["svc_empty"]));
    assert!(all["error"].is_string());
    // 잘못 부르면 아무것도 읽지 않고 이유를 돌려준다
    let off = cli(
        &mut ui,
        &token,
        serde_json::json!({ "cmd": "erd.sync", "connection": "Local DB", "schemas": ["svc_off"] }),
    );
    assert_eq!(off["ok"], false);
    assert!(off["error"].as_str().unwrap().contains("svc_off"));
    let none = cli(
        &mut ui,
        &token,
        serde_json::json!({ "cmd": "erd.sync", "connection": "nope", "schemas": [] }),
    );
    assert_eq!(none["ok"], false);
}

/// 연결 확인의 답 — 스키마 이름과 표 수
fn probe(schemas: &[(&str, i64)]) -> amber_core::dbconn::DbTestResult {
    amber_core::dbconn::DbTestResult {
        server: "MySQL 8.0.36".into(),
        latency_ms: 12,
        schemas: schemas
            .iter()
            .map(|(name, tables)| amber_core::dbconn::SchemaInfo {
                name: name.to_string(),
                tables: *tables,
                error: None,
            })
            .collect(),
    }
}

#[gpui_kit::test]
fn a_rejected_password_does_not_apply_the_edited_profile(cx: &mut TestAppContext) {
    let db = seeded("edit-keychain", &[]);
    seed_erd(&db);
    let saved = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    let mut ui = open(cx, &db);
    let fake = FakeDb::new(|_| Err(amber_core::ai::AiError::new("DB_REFUSED", "")));
    fake.secret_response
        .replace(Some(crate::erd_sync::ready(Err(
            amber_core::ai::AiError::new("KEYCHAIN_DENIED", ""),
        ))));
    plug_db(&mut ui, fake);
    click(&mut ui, "app.rail.erd");
    click(&mut ui, "erd-edit-c1");
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("Changed");
    click(&mut ui, "erd-conn-edit-signin");
    click(&mut ui, "erd-conn-change-pw");
    click(&mut ui, "erd-conn-password");
    ui.simulate_input("retry");
    click(&mut ui, "erd-conn-save");
    let row = || {
        amber_gpui::dbconn::get_connection(&saved, 1)
            .unwrap()
            .unwrap()
    };
    assert_eq!(row()["name"], "Local DB");
    assert_eq!(row()["last_error"], "KEYCHAIN_MISSING");
    assert!(ui.debug_bounds("erd-conn-password").is_some());
    click(&mut ui, "erd-conn-save");
    assert_eq!(row()["name"], "Changed");
    assert!(row()["last_error"].is_null());
    assert_eq!(
        amber_gpui::dbconn::list_connections(&saved).unwrap().len(),
        1
    );
}

#[gpui_kit::test]
fn a_new_profile_left_after_a_failed_undo_is_retried_in_place(cx: &mut TestAppContext) {
    let db = seeded("create-keychain", &[]);
    let saved = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    saved
        .conn
        .execute_batch(
            "CREATE TRIGGER keep_profile BEFORE DELETE ON db_connections
        BEGIN SELECT RAISE(ABORT, 'delete'); END;",
        )
        .unwrap();
    let mut ui = open(cx, &db);
    let mut fake = FakeDb::new(|_| Err(amber_core::ai::AiError::new("DB_REFUSED", "")));
    fake.test = Box::new(|_, _, _| Ok(probe(&[("svc_a", 1)])));
    fake.secret_response
        .replace(Some(crate::erd_sync::ready(Err(
            amber_core::ai::AiError::new("KEYCHAIN_DENIED", ""),
        ))));
    let calls = fake.secrets.clone();
    plug_db(&mut ui, fake);
    click(&mut ui, "app.rail.erd");
    click(&mut ui, "erd-connect");
    click(&mut ui, "erd-conn-path-password");
    click(&mut ui, "erd-conn-continue");
    click(&mut ui, "erd-conn-user");
    ui.simulate_input("reader");
    click(&mut ui, "erd-conn-password");
    ui.simulate_input("pw");
    click(&mut ui, "erd-conn-connect");
    click(&mut ui, "erd-conn-continue");
    ui.simulate_input("Shop DB");
    click(&mut ui, "erd-conn-save");
    let rows = || amber_gpui::dbconn::list_connections(&saved).unwrap();
    assert_eq!(rows()[0]["last_error"], "KEYCHAIN_MISSING");
    assert!(ui.update(|_, cx| {
        spike()
            .read(cx)
            .erd
            .conn
            .as_ref()
            .unwrap()
            .error
            .as_ref()
            .unwrap()
            .contains("Only the profile")
    }));
    click(&mut ui, "erd-conn-save");
    assert_eq!(rows().len(), 1);
    assert_eq!(calls.borrow()[0].0, calls.borrow()[1].0);
    assert!(ui.update(|_, cx| spike().read(cx).erd.conn.is_none()));
}

#[gpui_kit::test]
fn the_erd_connection_modal_tests_saves_and_edits(cx: &mut TestAppContext) {
    let db = seeded("erd-conn", &[]);
    let mut ui = open(cx, &db);
    still(&mut ui);
    let mut fake = FakeDb::new(|_| Err(amber_core::ai::AiError::new("DB_REFUSED", "")));
    fake.test = Box::new(|profile, password, _| {
        // 새 연결은 입력한 비밀번호로, 편집에서 안 바꿨으면 None(키체인에서 읽는다)
        assert_eq!(profile.username, "reader");
        assert!(password.is_none_or(|p| p == "pw"));
        Ok(probe(&[("svc_a", 3), ("svc_b", 0)]))
    });
    let secrets = fake.secrets.clone();
    plug_db(&mut ui, fake);
    click(&mut ui, "app.rail.erd");
    let state = |ui: &mut VisualTestContext| {
        ui.update(|_, cx| {
            let m = spike().read(cx).erd.conn.as_ref().map(|m| {
                (
                    m.step,
                    m.test.is_some(),
                    m.prefs
                        .iter()
                        .map(|p| (p.name.clone(), p.enabled))
                        .collect::<Vec<_>>(),
                )
            });
            m
        })
    };
    // 연결이 없으면 빈 화면의 [DB 연결] — 모달은 계정 방식 카드부터. 고르기 전엔 단계 판이 없다
    click(&mut ui, "erd-connect");
    assert!(ui.debug_bounds("erd-conn-host").is_none());
    click(&mut ui, "erd-conn-path-password");
    assert_eq!(state(&mut ui).unwrap().0, crate::erd_conn::Step::Where);
    click(&mut ui, "erd-conn-continue");
    assert_eq!(state(&mut ui).unwrap().0, crate::erd_conn::Step::SignIn);
    click(&mut ui, "erd-conn-user");
    ui.simulate_input("reader");
    click(&mut ui, "erd-conn-password");
    ui.simulate_input("pw");
    // [연결] = 확인. 붙으면 스키마 단계로 — 표가 있는 스키마만 켜 둔다
    click(&mut ui, "erd-conn-connect");
    let (step, tested, prefs) = state(&mut ui).unwrap();
    assert_eq!(step, crate::erd_conn::Step::Schemas);
    assert!(tested);
    assert_eq!(
        prefs,
        [("svc_a".to_string(), true), ("svc_b".to_string(), false)]
    );
    // 접속 정보를 고치면 확인을 버리고 스키마 단계를 닫는다. Enter = 그 단계의 다음
    click(&mut ui, "erd-conn-edit-where");
    click(&mut ui, "erd-conn-host");
    ui.simulate_input("x");
    assert!(!state(&mut ui).unwrap().1, "다시 확인하게 한다");
    assert!(ui.debug_bounds("erd-conn-edit-schemas").is_none());
    ui.simulate_keystrokes("backspace");
    ui.simulate_keystrokes("enter");
    assert_eq!(state(&mut ui).unwrap().0, crate::erd_conn::Step::SignIn);
    ui.simulate_keystrokes("enter");
    let (step, tested, _) = state(&mut ui).unwrap();
    assert_eq!(step, crate::erd_conn::Step::Schemas, "Enter = 연결");
    assert!(tested);
    click(&mut ui, "erd-conn-schema-svc_b");
    click(&mut ui, "erd-conn-continue");
    assert_eq!(state(&mut ui).unwrap().0, crate::erd_conn::Step::Name);
    ui.simulate_input("Shop DB");
    click(&mut ui, "erd-conn-save");
    erd_drawn(&mut ui);
    assert!(state(&mut ui).is_none(), "저장하면 닫힌다");
    let saved = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    let row = amber_gpui::dbconn::get_connection(&saved, 1)
        .unwrap()
        .unwrap();
    assert_eq!(row["name"], "Shop DB");
    assert_eq!(row["username"], "reader");
    assert_eq!(
        row["folder_path"],
        amber_gpui::dbconn::folder_name_for("Shop DB")
    );
    let enabled: Vec<bool> = row["schemas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["enabled"].as_bool().unwrap())
        .collect();
    assert_eq!(enabled, [true, true]);
    assert_eq!(
        secrets.borrow().clone(),
        [(
            row["ulid"].as_str().unwrap().to_string(),
            Some("pw".to_string())
        )],
        "비밀번호는 키체인으로만"
    );
    // 편집 — 이름 단계에서 연다. 비밀번호는 "키체인에 저장됨", 이름만 고쳐 저장하면 키체인은 건드리지 않는다
    click(&mut ui, "erd-edit-c1");
    assert_eq!(state(&mut ui).unwrap().0, crate::erd_conn::Step::Name);
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("Shop");
    click(&mut ui, "erd-conn-edit-signin");
    assert!(ui.debug_bounds("erd-conn-change-pw").is_some());
    click(&mut ui, "erd-conn-save");
    erd_drawn(&mut ui);
    let row = amber_gpui::dbconn::get_connection(&saved, 1)
        .unwrap()
        .unwrap();
    assert_eq!(row["name"], "Shop");
    assert_eq!(secrets.borrow().len(), 1);
    // 운영 연결 — 묻는 창 대신 이름 단계에 안내 한 줄. 이름을 비우면 환경 이름이 된다
    click(&mut ui, "erd-add-conn");
    click(&mut ui, "erd-conn-path-password");
    ui.simulate_keystrokes("enter");
    click(&mut ui, "erd-conn-user");
    ui.simulate_input("reader");
    click(&mut ui, "erd-conn-password");
    ui.simulate_input("pw");
    click(&mut ui, "erd-conn-connect");
    click(&mut ui, "erd-conn-continue");
    assert!(ui.debug_bounds("erd-conn-prod-note").is_none());
    click(&mut ui, "erd-conn-env-prod");
    assert!(ui.debug_bounds("erd-conn-prod-note").is_some());
    let name = ui.update(|_, cx| {
        let s = spike().read(cx);
        s.erd.conn.as_ref().unwrap().name_value(cx)
    });
    assert_eq!(name, amber_gpui::dbconn::env_label("prod"));
    ui.simulate_keystrokes("escape");
    discard_typed(&mut ui);
    assert!(state(&mut ui).is_none(), "Esc 로 닫는다");
}

#[gpui_kit::test]
fn disconnecting_and_cleaning_up_old_erds(cx: &mut TestAppContext) {
    let db = seeded("erd-disconnect", &[]);
    seed_erd(&db);
    let dir = db.parent().unwrap().to_path_buf();
    // 다이어그램 탭 시절 — svc_empty 의 스냅샷과 자동 생성 ERD 가 옛 자리에 남았다
    let old = dir.join("vault/diagrams/Local DB/svc_empty");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(
        old.join("schema.json"),
        r#"{"amber": 1, "schema": "svc_empty", "connection": "x", "server": "MySQL 8", "synced_at": 1, "tables": [], "fingerprint": "f"}"#,
    )
    .unwrap();
    std::fs::write(
        old.join("ERD.mmd"),
        "%% amber:db Local DB/svc_empty 2025\nerDiagram\n",
    )
    .unwrap();
    let mut ui = open_fixed(cx, &db);
    let fake = FakeDb::new(|_| Err(amber_core::ai::AiError::new("DB_REFUSED", "")));
    let secrets = fake.secrets.clone();
    plug_db(&mut ui, fake);
    click(&mut ui, "app.rail.erd");
    erd_drawn(&mut ui);
    // 스냅샷은 말없이 복사, 남은 것은 띠로 묻는다
    let copied = dir.join("vault/erd/Local DB/svc_empty/schema.json");
    assert!(copied.exists(), "옛 스냅샷을 ERD 저장소로");
    assert!(ui.debug_bounds("erd-legacy").is_some());
    click(&mut ui, "erd-legacy-trash");
    click(&mut ui, "erd-legacy-ok");
    assert!(ui.debug_bounds("erd-legacy").is_none());
    assert!(
        !dir.join("vault/diagrams/Local DB").exists(),
        "자동 생성물뿐이라 폴더째 휴지통으로"
    );
    assert!(copied.exists(), "옮겨 온 사본은 그대로");
    // 연결 끊기 — 확인하면 키체인, 행, 스냅샷 폴더가 사라진다
    click(&mut ui, "erd-disconnect-c1");
    click(&mut ui, "erd-disconnect-ok");
    erd_drawn(&mut ui);
    let saved = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    assert!(
        amber_gpui::dbconn::get_connection(&saved, 1)
            .unwrap()
            .is_none()
    );
    assert_eq!(secrets.borrow().len(), 1);
    assert!(secrets.borrow()[0].1.is_none(), "키체인에서 뺐다");
    assert!(!dir.join("vault/erd/Local DB").exists());
    assert!(dir.join(".trash").exists(), "휴지통으로(되돌릴 수 있다)");
    ui.update(|_, cx| {
        let s = spike().read(cx);
        assert!(s.erd.connections.as_ref().unwrap().is_empty());
        assert!(s.erd.selected.is_none());
    });
}

/// 리포트 설정 — 첫 설정을 마친 것으로, 수집 소스(gh, 세션)는 모두 끈다(시험이 바깥에 닿지 않게)
fn report_ready(db: &PathBuf) {
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    amber_gpui::report::save_report_config(
        &d,
        &amber_gpui::report::ReportConfig {
            onboarded: true,
            sources: serde_json::json!([
                { "id": "github", "enabled": false },
                { "id": "ai_sessions", "enabled": false }
            ]),
            github_path: String::new(),
            github_repos: Vec::new(),
            github_account: String::new(),
            sessions_claude: false,
            sessions_codex: false,
            mcp_picked: serde_json::json!([]),
            display_name: String::new(),
            context: String::new(),
        },
    )
    .unwrap();
}

/// 그 리포트 실행이 끝날 때까지(실제 시간)
fn wait_report(ui: &mut VisualTestContext, key: &str) {
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        ui.executor()
            .advance_clock(std::time::Duration::from_millis(150));
        ui.run_until_parked();
        if !ui.update(|_, cx| spike().read(cx).reports.runs.running(key)) {
            return;
        }
    }
    panic!("리포트가 끝나지 않았다");
}

fn report_phase(ui: &mut VisualTestContext, key: &str) -> Option<crate::report_run::Phase> {
    ui.update(|_, cx| spike().read(cx).reports.runs.get(key).map(|r| r.phase))
}

#[gpui_kit::test]
fn report_trash_failure_keeps_the_file_available(_cx: &mut TestAppContext) {
    use amber_gpui::report::{Period, RemoveError};
    let db = seeded("report-trash-failure", &[]);
    let d = Db::open(db.to_str().unwrap(), Clock::Fixed(Default::default())).unwrap();
    let week = Period::Weekly(DATE);
    week.save_generated(&d, "body", "[]".into(), None, "model".into(), None)
        .unwrap()
        .unwrap();
    std::fs::write(d.at(".trash"), "blocked").unwrap();
    assert!(matches!(week.remove(&d), Err(RemoveError::FileLeft(_))));
    let saved = week.load(&d).unwrap().unwrap();
    assert_eq!(saved.body, "body");
    assert!(saved.row.is_none());

    week.save_generated(&d, "legacy", "[]".into(), None, "model".into(), None)
        .unwrap()
        .unwrap();
    let file = amber_gpui::report::weekly_report_path_for(DATE);
    std::fs::rename(d.at(&format!("vault/{file}")), d.at("vault/reports/old.md")).unwrap();
    d.execute("UPDATE weekly_reports SET file_path = 'reports/old.md'", &[]).unwrap();
    assert!(matches!(week.remove(&d), Err(RemoveError::Record(_))));
    let kept = week.load(&d).unwrap().unwrap();
    assert!(kept.row.is_some());
    assert_eq!(kept.body, "legacy");
    std::fs::remove_file(d.at(".trash")).unwrap();
    assert!(week.remove(&d).is_ok());
    assert!(week.load(&d).unwrap().is_none());
}

#[gpui_kit::test]
fn a_report_without_metadata_reopens_and_feeds_the_week(cx: &mut TestAppContext) {
    use amber_gpui::report::{self, Period};
    let db = seeded("report-missing-row", &[]);
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    let daily = Period::Daily(DATE);
    let save = |body: &str| daily.save_generated(&d, body, "[]".into(), None, "model".into(), None);
    d.conn
        .execute_batch(
            "CREATE TRIGGER fail_meta BEFORE INSERT ON daily_reports
        BEGIN SELECT RAISE(ABORT, 'metadata'); END;",
        )
        .unwrap();
    assert!(save("original").unwrap().is_none());
    assert!(save("cannot replace").is_err());
    let mut ui = open(cx, &db);
    ui.update(|_, cx| {
        let saved = spike().read(cx).reports.panel.loaded.as_ref().unwrap();
        assert!(saved.row.is_none());
        assert_eq!(saved.body, "original");
    });
    let week = report::load_week_sources(&d, &amber_gpui::dates::week_start_of(DATE));
    assert_eq!(
        week.iter()
            .find(|day| day.date == DATE)
            .unwrap()
            .body
            .as_deref(),
        Some("original")
    );
    d.conn.execute_batch("DROP TRIGGER fail_meta").unwrap();
    save("indexed").unwrap().unwrap();
    d.conn
        .execute_batch(
            "CREATE TRIGGER fail_edit BEFORE UPDATE ON daily_reports
        BEGIN SELECT RAISE(ABORT, 'metadata'); END;",
        )
        .unwrap();
    assert!(save("stale").is_err());
    let saved = daily.load(&d).unwrap().unwrap();
    assert_eq!(saved.body, "indexed");
    assert!(saved.row.is_some());
}

#[gpui_kit::test]
fn generating_a_daily_report_saves_the_file_and_row_then_edits_with_cmd_s(cx: &mut TestAppContext) {
    let db = seeded("report-gen", &[("Ship the report panel", None)]);
    let dir = db.parent().unwrap().to_path_buf();
    let mut reply = String::from("## 오늘 한 일\n\n");
    for i in 0..60 {
        reply.push_str(&format!("- line {i}\n"));
    }
    let bin = fake_claude_stream(&dir, &[], &reply, 0);
    connect_fake(&db, &bin);
    report_ready(&db);
    let mut ui = open(cx, &db);
    assert!(
        ui.debug_bounds("report").is_some(),
        "할 일 아래 리포트 카드"
    );
    click(&mut ui, "report-generate");
    wait_report(&mut ui, DATE);
    assert_eq!(
        report_phase(&mut ui, DATE),
        Some(crate::report_run::Phase::Done)
    );
    let sent = std::fs::read_to_string(dir.join("fake-claude.in")).unwrap();
    assert!(
        sent.contains("Ship the report panel"),
        "할 일이 재료로: {sent}"
    );
    let file = dir.join(format!("vault/reports/{DATE}.md"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), reply.trim());
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        let row = amber_gpui::report::get_report(&d, DATE).unwrap().unwrap();
        assert_eq!(row["provider"], "claude");
        assert_eq!(row["sources_json"], "[]", "끈 소스는 걷지 않는다");
        assert_eq!(row["file_path"], format!("reports/{DATE}.md"));
    }
    assert!(ui.debug_bounds("report-body").is_some());
    ui.update(|_, cx| {
        assert!(
            !spike().read(cx).reports.rail_done,
            "보고 있는 탭이라 완료 점 없음"
        )
    });

    // 리포트 위에서 아래로 굴리면 할 일 카드가 접혀 리포트만 남는다(타임테이블 기둥과 같은 접기)
    let at = bounds(&mut ui, "report-scroll").center();
    ui.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.), px(-60.))),
        ..Default::default()
    });
    ui.run_until_parked();
    let fold = ui.update(|_, cx| spike().read(cx).reports.panel.stack.fold);
    assert!(fold, "리포트만 남는다");
    ui.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.), px(200.))),
        ..Default::default()
    });
    ui.run_until_parked();
    let fold = ui.update(|_, cx| spike().read(cx).reports.panel.stack.fold);
    assert!(!fold, "리포트가 맨 위면 할 일 카드가 내려온다");

    // 직접 고쳐 ⌘S — 본문 파일만 다시 쓴다
    click(&mut ui, "report-edit");
    assert!(
        ui.debug_bounds("report-preview").is_some(),
        "원문 | 미리보기"
    );
    assert!(
        ui.debug_bounds("report-regen").is_none(),
        "편집 중엔 다시 생성을 감춘다"
    );
    ui.simulate_input("EDITED");
    ui.simulate_keystrokes("cmd-s");
    ui.run_until_parked();
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(saved.contains("EDITED") && saved != reply.trim(), "{saved}");
    assert!(ui.debug_bounds("report-saved").is_some());
    assert!(ui.debug_bounds("report-preview").is_none());
    ui.update(|_, cx| {
        let s = spike().read(cx);
        assert!(
            s.reports.runs.get(DATE).is_none(),
            "저장 뒤로는 파일이 정본"
        );
        assert_eq!(s.reports.panel.loaded.as_ref().unwrap().body, saved);
    });
}

fn pump_daily_report(ui: &mut VisualTestContext, seq: u64, stream: &str) {
    use crate::report_run::Live;
    ui.update(|_, cx| {
        spike().update(cx, |s, cx| {
            let live = Live {
                stream: stream.into(),
                streaming: true,
                changed: true,
                ..Live::default()
            };
            assert!(s.reports.runs.pump(DATE, seq, &live, "k"));
            cx.notify();
        })
    });
    ui.run_until_parked();
}

#[gpui_kit::test]
fn a_daily_report_uses_the_compact_view_only_while_text_is_visible(cx: &mut TestAppContext) {
    use crate::report_run::{Chip, ChipStatus, End, Phase};
    let db = seeded("report-loading", &[]);
    let mut ui = open(cx, &db);
    still(&mut ui);
    ui.update(|_, cx| theme::apply(Some("light"), WindowAppearance::Light, cx));
    let seq = ui.update(|_, cx| {
        spike().update(cx, |s, cx| {
            let todos = Chip {
                id: "todos".into(),
                status: ChipStatus::Ok,
                items: 1,
                error: None,
            };
            let seq = s
                .reports
                .runs
                .begin(DATE, Phase::Collecting, vec![todos])
                .unwrap();
            cx.notify();
            seq
        })
    });
    ui.run_until_parked();
    assert!(ui.debug_bounds("report-chip-todos").is_some());
    assert!(ui.debug_bounds("report-thinking").is_none());
    assert!(ui.debug_bounds("report-sources").is_none());
    click(&mut ui, "report-stop");
    assert_eq!(report_phase(&mut ui, DATE), Some(Phase::Collecting));

    for text in ["", "Slack 확인 중", "Slack 확인 중# "] {
        pump_daily_report(&mut ui, seq, text);
        assert!(ui.debug_bounds("report-chip-todos").is_some());
        assert!(ui.debug_bounds("report-thinking").is_some());
        assert!(ui.debug_bounds("report-sources").is_none());
        assert!(ui.debug_bounds("report-stream").is_none());
    }
    pump_daily_report(&mut ui, seq, "Slack 확인 중# 오");
    assert!(ui.debug_bounds("report-thinking").is_none());
    assert!(ui.debug_bounds("report-chip-todos").is_none());
    assert!(ui.debug_bounds("report-stream").is_some());
    click(&mut ui, "report-sources");
    assert!(ui.debug_bounds("report-source-list").is_some());
    ui.update(|_, cx| {
        spike().update(cx, |s, cx| {
            let done = End::Done {
                body: "# 오늘 요약\n완료".into(),
                report: Some(Default::default()),
            };
            assert!(s.reports.runs.finish(DATE, seq, done));
            cx.notify();
        })
    });
    ui.run_until_parked();
    assert!(ui.debug_bounds("report-source-list").is_none());
    assert!(ui.debug_bounds("report-sources").is_none());
    assert!(ui.debug_bounds("report-stream").is_none());
    assert!(ui.debug_bounds("report-stop").is_none());
    assert!(ui.debug_bounds("report-body").is_some());
    assert!(ui.debug_bounds("report-meta").is_some());
}

#[gpui_kit::test]
fn a_streaming_report_follows_new_lines_only_at_the_bottom(cx: &mut TestAppContext) {
    use crate::report_run::Phase;
    let db = seeded("report-scroll", &[]);
    let mut ui = open(cx, &db);
    let seq = ui.update(|_, cx| {
        spike().update(cx, |s, _| {
            s.reports
                .runs
                .begin(DATE, Phase::Streaming, vec![])
                .unwrap()
        })
    });
    let mut body = format!("Slack 확인 중# 오늘 요약\n{}", "한 줄\n".repeat(80));
    pump_daily_report(&mut ui, seq, &body);
    let scroll = ui.update(|_, cx| spike().read(cx).reports.panel.stack.report.clone());
    assert!(scroll.max_offset().y > px(100.));
    assert!((scroll.offset().y + scroll.max_offset().y).abs() < px(2.));
    scroll.set_offset(point(px(0.), px(-80.)));
    body.push_str("다음 줄\n");
    pump_daily_report(&mut ui, seq, &body);
    assert_eq!(scroll.offset().y, px(-80.));
}

#[gpui_kit::test]
fn a_stopped_regeneration_keeps_the_previous_report(cx: &mut TestAppContext) {
    let db = seeded("report-stop", &[("x", None)]);
    let dir = db.parent().unwrap().to_path_buf();
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        let rel = amber_gpui::report::write_report_file(&d, DATE, "# OLD\n").unwrap();
        amber_gpui::report::upsert_report(
            &d,
            &amber_gpui::report::ReportRow {
                date: DATE.into(),
                file_path: rel,
                sources_json: "[]".into(),
                provider: Some("claude".into()),
                model: Some("m".into()),
                duration_ms: None,
            },
        )
        .unwrap();
    }
    let bin = fake_claude_stream(&dir, &[], "# NEW", 8);
    connect_fake(&db, &bin);
    report_ready(&db);
    let mut ui = open(cx, &db);
    assert!(ui.debug_bounds("report-body").is_some(), "디스크의 리포트");
    click(&mut ui, "report-regen");
    click(&mut ui, "report-ask-regen");
    // 첫 글 조각이 오길 기다린다('흐름'으로 넘어간 직후엔 글 없이 고리가 돈다)
    for _ in 0..60 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        ui.executor()
            .advance_clock(std::time::Duration::from_millis(150));
        ui.run_until_parked();
        let streamed = ui.update(|_, cx| {
            spike()
                .read(cx)
                .reports
                .runs
                .get(DATE)
                .is_some_and(|r| !r.stream.is_empty())
        });
        if streamed {
            break;
        }
    }
    assert_eq!(
        report_phase(&mut ui, DATE),
        Some(crate::report_run::Phase::Streaming)
    );
    assert!(ui.debug_bounds("report-stream").is_some(), "흐르는 글");
    assert!(ui.debug_bounds("report-source-list").is_none());
    click(&mut ui, "report-sources");
    assert!(ui.debug_bounds("report-source-list").is_some());
    assert!(ui.debug_bounds("report-chip-todos").is_some());
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(ui.debug_bounds("report-source-list").is_none());
    assert!(ui.debug_bounds("report-stream").is_some());
    click(&mut ui, "report-sources");
    click(&mut ui, "report-stop");
    assert!(ui.debug_bounds("report-source-list").is_none());
    wait_report(&mut ui, DATE);
    assert_eq!(
        report_phase(&mut ui, DATE),
        Some(crate::report_run::Phase::Stopped)
    );
    assert!(
        ui.debug_bounds("report-failed-close").is_some(),
        "중단 후 직전 리포트 보존을 알린다"
    );
    assert!(
        ui.debug_bounds("report-body").is_some(),
        "직전 리포트는 그대로"
    );
    click(&mut ui, "report-failed-close");
    assert_eq!(report_phase(&mut ui, DATE), None);
    assert!(ui.debug_bounds("report-body").is_some());
    let file = dir.join(format!("vault/reports/{DATE}.md"));
    assert_eq!(std::fs::read_to_string(file).unwrap(), "# OLD\n");
}

#[gpui_kit::test]
fn the_weekly_report_is_built_from_that_weeks_daily_reports(cx: &mut TestAppContext) {
    let db = seeded("report-week", &[]);
    let dir = db.parent().unwrap().to_path_buf();
    let prev = amber_gpui::dates::shift_day(DATE, -1);
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        amber_gpui::report::write_report_file(&d, &prev, "- wed work\n").unwrap();
        amber_gpui::report::write_report_file(&d, DATE, "- thu work\n").unwrap();
    }
    let bin = fake_claude_stream(&dir, &[], "이번 주\n  ㄴ 둘", 0);
    connect_fake(&db, &bin);
    report_ready(&db);
    let mut ui = open(cx, &db);
    click(&mut ui, "unit-week");
    assert!(ui.debug_bounds("report-weekly").is_some());
    click(&mut ui, "report-generate");
    let week = amber_gpui::dates::week_start_of(DATE);
    let key = crate::report_run::weekly_key(&week);
    wait_report(&mut ui, &key);
    assert_eq!(
        report_phase(&mut ui, &key),
        Some(crate::report_run::Phase::Done)
    );
    let sent = std::fs::read_to_string(dir.join("fake-claude.in")).unwrap();
    assert!(
        sent.contains("wed work") && sent.contains("thu work"),
        "{sent}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join(format!("vault/reports/{week}-week.md"))).unwrap(),
        "이번 주\n  ㄴ 둘"
    );
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    let row = amber_gpui::report::get_weekly_report(&d, &week)
        .unwrap()
        .unwrap();
    assert_eq!(row["sources_json"], format!(r#"["{prev}","{DATE}"]"#));
    assert!(ui.debug_bounds("report-week-body").is_some());
    // 일간 점은 주간 실행을 세지 않는다
    ui.update(|_, cx| assert!(spike().read(cx).reports.runs.running_dates().is_empty()));
}

fn report_cfg(db: &PathBuf) -> serde_json::Value {
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    amber_gpui::report::load_report_config(&d).unwrap()
}

/// 설정 › 데일리 리포트 — 칸이 보이면 첫 게이트가 열리고, 바꾸는 즉시 저장된다(가짜 감지라 사용자의 gh, claude 에 닿지 않는다)
#[gpui_kit::test]
fn report_settings_save_on_every_change(cx: &mut TestAppContext) {
    use crate::report_probe::{Account, Fake, GhState, Server, Tools};
    let db = seeded("report-settings", &[]);
    let dir = db.parent().unwrap().to_path_buf();
    connect_fake(&db, &fake_claude(&dir, "x"));
    assert_eq!(report_cfg(&db)["onboarded"], false);
    let mut ui = open(cx, &db);
    still(&mut ui);
    ui.update(|_, cx| {
        spike().update(cx, |s, _| {
            s.settings.probe = std::rc::Rc::new(Fake {
                tools: Tools {
                    gh: Some(("/opt/homebrew/bin/gh".into(), "gh version 2.83.0".into())),
                    claude_sessions: true,
                    codex_sessions: false,
                },
                accounts: vec![
                    Account {
                        login: "me".into(),
                        active: true,
                    },
                    Account {
                        login: "work".into(),
                        active: false,
                    },
                ],
                gh: GhState {
                    ok: true,
                    login: Some("me".into()),
                    ..GhState::default()
                },
                servers: vec![
                    Server {
                        name: "slack".into(),
                        connected: true,
                        status: "connected".into(),
                        transport: "http".into(),
                    },
                    Server {
                        name: "notion".into(),
                        connected: false,
                        status: "needs_auth".into(),
                        transport: "http".into(),
                    },
                ],
                ..Fake::default()
            })
        })
    });
    click(&mut ui, "app.rail.settings");
    assert!(ui.debug_bounds("set-tab-ai").is_some(), "열면 AI 칸부터");
    click(&mut ui, "set-tab-report");
    assert!(ui.debug_bounds("rep-settings").is_some());
    assert_eq!(
        report_cfg(&db)["onboarded"],
        true,
        "이 칸을 보면 첫 게이트가 열린다"
    );
    assert!(ui.debug_bounds("rep-status-github").is_some());
    ui.update(|_, cx| {
        let s = spike().read(cx);
        let r = s.settings.rep.as_ref().unwrap();
        assert_eq!(
            r.gh.as_ref().map(|g| g.ok),
            Some(true),
            "감지 → 계정 → 준비 상태"
        );
        assert_eq!(r.accounts.as_ref().map(Vec::len), Some(2));
        assert_eq!(r.mcp.as_ref().map(Vec::len), Some(2));
    });
    // 감지한 서버 목록은 캐시에 남는다(다음에 열 때 바로 보인다)
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        let cache = amber_gpui::report::load_mcp_cache(&d).unwrap();
        assert_eq!(cache[0]["name"], "slack");
    }
    // GitHub 끄기 → 순위가 AI 세션으로
    click(&mut ui, "rep-on-github");
    let c = report_cfg(&db);
    assert_eq!(c["sources"][0]["id"], "github");
    assert_eq!(c["sources"][0]["enabled"], false);
    // AI 세션 펼쳐 Codex 끄기
    click(&mut ui, "rep-expand-ai_sessions");
    click(&mut ui, "rep-sess-codex");
    assert_eq!(report_cfg(&db)["sessionsCodex"], false);
    // 연결된 서버만 고를 수 있다
    click(&mut ui, "rep-mcp-1");
    assert_eq!(report_cfg(&db)["mcpPicked"], serde_json::json!([]));
    click(&mut ui, "rep-mcp-0");
    assert_eq!(report_cfg(&db)["mcpPicked"], serde_json::json!(["slack"]));
    // 주간 이름 — 판 맨 아래라 굴려서 보이게 한다
    let pane = bounds(&mut ui, "set-pane");
    ui.simulate_event(ScrollEvent {
        position: pane.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-3000.))),
        ..Default::default()
    });
    ui.run_until_parked();
    click(&mut ui, "rep-name");
    ui.simulate_input("Jun");
    ui.run_until_parked();
    assert_eq!(report_cfg(&db)["displayName"], "Jun");
    // Esc 로 닫는다(친 게 있어 먼저 묻는다)
    ui.simulate_keystrokes("escape");
    discard_typed(&mut ui);
    assert!(ui.debug_bounds("rep-settings").is_none());
}

#[gpui_kit::test]
fn dragging_a_source_row_changes_its_rank(cx: &mut TestAppContext) {
    let db = seeded("report-rank", &[]);
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.settings");
    click(&mut ui, "set-tab-report");
    let gh = bounds(&mut ui, "rep-src-github");
    let sess = bounds(&mut ui, "rep-src-ai_sessions");
    let grip = bounds(&mut ui, "rep-grip-github").center();
    ui.simulate_mouse_down(grip, MouseButton::Left, Modifiers::none());
    ui.run_until_parked();
    ui.simulate_mouse_move(
        point(grip.x, sess.center().y),
        Some(MouseButton::Left),
        Modifiers::none(),
    );
    ui.run_until_parked();
    ui.simulate_mouse_up(
        point(grip.x, sess.center().y),
        MouseButton::Left,
        Modifiers::none(),
    );
    ui.run_until_parked();
    let c = report_cfg(&db);
    assert_eq!(
        c["sources"][0]["id"], "ai_sessions",
        "끌어 놓으면 순서가 바뀌고 저장된다"
    );
    assert_eq!(c["sources"][1]["id"], "github");
    assert!(gh.top() < sess.top());
}

#[gpui_kit::test]
fn generating_without_an_ai_connection_opens_settings(cx: &mut TestAppContext) {
    let db = seeded("report-gate", &[("x", None)]);
    let mut ui = open(cx, &db);
    click(&mut ui, "report-generate");
    assert!(
        ui.debug_bounds("set-tab-ai").is_some(),
        "연결이 없으면 설정부터"
    );
    ui.update(|_, cx| assert!(spike().read(cx).reports.runs.get(DATE).is_none()));
}

#[gpui_kit::test]
fn escape_asks_before_dropping_what_was_typed(cx: &mut TestAppContext) {
    let db = seeded("close-dirty", &[]);
    vault_note(&db, "Inbox.md", "# Inbox\n");
    let mut ui = open(cx, &db);
    let search_q = |ui: &mut VisualTestContext| {
        ui.update(|_, cx| {
            spike()
                .read(cx)
                .search
                .as_ref()
                .map(|s| s.input.read(cx).value().to_string())
        })
    };
    // 치지 않았으면 바로 닫는다
    ui.simulate_keystrokes("cmd-k");
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert_eq!(search_q(&mut ui), None);
    assert!(ui.debug_bounds("dirty-keep").is_none());
    // 쳤으면 묻는다 — 확인 창의 Esc 는 계속 편집(그 칸으로 돌아가 이어 친다)
    ui.simulate_keystrokes("cmd-k");
    ui.simulate_input("lo");
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(ui.debug_bounds("dirty-keep").is_some());
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(ui.debug_bounds("dirty-keep").is_none());
    ui.simulate_input("g");
    ui.run_until_parked();
    assert_eq!(search_q(&mut ui).as_deref(), Some("log"));
    // 한 번 쳤으면 닫을 때까지 — 지워도 묻는다
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_keystrokes("backspace");
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(ui.debug_bounds("dirty-keep").is_some());
    click(&mut ui, "dirty-keep");
    assert_eq!(search_q(&mut ui).as_deref(), Some(""));
    ui.simulate_keystrokes("escape");
    discard_typed(&mut ui);
    assert_eq!(search_q(&mut ui), None);
    // 다시 열면 처음부터 센다
    ui.simulate_keystrokes("cmd-k");
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert_eq!(search_q(&mut ui), None);
    // 이름 창도 같다
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "notes-new-note");
    ui.simulate_input("Draft");
    ui.simulate_keystrokes("escape");
    discard_typed(&mut ui);
    assert!(ui.update(|_, cx| spike().read(cx).notes.names.is_none()));
}

#[gpui_kit::test]
fn quick_search_cannot_open_a_hit_from_the_previous_query(cx: &mut TestAppContext) {
    let db = seeded("search-replace", &[]);
    vault_note(&db, "Log.md", "# Log");
    vault_note(&db, "Invoice.md", "# Invoice");
    let mut ui = open_fixed(cx, &db);
    still(&mut ui);
    ui.simulate_keystrokes("cmd-k");
    ui.simulate_input("Log");
    ui.executor()
        .advance_clock(std::time::Duration::from_millis(250));
    ui.run_until_parked();
    assert!(ui.debug_bounds("search-hit-0").is_some());
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("Invoice");
    ui.run_until_parked();
    assert!(ui.debug_bounds("search-hit-0").is_none());
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    assert!(ui.debug_bounds("search-input").is_some());
    ui.executor()
        .advance_clock(std::time::Duration::from_millis(250));
    ui.run_until_parked();
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    ui.update(|_, cx| {
        assert_eq!(
            spike().read(cx).notes.selected.as_deref(),
            Some("Invoice.md")
        )
    });
}

#[gpui_kit::test]
fn copy_feedback_expires_from_the_last_click_and_resets_on_open(cx: &mut TestAppContext) {
    let db = seeded("copy-expiry", &[]);
    vault_note(&db, "First.md", "# First");
    vault_note(&db, "Second.md", "# Second");
    let mut ui = open_fixed(cx, &db);
    still(&mut ui);
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-First.md");
    for active in [true, true, false] {
        if active {
            click(&mut ui, "note-copy");
        }
        ui.executor()
            .advance_clock(std::time::Duration::from_millis(1000));
        ui.run_until_parked();
        ui.update(|_, cx| assert_eq!(spike().read(cx).notes.copied.is_some(), active));
    }
    click(&mut ui, "note-copy");
    click(&mut ui, "tree-Second.md");
    ui.update(|_, cx| assert!(spike().read(cx).notes.copied.is_none()));
}

#[gpui_kit::test]
fn quick_search_finds_across_kinds_and_shortcuts_switch_tabs(cx: &mut TestAppContext) {
    let db = seeded("quick-search", &[]);
    vault_note(&db, "Eng/Log.md", "# Log\n\nwrite-ahead log\n");
    vault_diagram(&db, "log.mmd", "flowchart LR\n  log --> disk\n");
    let mut ui = open(cx, &db);
    // ⌘2 = 노트, ⌘, = 설정(모달이 떠 있으면 탭 단축키는 양보)
    ui.simulate_keystrokes("cmd-2");
    ui.update(|_, cx| assert!(spike().read(cx).section == crate::Section::Notes));
    ui.simulate_keystrokes("cmd-,");
    assert!(ui.debug_bounds("set-tab-ai").is_some());
    ui.simulate_keystrokes("cmd-1");
    ui.update(|_, cx| {
        assert!(
            spike().read(cx).section == crate::Section::Notes,
            "모달 중엔 양보"
        )
    });
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    // ⌘K — 노트가 먼저, 다이어그램이 다음
    ui.simulate_keystrokes("cmd-k");
    assert!(ui.debug_bounds("search-input").is_some());
    ui.simulate_input("log");
    ui.executor()
        .advance_clock(std::time::Duration::from_millis(250));
    ui.run_until_parked();
    assert!(ui.debug_bounds("search-hit-1").is_some());
    ui.simulate_keystrokes("down");
    ui.update(|_, cx| assert_eq!(spike().read(cx).search.as_ref().unwrap().idx, 1));
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    ui.update(|_, cx| {
        let s = spike().read(cx);
        assert!(s.search.is_none());
        assert!(s.section == crate::Section::Diagrams);
        assert_eq!(s.diagrams.selected.as_deref(), Some("log.mmd"));
    });
    // 다시 ⌘P → 노트를 누르면 노트 탭에서 그 노트
    ui.simulate_keystrokes("cmd-p");
    ui.update(|_, cx| assert!(spike().read(cx).search.is_some(), "⌘P 가 열린다"));
    ui.simulate_input("write");
    ui.executor()
        .advance_clock(std::time::Duration::from_millis(250));
    ui.run_until_parked();
    click(&mut ui, "search-hit-0");
    ui.update(|_, cx| {
        let s = spike().read(cx);
        assert!(s.section == crate::Section::Notes);
        assert_eq!(s.notes.selected.as_deref(), Some("Eng/Log.md"));
    });
}

fn ai_fake() -> crate::report_probe::Fake {
    use crate::report_probe::{Auth, Cli, Fake};
    Fake {
        clis: vec![
            Cli {
                id: "claude".into(),
                name: "Claude Code".into(),
                path: "/opt/homebrew/bin/claude".into(),
                version: "2.1.280 (Claude Code)".into(),
            },
            Cli {
                id: "codex".into(),
                name: "OpenAI Codex CLI".into(),
                path: "/opt/homebrew/bin/codex".into(),
                version: "codex-cli 0.153.4".into(),
            },
        ],
        auth: Some(Auth {
            supported: true,
            logged_in: Some(true),
        }),
        version: Some("2.1.280".into()),
        ..Fake::default()
    }
}

#[gpui_kit::test]
fn the_ai_tab_picks_a_cli_and_saves_on_save(cx: &mut TestAppContext) {
    let db = seeded("settings-ai", &[]);
    let mut ui = open(cx, &db);
    still(&mut ui);
    ui.update(|_, cx| spike().update(cx, |s, _| s.settings.probe = std::rc::Rc::new(ai_fake())));
    click(&mut ui, "app.rail.settings");
    assert!(
        ui.debug_bounds("set-ai-card-claude").is_some(),
        "감지한 CLI 카드"
    );
    click(&mut ui, "set-ai-card-codex");
    assert!(
        ui.debug_bounds("set-ai-login-again").is_some(),
        "로그인됨 → 다시 로그인"
    );
    // 연결 시험
    click(&mut ui, "set-ai-more");
    click(&mut ui, "set-ai-test");
    assert!(ui.debug_bounds("set-ai-test-result").is_some());
    // 모델 — 고르기 판을 열었다 닫고, '직접 입력…'을 고른 것과 같은 상태로
    click(&mut ui, "set-ai-model");
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    ui.update(|_, cx| {
        spike().update(cx, |s, cx| {
            if let Some(a) = s.settings.ai.as_mut() {
                assert!(!a.model_open_for_test(), "Esc 는 고르기 판부터 닫는다");
                a.custom = true;
                a.model.clear();
            }
            cx.notify();
        })
    });
    let pane = bounds(&mut ui, "set-pane");
    ui.simulate_event(ScrollEvent {
        position: pane.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-3000.))),
        ..Default::default()
    });
    ui.run_until_parked();
    click(&mut ui, "set-ai-model-custom");
    ui.simulate_input("gpt-7");
    ui.run_until_parked();
    ui.update(|_, cx| {
        assert_eq!(
            spike().read(cx).settings.ai.as_ref().unwrap().model,
            "gpt-7",
            "직접 입력"
        );
    });
    // 직접 입력과 값 변경이 겹쳐도 확인은 한 번만 한다.
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(
        ui.debug_bounds("set-unsaved-keep").is_some(),
        "저장 안 한 변경"
    );
    click(&mut ui, "set-unsaved-keep");
    click(&mut ui, "set-save");
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    let c = amber_gpui::ai_config::load_config(&d).unwrap();
    assert_eq!(c.provider.as_deref(), Some("codex"));
    assert_eq!(c.cli_path, "/opt/homebrew/bin/codex");
    assert_eq!(c.model, "gpt-7");
    assert!(c.onboarded);
    assert!(ui.debug_bounds("set-tab-ai").is_none(), "저장하면 닫힌다");
}

#[gpui_kit::test]
fn the_appearance_tab_applies_theme_now_and_asks_before_language(cx: &mut TestAppContext) {
    let db = seeded("settings-look", &[]);
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.settings");
    click(&mut ui, "set-tab-appearance");
    ui.update(|window, cx| {
        spike().update(cx, |s, cx| s.set_theme_pref("light", window, cx));
    });
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    assert_eq!(
        amber_gpui::prefs::get(&d, "til.theme").as_deref(),
        Some("light")
    );
    ui.update(|_, cx| assert!(!crate::theme::Tokens::get(cx).dark, "바로 바뀐다"));
    // 언어는 묻는다 — 취소하면 그대로, 바꾸면 저장(앱을 다시 띄워 적용)
    let other = if amber_gpui::i18n::is_ko() {
        "en"
    } else {
        "ko"
    };
    ui.update(|_, cx| {
        spike().update(cx, |s, cx| {
            s.settings.lang_pending = Some(other);
            cx.notify();
        })
    });
    click(&mut ui, "set-lang-cancel");
    assert_eq!(amber_gpui::prefs::get(&d, "amber.lang"), None);
    ui.update(|_, cx| {
        spike().update(cx, |s, cx| {
            s.settings.lang_pending = Some(other);
            cx.notify();
        })
    });
    click(&mut ui, "set-lang-apply");
    assert_eq!(
        amber_gpui::prefs::get(&d, "amber.lang").as_deref(),
        Some(other)
    );
}

#[gpui_kit::test]
fn settings_keep_drafts_on_write_failure_and_reject_invalid_prompts(cx: &mut TestAppContext) {
    let db = seeded("draft-failure", &[]);
    let mut ui = open(cx, &db);
    still(&mut ui);
    let run = |ui: &mut VisualTestContext, sql: &str| {
        ui.update(|_, cx| spike().read(cx).db.conn.execute_batch(sql).unwrap());
    };
    ui.update(|_, cx| spike().update(cx, |s, _| s.settings.probe = std::rc::Rc::new(ai_fake())));
    click(&mut ui, "app.rail.settings");
    click(&mut ui, "set-ai-card-codex");
    click(&mut ui, "set-tab-prompts");
    click(&mut ui, "set-prompt-new");
    click(&mut ui, "set-prompt-text");
    ui.simulate_input("draft");
    run(&mut ui, "PRAGMA query_only=ON");
    click(&mut ui, "set-prompt-save");
    assert!(ui.debug_bounds("prompt-save-failed").is_some());
    run(&mut ui, "PRAGMA query_only=OFF");
    click(&mut ui, "set-prompt-save");
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    assert_eq!(crate::note_ai_view::load_prompts(&d)[0].text, "draft");
    click(&mut ui, "set-prompt-new");
    click(&mut ui, "set-prompt-text");
    ui.simulate_input("other");
    amber_gpui::concepts::set_setting(&d, "note_ai_prompts", "[{}]").unwrap();
    click(&mut ui, "set-prompt-save");
    assert!(ui.debug_bounds("prompt-save-failed").is_some());
    assert_eq!(
        amber_gpui::prefs::get(&d, "note_ai_prompts").unwrap(),
        "[{}]"
    );
    click(&mut ui, "set-prompt-cancel");
    assert!(ui.debug_bounds("prompt-load-failed").is_some());
    run(
        &mut ui,
        "CREATE TEMP TRIGGER deny BEFORE INSERT ON settings WHEN new.key='ai_onboarded' BEGIN SELECT RAISE(ABORT, 'busy'); END;",
    );
    click(&mut ui, "set-save");
    assert!(ui.debug_bounds("set-save-error").is_some());
    assert!(
        amber_gpui::ai_config::load_config(&d)
            .unwrap()
            .provider
            .is_none()
    );
    run(&mut ui, "DROP TRIGGER deny");
    click(&mut ui, "set-save");
    assert_eq!(
        amber_gpui::ai_config::load_config(&d)
            .unwrap()
            .provider
            .as_deref(),
        Some("codex")
    );
}

#[gpui_kit::test]
fn saved_prompts_are_added_edited_and_deleted(cx: &mut TestAppContext) {
    let db = seeded("settings-prompts", &[]);
    let mut ui = open(cx, &db);
    let saved = |db: &PathBuf| {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        crate::note_ai_view::load_prompts(&d)
    };
    click(&mut ui, "app.rail.settings");
    click(&mut ui, "set-tab-prompts");
    click(&mut ui, "set-prompt-new");
    assert!(
        ui.debug_bounds("set-tab-ai").is_none(),
        "집중 편집기는 목록 없이"
    );
    // 짧은 폼 — 칸은 판 끝까지, 키는 내용만큼(예전: 640 판에 440 칸, 키 620 고정)
    let (name, text) = (
        ui.debug_bounds("set-prompt-name").unwrap(),
        ui.debug_bounds("set-prompt-text").unwrap(),
    );
    assert_eq!(name.size.width, text.size.width);
    assert!(
        name.size.width > px(500.),
        "칸이 판 끝까지: {:?}",
        name.size.width
    );
    let (x, save) = (
        ui.debug_bounds("x-set-prompt").unwrap(),
        ui.debug_bounds("set-prompt-save").unwrap(),
    );
    assert!(
        save.bottom() - x.top() < px(500.),
        "키가 내용만큼: {:?}",
        save.bottom() - x.top()
    );
    click(&mut ui, "set-prompt-text");
    ui.simulate_input("Add concrete code examples to every section");
    click(&mut ui, "set-prompt-save");
    let list = saved(&db);
    assert_eq!(list.len(), 1);
    assert_eq!(
        list[0].label, "Add concrete code exampl",
        "이름이 비면 지시문 앞 24자"
    );
    assert!(ui.debug_bounds("set-prompt-0").is_some());
    // 편집 — 이름을 준다
    click(&mut ui, "set-prompt-0");
    click(&mut ui, "set-prompt-name");
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("Examples");
    click(&mut ui, "set-prompt-save");
    assert_eq!(saved(&db)[0].label, "Examples");
    // 저장한 편집기의 입력 기록은 다음 편집기에 남지 않는다.
    click(&mut ui, "set-prompt-new");
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(ui.debug_bounds("dirty-keep").is_none());
    ui.run_until_parked();
    assert!(
        ui.debug_bounds("set-tab-prompts").is_some(),
        "설정으로 돌아온다"
    );
    // 지우기 — 확인
    ui.update(|_, cx| {
        spike().update(cx, |s, cx| {
            let id = crate::note_ai_view::load_prompts(&s.db)[0].id.clone();
            s.settings.prompt_del = Some((id, "Examples".into()));
            cx.notify();
        })
    });
    ui.run_until_parked();
    assert!(saved(&db).len() == 1, "묻기 전엔 그대로");
    click(&mut ui, "confirm-delete");
    assert!(saved(&db).is_empty());
}

#[gpui_kit::test]
fn connection_confirmation_fits_the_minimum_window(cx: &mut TestAppContext) {
    let db = seeded("compact-confirm", &[]);
    seed_erd(&db);
    let mut ui = open_at(cx, &db, Clock::System, size(px(720.), px(520.)));
    still(&mut ui);
    click(&mut ui, "app.rail.settings");
    click(&mut ui, "set-tab-databases");
    click(&mut ui, "set-db-del-1");
    let cancel = bounds(&mut ui, "set-db-del-cancel");
    let confirm = bounds(&mut ui, "set-db-del-confirm");
    assert_eq!(confirm.size.height, px(28.));
    assert_eq!(cancel.size.height, confirm.size.height);
    assert!(cancel.right() <= confirm.left());
    assert!(confirm.right() <= px(720.) && confirm.bottom() <= px(520.));
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(ui.debug_bounds("set-db-del-confirm").is_none());
    assert!(ui.debug_bounds("set-db-row-1").is_some());
}

#[gpui_kit::test]
fn database_actions_stay_open_while_busy_and_allow_retry(cx: &mut TestAppContext) {
    let db = seeded("pending-connection", &[]);
    seed_erd(&db);
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    amber_gpui::dbconn::mark_sync(&d, 1, Some("KEYCHAIN_MISSING")).unwrap();
    let mut ui = open_fixed(cx, &db);
    still(&mut ui);
    click(&mut ui, "app.rail.settings");
    click(&mut ui, "set-tab-databases");
    for (open, confirm, cancel) in [
        ("set-db-pw-1", "set-db-pw-save", "set-db-pw-cancel"),
        ("set-db-del-1", "set-db-del-confirm", "set-db-del-cancel"),
    ] {
        let fake = FakeDb::new(|_| unreachable!());
        let calls = fake.secrets.clone();
        let (send, rx) = futures::channel::oneshot::channel();
        fake.secret_response.replace(Some(rx));
        plug_db(&mut ui, fake);
        click(&mut ui, open);
        if open == "set-db-pw-1" {
            ui.simulate_input("secret");
        }
        click(&mut ui, confirm);
        click(&mut ui, confirm);
        click(&mut ui, cancel);
        ui.simulate_keystrokes("escape");
        ui.run_until_parked();
        assert!(ui.debug_bounds(confirm).is_some());
        assert_eq!(calls.borrow().len(), 1);
        if open == "set-db-pw-1" {
            drop(send);
        } else {
            send.send(Err(amber_core::ai::AiError::new("KEYCHAIN_MISSING", "")))
                .unwrap();
        }
        ui.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        ui.run_until_parked();
        assert!(amber_gpui::dbconn::get_connection(&d, 1).unwrap().is_some());
        if open == "set-db-pw-1" {
            assert!(ui.update(|_, cx| {
                spike()
                    .read(cx)
                    .settings
                    .db_password
                    .as_ref()
                    .unwrap()
                    .error
                    .is_some()
            }));
        } else {
            assert!(ui.debug_bounds("disconnect-error").is_some());
        }
        click(&mut ui, confirm);
        assert_eq!(calls.borrow().len(), 2);
        assert!(ui.debug_bounds(confirm).is_none());
    }
    assert!(amber_gpui::dbconn::get_connection(&d, 1).unwrap().is_none());
}

#[gpui_kit::test]
fn the_databases_tab_lists_connections_and_deletes_them(cx: &mut TestAppContext) {
    let db = seeded("settings-db", &[]);
    let id = {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        let c = amber_gpui::dbconn::create_connection(
            &d,
            &amber_gpui::dbconn::ConnectionInput {
                name: "Shop DB".into(),
                kind: "mysql".into(),
                env: "prod".into(),
                host: "127.0.0.1".into(),
                port: 3306.,
                username: "reader".into(),
                tls: "preferred".into(),
                credential_command: String::new(),
                folder_path: "Shop DB".into(),
                schemas: serde_json::json!([{ "name": "shop", "label": "", "enabled": true }]),
            },
        )
        .unwrap();
        let id = c["id"].as_i64().unwrap();
        // 백업을 다른 기기에 복원했다 — 키체인에 비밀번호가 없다
        amber_gpui::dbconn::mark_sync(&d, id, Some("KEYCHAIN_MISSING")).unwrap();
        id
    };
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.settings");
    click(&mut ui, "set-tab-databases");
    assert!(
        ui.debug_bounds(&*format!("set-db-row-{id}").leak())
            .is_some()
    );
    // 비밀번호 다시 넣기 — 시험 백엔드는 키체인을 거절한다(사용자 키체인에 닿지 않는다)
    click(&mut ui, format!("set-db-pw-{id}").leak());
    ui.simulate_input("secret");
    click(&mut ui, "set-db-pw-save");
    for _ in 0..20 {
        ui.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        ui.run_until_parked();
    }
    ui.update(|_, cx| {
        let s = spike().read(cx);
        assert!(
            s.settings.db_password.as_ref().unwrap().error.is_some(),
            "실패는 창 안에"
        );
    });
    // Esc 는 위에 뜬 비밀번호 창만(친 게 있어 먼저 묻는다) — 설정은 그대로
    ui.simulate_keystrokes("escape");
    discard_typed(&mut ui);
    ui.update(|_, cx| {
        let s = spike().read(cx);
        assert!(s.settings.db_password.is_none() && s.settings.open);
    });
    // 편집은 ERD 의 연결 모달이 설정 위에 뜬다 — Esc 는 그 창만
    click(&mut ui, format!("set-db-edit-{id}").leak());
    ui.update(|_, cx| assert!(spike().read(cx).erd.conn.is_some()));
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    ui.update(|_, cx| {
        let s = spike().read(cx);
        assert!(s.erd.conn.is_none() && s.settings.open);
    });
    // 지우기 — 확인 후 ERD 의 [끊기]와 같은 길
    click(&mut ui, format!("set-db-del-{id}").leak());
    click(&mut ui, "set-db-del-confirm");
    for _ in 0..20 {
        ui.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        ui.run_until_parked();
    }
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    assert!(amber_gpui::dbconn::list_connections(&d).unwrap().is_empty());
}

#[gpui_kit::test]
fn backup_writes_a_timestamped_copy_and_reports_it(cx: &mut TestAppContext) {
    let db = seeded("settings-backup", &[("x", None)]);
    vault_note(&db, "A.md", "# A\n");
    // 데이터 폴더 안은 거절한다 — 옆 폴더로
    let dest = std::env::temp_dir().join(format!("amber-ui-backup-dest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dest);
    std::fs::create_dir_all(&dest).unwrap();
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.settings");
    assert!(ui.debug_bounds("set-backup").is_some());
    let d = dest.to_string_lossy().into_owned();
    ui.update(|_, cx| spike().update(cx, |s, cx| s.run_backup(d, cx)));
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        ui.executor()
            .advance_clock(std::time::Duration::from_millis(60));
        ui.run_until_parked();
        if !ui.update(|_, cx| spike().read(cx).settings.backing_up) {
            break;
        }
    }
    let (ok, msg) = ui
        .update(|_, cx| spike().read(cx).settings.backup_result.clone())
        .unwrap();
    assert!(ok, "{msg}");
    let made: Vec<_> = std::fs::read_dir(&dest).unwrap().flatten().collect();
    assert_eq!(made.len(), 1);
    let name = made[0].file_name().to_string_lossy().into_owned();
    assert!(name.starts_with("amber-backup-"), "{name}");
    assert!(made[0].path().join("vault/notes/A.md").exists());
    assert!(
        ui.debug_bounds("set-backup-result").is_some(),
        "판 맨 위에 결과"
    );
}

#[gpui_kit::test]
fn first_run_onboarding_connects_the_detected_cli_or_skips(cx: &mut TestAppContext) {
    // 안내를 아직 안 끝낸 DB
    let db = seeded("onboarding", &[]);
    {
        let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
        d.execute("DELETE FROM settings WHERE key = 'ai_onboarded'", &[])
            .unwrap();
    }
    let mut ui = open(cx, &db);
    ui.update(|_, cx| {
        spike().update(cx, |s, cx| {
            s.settings.probe = std::rc::Rc::new(ai_fake());
            s.onboarding = None;
            s.maybe_onboard(cx);
        })
    });
    ui.run_until_parked();
    assert!(ui.debug_bounds("onb-card-claude").is_some(), "감지한 CLI");
    // ⌘ 단축키는 안내가 떠 있으면 양보한다
    ui.simulate_keystrokes("cmd-2");
    ui.update(|_, cx| assert!(spike().read(cx).section != crate::Section::Notes));
    click(&mut ui, "onb-card-codex");
    ui.update(|_, cx| spike().read(cx).db.conn.execute_batch("PRAGMA query_only=ON").unwrap());
    click(&mut ui, "onb-connect");
    assert!(ui.debug_bounds("onb-save-failed").is_some());
    ui.update(|_, cx| spike().read(cx).db.conn.execute_batch("PRAGMA query_only=OFF").unwrap());
    click(&mut ui, "onb-connect");
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    let c = amber_gpui::ai_config::load_config(&d).unwrap();
    assert_eq!(c.provider.as_deref(), Some("codex"));
    assert_eq!(c.cli_path, "/opt/homebrew/bin/codex");
    assert!(c.onboarded);
    assert!(ui.debug_bounds("onb-connect").is_none());
}

#[gpui_kit::test]
fn the_login_window_shows_the_url_and_takes_a_code(cx: &mut TestAppContext) {
    use crate::report_probe::Auth;
    let db = seeded("auth", &[]);
    connect_fake(&db, std::path::Path::new("/opt/homebrew/bin/claude"));
    let mut ui = open(cx, &db);
    let mut fake = ai_fake();
    fake.auth = Some(Auth {
        supported: true,
        logged_in: Some(false),
    });
    fake.login_output =
        "Opening browser\nIf the browser didn't open, visit: https://claude.com/x?code=true.\nPaste code here if prompted > "
            .into();
    ui.update(|_, cx| spike().update(cx, |s, _| s.settings.probe = std::rc::Rc::new(fake)));
    click(&mut ui, "app.rail.settings");
    click(&mut ui, "set-ai-login");
    assert!(
        ui.debug_bounds("auth-start").is_some(),
        "만료 → 로그인 시작"
    );
    click(&mut ui, "auth-start");
    for _ in 0..5 {
        ui.executor()
            .advance_clock(std::time::Duration::from_millis(120));
        ui.run_until_parked();
    }
    assert!(ui.debug_bounds("auth-url").is_some(), "흘러온 글에서 주소");
    assert!(ui.debug_bounds("auth-code").is_some(), "코드를 묻는다");
    click(&mut ui, "auth-code");
    ui.simulate_input("abc123");
    click(&mut ui, "auth-submit");
    ui.update(|_, cx| assert!(spike().read(cx).auth.as_ref().unwrap().err.is_none()));
    ui.simulate_keystrokes("escape");
    discard_typed(&mut ui);
    ui.run_until_parked();
    ui.update(|_, cx| assert!(spike().read(cx).auth.is_none(), "Esc 는 로그인 창만"));
    assert!(ui.debug_bounds("set-tab-ai").is_some());
    // 어느 AI 기능이든 AI_AUTH 로 실패하면 같은 창이 뜬다
    let _ = crate::ai::err_text(&amber_core::ai::AiError::new("AI_AUTH", "expired"));
    ui.update(|window, _| window.refresh());
    ui.run_until_parked();
    ui.update(|_, cx| assert!(spike().read(cx).auth.is_some()));
}

// 창 자리 — 지금 앱(tauri-plugin-window-state)이 남긴 파일을 그대로 읽고, 같은 꼴로 고쳐 쓴다
#[gpui_kit::test]
fn window_state_shares_the_tauri_file(cx: &mut TestAppContext) {
    let db = seeded("winstate", &[]);
    let dir = db.parent().unwrap().to_path_buf();
    let file = dir.join(".window-state.json");
    std::fs::write(
        &file,
        r#"{
  "main": {"width": 2000, "height": 1440, "x": 0, "y": 50, "prev_x": 100, "prev_y": 76,
           "maximized": true, "visible": true, "decorated": true, "fullscreen": false},
  "widget": {"width": 640, "height": 420, "x": 1600, "y": 136, "prev_x": 1600, "prev_y": 136,
             "maximized": false, "visible": false, "decorated": false, "fullscreen": false}
}"#,
    )
    .unwrap();
    let read =
        || -> serde_json::Value { serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap() };
    let mut ui = open(cx, &db);
    ui.update(|_, cx| {
        assert!(
            matches!(
                crate::shell::main_bounds(&dir, cx),
                WindowBounds::Maximized(_)
            ),
            "최대화한 채 끝낸 메인"
        )
    });
    // 메인 — 최대화가 아니면 내용 크기와 자리를 물리 픽셀(시험 창 배율 2)로 적고, 다른 창의 기록은 건드리지 않는다
    let w = ui.update(|window, _| {
        crate::shell::save_window(&dir, crate::shell::MAIN, window, true);
        window.viewport_size().width
    });
    let saved = read();
    assert_eq!(saved["main"]["maximized"], false);
    assert_eq!(saved["main"]["decorated"], true);
    assert_eq!(saved["main"]["width"], (w.as_f32() * 2.).round() as i64);
    assert_eq!(saved["widget"]["width"], 640, "지금 앱의 다른 창 기록");
}

// ⌘W(닫기 단추와 같다) — 메인은 자리를 적고 숨는다(창은 남는다)
#[gpui_kit::test]
fn close_window_hides_the_main_window(cx: &mut TestAppContext) {
    let db = seeded("closewin", &[]);
    let dir = db.parent().unwrap().to_path_buf();
    let mut ui = open(cx, &db);
    let main = ui.update(|window, _| window.window_handle());
    ui.update(|_, cx| crate::shell::menus(main, spike().downgrade(), cx));
    // 단축키는 앞에 있는 창에 간다
    ui.update(|window, _| window.activate_window());
    ui.run_until_parked();
    ui.simulate_keystrokes("cmd-w");
    ui.run_until_parked();
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join(".window-state.json")).unwrap()).unwrap();
    assert_eq!(saved["main"]["visible"], false, "숨기며 자리를 적는다");
    assert!(
        ui.update(|_, cx| cx.windows().contains(&main)),
        "창은 닫지 않는다"
    );
}

// ⌘W 는 지금 탭부터 닫고, 닫을 탭이 없을 때만 창을 숨긴다
#[gpui_kit::test]
fn cmd_w_closes_the_current_tab_before_the_window(cx: &mut TestAppContext) {
    let db = seeded("cmdw-tabs", &[]);
    for n in ["A", "B"] {
        vault_note(&db, &format!("{n}.md"), &format!("# {n}\n"));
    }
    let dir = db.parent().unwrap().to_path_buf();
    let mut ui = open(cx, &db);
    let main = ui.update(|window, _| window.window_handle());
    ui.update(|_, cx| crate::shell::menus(main, spike().downgrade(), cx));
    ui.update(|window, _| window.activate_window());
    click(&mut ui, "app.rail.notes");
    click(&mut ui, "tree-A.md");
    click(&mut ui, "tree-B.md");
    let tabs = |ui: &mut VisualTestContext| {
        ui.update(|_, cx| {
            let s = spike().read(cx);
            (s.notes.tabs.clone(), s.notes.selected.clone())
        })
    };
    let hidden = || {
        std::fs::read(dir.join(".window-state.json")).is_ok_and(|b| {
            serde_json::from_slice::<serde_json::Value>(&b).unwrap()["main"]["visible"] == false
        })
    };
    ui.simulate_keystrokes("cmd-w");
    ui.run_until_parked();
    assert_eq!(
        tabs(&mut ui),
        (vec!["A.md".to_string()], Some("A.md".to_string())),
        "지금 탭을 닫고 옆 탭으로"
    );
    ui.simulate_keystrokes("cmd-w");
    ui.run_until_parked();
    assert_eq!(tabs(&mut ui), (vec![], None));
    assert!(!hidden(), "탭을 닫는 동안 창은 그대로");
    ui.simulate_keystrokes("cmd-w");
    ui.run_until_parked();
    assert!(hidden(), "닫을 탭이 없으면 창을 숨긴다");
}

#[gpui_kit::test]
fn wheeling_over_the_side_column_folds_it_to_the_timetable_and_back(cx: &mut TestAppContext) {
    let db = seeded("side-fold", &[]);
    let mut ui = open(cx, &db);
    still(&mut ui);
    let wheel = |ui: &mut VisualTestContext, at: Point<Pixels>, dy: f32| {
        ui.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
            ..Default::default()
        });
        ui.run_until_parked();
    };
    let fold = |ui: &mut VisualTestContext| ui.update(|_, cx| spike().read(cx).side_fold);
    let cal = bounds(&mut ui, "cal-title").center();
    let tt_top = bounds(&mut ui, "tt-scroll").top();
    // 손이 스친 정도(10px)로는 안 넘어가고, 더 굴리면 접힌다 — 시간표가 기둥 위로 올라온다
    wheel(&mut ui, cal, -10.);
    assert!(!fold(&mut ui));
    wheel(&mut ui, cal, -30.);
    assert!(fold(&mut ui));
    let tt = bounds(&mut ui, "tt-scroll");
    assert!(tt.top() < tt_top - px(100.), "달력과 요약이 밀려 나갔다");
    // 접힌 동안 아래로는 시간표 안이 구르고, 맨 위에서 위로 굴리면 다시 펼친다
    ui.update(|_, cx| spike().update(cx, |s, _| s.tt_scroll.set_offset(point(px(0.), px(0.)))));
    wheel(&mut ui, tt.center(), 40.);
    assert!(!fold(&mut ui));
}

#[gpui_kit::test]
fn only_the_top_dialog_handles_keys_over_a_fullscreen_diagram(cx: &mut TestAppContext) {
    let db = seeded("dialog-over-fullscreen", &[]);
    vault_diagram(&db, "a.mmd", "flowchart LR\n  A --> B\n");
    let mut ui = open(cx, &db);
    still(&mut ui);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-a.mmd");
    canvas_state(&mut ui);
    click(&mut ui, "dgm-fullscreen");
    assert!(canvas_state(&mut ui).4);
    ui.simulate_keystrokes("cmd-,");
    ui.run_until_parked();
    click(&mut ui, "set-tab-databases");
    click(&mut ui, "set-db-add");
    click(&mut ui, "erd-conn-path-password");
    click(&mut ui, "erd-conn-tls");
    assert!(ui.debug_bounds("erd-conn-menu-0").is_some());
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(ui.debug_bounds("erd-conn-menu-0").is_none());
    assert!(ui.debug_bounds("erd-conn-host").is_some());
    assert!(canvas_state(&mut ui).4);
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(ui.debug_bounds("erd-conn-host").is_none());
    assert!(ui.debug_bounds("set-close").is_some());
    ui.simulate_keystrokes("cmd-f cmd-k");
    ui.run_until_parked();
    ui.update(|_, cx| {
        let s = spike().read(cx);
        assert!(s.diagrams.canvas.search.is_none() && s.search.is_none());
    });
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(ui.debug_bounds("set-close").is_none());
    assert!(canvas_state(&mut ui).4);
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(!canvas_state(&mut ui).4);
}

#[gpui_kit::test]
fn settings_takes_escape_from_the_focused_diagram_search(cx: &mut TestAppContext) {
    let db = seeded("settings-over-find", &[]);
    vault_diagram(&db, "a.mmd", "flowchart LR\n  A[Server] --> B[Client]\n");
    let mut ui = open(cx, &db);
    still(&mut ui);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-a.mmd");
    canvas_state(&mut ui);
    click(&mut ui, "dgm-search-btn");
    ui.simulate_input("server");
    ui.run_until_parked();
    assert_eq!(search_state(&mut ui), Some((1, 0)));
    ui.simulate_keystrokes("cmd-,");
    ui.run_until_parked();
    assert!(ui.debug_bounds("set-close").is_some());
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    assert!(ui.debug_bounds("set-close").is_none());
    assert_eq!(search_state(&mut ui), Some((1, 0)));
}

#[gpui_kit::test]
fn settings_connection_is_interactive_over_every_section(cx: &mut TestAppContext) {
    let db = seeded("conn-over", &[]);
    seed_erd(&db);
    let mut ui = open(cx, &db);
    still(&mut ui);
    for tab in [
        "app.rail.todo",
        "app.rail.notes",
        "app.rail.diagrams",
        "app.rail.erd",
    ] {
        click(&mut ui, tab);
        click(&mut ui, "app.rail.settings");
        click(&mut ui, "set-tab-databases");
        click(&mut ui, "set-db-add");
        click(&mut ui, "erd-conn-path-password");
        click(&mut ui, "erd-conn-host");
        ui.simulate_input("x");
        click(&mut ui, "erd-conn-tls");
        assert!(ui.debug_bounds("erd-conn-menu-0").is_some());
        ui.simulate_keystrokes("escape");
        ui.run_until_parked();
        assert!(ui.debug_bounds("erd-conn-menu-0").is_none());
        assert!(ui.debug_bounds("dirty-keep").is_none());
        assert!(ui.debug_bounds("erd-conn-host").is_some());
        ui.simulate_keystrokes("escape");
        discard_typed(&mut ui);
        click(&mut ui, "set-db-edit-1");
        click(&mut ui, "erd-conn-edit-where");
        click(&mut ui, "erd-conn-cancel");
        assert!(ui.update(|_, cx| spike().read(cx).erd.conn.is_none()));
        click(&mut ui, "set-close");
    }
}

#[gpui_kit::test]
fn the_connection_dialog_over_settings_closes_with_its_x(cx: &mut TestAppContext) {
    let db = seeded("conn-x", &[]);
    let mut ui = open(cx, &db);
    still(&mut ui);
    ui.update(|window, cx| spike().update(cx, |s, cx| s.open_settings(window, cx)));
    click(&mut ui, "set-tab-databases");
    click(&mut ui, "set-db-add");
    assert!(ui.update(|_, cx| spike().read(cx).erd.conn.is_some()));
    click(&mut ui, "x-erd-conn");
    assert!(
        ui.update(|_, cx| spike().read(cx).erd.conn.is_none()),
        "연결 창이 닫힌다"
    );
    assert!(
        ui.update(|_, cx| spike().read(cx).settings.open),
        "설정은 그대로"
    );
}

// 할 일 카드와 리포트 사이 틈 — 끌면 카드의 최대 높이가 되고(남는 높이는 리포트), 더블클릭하면 끈 적 없는 상태로
#[gpui_kit::test]
fn dragging_between_the_cards_caps_the_to_do_card_and_double_click_resets(cx: &mut TestAppContext) {
    let items: Vec<(String, Option<usize>)> =
        (1..=10).map(|i| (format!("todo {i}"), None)).collect();
    let refs: Vec<(&str, Option<usize>)> = items.iter().map(|(s, p)| (s.as_str(), *p)).collect();
    let db = seeded("split", &refs);
    let mut ui = open(cx, &db);
    let start = f32::from(bounds(&mut ui, "todo-card").size.height);
    let gap = bounds(&mut ui, "stack-split").center();
    drag(&mut ui, "stack-split", point(gap.x, gap.y - px(60.)));
    let want = (start - 60.).round();
    let d = Db::open(db.to_str().unwrap(), Clock::System).unwrap();
    assert_eq!(
        amber_gpui::prefs::get(&d, crate::report_view::SPLIT_KEY)
            .and_then(|v| v.parse::<f32>().ok()),
        Some(want)
    );
    let h = f32::from(bounds(&mut ui, "todo-card").size.height);
    assert!(
        (h - want).abs() < 1.,
        "카드가 끈 높이로 줄어든다: {h} vs {want}"
    );
    // 최소 높이 아래로는 끌리지 않는다
    let gap = bounds(&mut ui, "stack-split").center();
    drag(&mut ui, "stack-split", point(gap.x, gap.y - px(900.)));
    assert_eq!(
        amber_gpui::prefs::get(&d, crate::report_view::SPLIT_KEY).as_deref(),
        Some("160")
    );
    // 더블클릭하면 끈 적 없는 상태 — 카드가 원래 높이로
    let gap = bounds(&mut ui, "stack-split").center();
    for click_count in [1, 2] {
        ui.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: gap,
            modifiers: Modifiers::none(),
            click_count,
            first_mouse: false,
        });
        ui.simulate_event(MouseUpEvent {
            button: MouseButton::Left,
            position: gap,
            modifiers: Modifiers::none(),
            click_count,
        });
    }
    ui.run_until_parked();
    assert_eq!(
        amber_gpui::prefs::get(&d, crate::report_view::SPLIT_KEY).as_deref(),
        Some("")
    );
    let h = f32::from(bounds(&mut ui, "todo-card").size.height);
    assert!((h - start).abs() < 1., "원래 높이로: {h} vs {start}");
}

/// 흐름도의 월드 점 → 창 좌표
fn flow_at(ui: &mut VisualTestContext, p: (f32, f32)) -> Point<Pixels> {
    ui.update(|window, _| window.refresh());
    ui.run_until_parked();
    ui.update(|_, cx| {
        let ed = spike().read(cx).diagrams.flow.as_ref().expect("흐름도");
        let o = ed.viewport.get().origin;
        point(
            o.x + px(p.0 * ed.zoom + ed.pan.0),
            o.y + px(p.1 * ed.zoom + ed.pan.1),
        )
    })
}

fn flow_node_at(ui: &mut VisualTestContext, id: &str) -> Point<Pixels> {
    let (x, y) = ui.update(|_, cx| {
        let ed = spike().read(cx).diagrams.flow.as_ref().unwrap();
        let n = ed.flow.node(id).unwrap();
        (n.x, n.y)
    });
    flow_at(ui, (x, y))
}

fn double_click(ui: &mut VisualTestContext, at: Point<Pixels>) {
    ui.simulate_mouse_move(at, None, Modifiers::none());
    for click_count in 1..=2 {
        ui.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count,
            first_mouse: false,
        });
        ui.simulate_event(MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count,
        });
    }
    ui.run_until_parked();
}

#[gpui_kit::test]
fn the_flow_editor_converts_draws_renames_undoes_and_saves(cx: &mut TestAppContext) {
    let db = seeded("flow-edit", &[]);
    vault_diagram(&db, "flow.mmd", "flowchart LR\n  a[Start] --> b[End]\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-flow.mmd");
    // Mermaid 플로우차트 → 같은 이름의 .flow, 원본은 남는다
    click(&mut ui, "dgm-to-flow");
    assert!(diagram_has(&db, "flow.flow") && diagram_has(&db, "flow.mmd"));
    assert!(ui.debug_bounds("flow-stage").is_some());
    assert!(
        ui.debug_bounds("dgm-edit").is_none(),
        "편집 단추가 없다(늘 편집 중)"
    );
    // 도구(상자)를 고르고 빈 곳을 누르면 그 자리에 하나, 파일에 바로 쓴다
    click(&mut ui, "flow-tool-rect");
    let empty = flow_at(&mut ui, (300., 500.));
    ui.simulate_click(empty, Modifiers::none());
    ui.run_until_parked();
    assert!(read_diagram(&db, "flow.flow").contains("\"New step\" rect"));
    ui.update(|_, cx| {
        let ed = spike().read(cx).diagrams.flow.as_ref().unwrap();
        assert_eq!(ed.flow.nodes.len(), 3);
        assert!(ed.tool.is_none(), "놓고 나면 고르기로");
    });
    // 지우기, ⌘Z
    ui.simulate_keystrokes("backspace");
    ui.run_until_parked();
    assert!(!read_diagram(&db, "flow.flow").contains("New step"));
    ui.simulate_keystrokes("cmd-z");
    ui.run_until_parked();
    assert!(read_diagram(&db, "flow.flow").contains("New step"));
    // 노드를 두 번 누르면 이름 바꾸기
    let b = flow_node_at(&mut ui, "b");
    double_click(&mut ui, b);
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("Ship it");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    assert!(read_diagram(&db, "flow.flow").contains("\"Ship it\""));
    // 끌어 옮기면 10 단위로 붙는다
    let a = flow_node_at(&mut ui, "a");
    drag_points(&mut ui, a, point(a.x, a.y + px(83.)), Modifiers::none());
    ui.update(|_, cx| {
        let ed = spike().read(cx).diagrams.flow.as_ref().unwrap();
        let n = ed.flow.node("a").unwrap();
        assert!(n.y > 260. && n.y % 10. == 0., "{}", n.y);
    });
    // 코드 판의 Mermaid 에 한 줄 — 있던 자리는 그대로, 새 노드만 놓인다
    let (ay, text) = ui.update(|_, cx| {
        let ed = spike().read(cx).diagrams.flow.as_ref().unwrap();
        (
            ed.flow.node("a").unwrap().y,
            format!(
                "{}  b --> c[Done]\n",
                amber_gpui::flow::to_mermaid(&ed.flow)
            ),
        )
    });
    ui.update(|_, cx| {
        spike().update(cx, |s, cx| s.flow_apply_code(text, cx));
    });
    ui.run_until_parked();
    ui.update(|_, cx| {
        let ed = spike().read(cx).diagrams.flow.as_ref().unwrap();
        assert_eq!(ed.flow.node("a").unwrap().y, ay);
        assert!(ed.flow.node("c").is_some());
    });
    assert!(read_diagram(&db, "flow.flow").contains("node c "));
}

/// 시퀀스의 월드 점 → 창 좌표
fn seq_at(ui: &mut VisualTestContext, p: (f32, f32)) -> Point<Pixels> {
    ui.update(|window, _| window.refresh());
    ui.run_until_parked();
    ui.update(|_, cx| {
        let ed = spike().read(cx).diagrams.seq.as_ref().expect("시퀀스");
        let o = ed.viewport.get().origin;
        point(
            o.x + px(p.0 * ed.zoom + ed.pan.0),
            o.y + px(p.1 * ed.zoom + ed.pan.1),
        )
    })
}

#[gpui_kit::test]
fn the_sequence_editor_converts_reorders_deletes_and_saves(cx: &mut TestAppContext) {
    let db = seeded("seq-edit", &[]);
    vault_diagram(
        &db,
        "call.mmd",
        "sequenceDiagram\n  participant a as A\n  participant b as B\n  a->>b: one\n  b-->>a: two\n",
    );
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-call.mmd");
    // Mermaid 시퀀스 → 같은 이름의 .seq, 원본은 남는다
    click(&mut ui, "dgm-to-flow");
    assert!(diagram_has(&db, "call.seq") && diagram_has(&db, "call.mmd"));
    assert!(ui.debug_bounds("seq-stage").is_some());
    let lay = ui.update(|_, cx| spike().read(cx).diagrams.seq.as_ref().unwrap().lay.clone());
    let mid = (lay.xs[0] + lay.xs[1]) / 2.;
    // 첫 메시지를 둘째 아래로 끌면 순서가 바뀌어 저장된다
    let (r0, r1) = (lay.rows[0].clone(), lay.rows[1].clone());
    let from = seq_at(&mut ui, (mid, r0.y + r0.h - 12.));
    let to = seq_at(&mut ui, (mid, r1.y + r1.h + 6.));
    drag_points(&mut ui, from, to, Modifiers::none());
    let text = read_diagram(&db, "call.seq");
    assert!(
        text.find("\"two\"").unwrap() < text.find("\"one\"").unwrap(),
        "{text}"
    );
    // 고른 메시지를 지우고 ⌘Z 로 되돌린다
    ui.simulate_keystrokes("backspace");
    ui.run_until_parked();
    assert!(!read_diagram(&db, "call.seq").contains("\"one\""));
    ui.simulate_keystrokes("cmd-z");
    ui.run_until_parked();
    assert!(read_diagram(&db, "call.seq").contains("\"one\""));
    // 참여자 머리를 두 번 누르면 이름 바꾸기
    let head = seq_at(&mut ui, (lay.xs[1], 22.));
    double_click(&mut ui, head);
    ui.simulate_keystrokes("cmd-a");
    ui.simulate_input("Server");
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    assert!(read_diagram(&db, "call.seq").contains("box   b    \"Server\""));
}

/// 스페이스를 누르는 동안(손바닥) — 노드든 메시지든 눌러 끌면 판만 움직인다, 떼면 다시 옮겨진다
fn space(ui: &mut VisualTestContext, down: bool) {
    use gpui_kit::test::TestEventExt;
    ui.update(|window, cx| {
        if down {
            window.key_down("space", false, cx);
        } else {
            window.key_up("space", cx);
        }
    });
    ui.run_until_parked();
}

#[gpui_kit::test]
fn holding_space_pans_the_flow_editor_without_touching_nodes(cx: &mut TestAppContext) {
    let db = seeded("flow-space", &[]);
    vault_diagram(&db, "flow.mmd", "flowchart LR\n  a[Start] --> b[End]\n");
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-flow.mmd");
    click(&mut ui, "dgm-to-flow");
    let empty = flow_at(&mut ui, (300., 500.));
    ui.simulate_click(empty, Modifiers::none());
    ui.run_until_parked();
    space(&mut ui, true);
    let read = |ui: &mut VisualTestContext| {
        ui.update(|_, cx| {
            let ed = spike().read(cx).diagrams.flow.as_ref().unwrap();
            let n = ed.flow.node("a").unwrap();
            ((n.x, n.y), ed.pan, ed.flow.nodes.len(), ed.space)
        })
    };
    let (at0, pan0, count, held) = read(&mut ui);
    assert!(held);
    let a = flow_node_at(&mut ui, "a");
    drag_points(&mut ui, a, point(a.x, a.y + px(80.)), Modifiers::none());
    let empty = flow_at(&mut ui, (300., 500.));
    double_click(&mut ui, empty);
    let (at, pan, n, _) = read(&mut ui);
    assert_eq!((at, n), (at0, count), "노드는 그대로, 새 노드도 없다");
    assert!(
        (pan.1 - pan0.1 - 80.).abs() < 1.,
        "판만 끌렸다: {pan:?} vs {pan0:?}"
    );
    space(&mut ui, false);
    let (_, _, _, held) = read(&mut ui);
    assert!(!held);
    let a = flow_node_at(&mut ui, "a");
    drag_points(&mut ui, a, point(a.x, a.y + px(80.)), Modifiers::none());
    let (at, _, _, _) = read(&mut ui);
    assert!(at.1 > at0.1, "떼면 다시 노드가 옮겨진다");
    // 안내는 판에 없고 도구 띠의 ? 가 조작 카드를 연다 — ? 나 Esc 로 닫힌다
    click(&mut ui, "flow-help");
    assert!(ui.debug_bounds("gesture-card").is_some());
    click(&mut ui, "flow-help");
    assert!(ui.debug_bounds("gesture-card").is_none());
    click(&mut ui, "flow-help");
    ui.simulate_keystrokes("escape");
    ui.update(|window, _| window.refresh());
    ui.run_until_parked();
    assert!(ui.debug_bounds("gesture-card").is_none());
    // 판 위에서는 치는 키로 커서를 숨기지 않는다(스페이스 반복 입력마다 손바닥이 깜빡였다), 벗어나면 기본으로
    let stage = bounds(&mut ui, "flow-stage");
    ui.simulate_mouse_move(stage.center(), None, Modifiers::none());
    ui.run_until_parked();
    let mode = ui.update(|_, cx| cx.cursor_hide_mode());
    assert_eq!(mode, gpui_kit::CursorHideMode::Never);
    let off = point(stage.left() - px(40.), stage.center().y);
    ui.simulate_mouse_move(off, None, Modifiers::none());
    ui.run_until_parked();
    let mode = ui.update(|_, cx| cx.cursor_hide_mode());
    assert_eq!(mode, gpui_kit::CursorHideMode::default());
}

#[gpui_kit::test]
fn holding_space_pans_the_sequence_editor_without_moving_messages(cx: &mut TestAppContext) {
    let db = seeded("seq-space", &[]);
    vault_diagram(
        &db,
        "call.mmd",
        "sequenceDiagram\n  participant a as A\n  participant b as B\n  a->>b: one\n  b-->>a: two\n",
    );
    let mut ui = open(cx, &db);
    click(&mut ui, "app.rail.diagrams");
    click(&mut ui, "dtree-call.mmd");
    click(&mut ui, "dgm-to-flow");
    let lay = ui.update(|_, cx| spike().read(cx).diagrams.seq.as_ref().unwrap().lay.clone());
    let mid = (lay.xs[0] + lay.xs[1]) / 2.;
    let r0 = lay.rows[0].clone();
    let row = seq_at(&mut ui, (mid, r0.y + r0.h - 12.));
    ui.simulate_click(row, Modifiers::none());
    ui.run_until_parked();
    space(&mut ui, true);
    let pan0 = ui.update(|_, cx| spike().read(cx).diagrams.seq.as_ref().unwrap().pan);
    let from = seq_at(&mut ui, (mid, r0.y + r0.h - 12.));
    drag_points(
        &mut ui,
        from,
        point(from.x, from.y + px(120.)),
        Modifiers::none(),
    );
    let text = read_diagram(&db, "call.seq");
    assert!(
        text.find("\"one\"").unwrap() < text.find("\"two\"").unwrap(),
        "순서 그대로: {text}"
    );
    let pan = ui.update(|_, cx| spike().read(cx).diagrams.seq.as_ref().unwrap().pan);
    assert!(
        (pan.1 - pan0.1 - 120.).abs() < 1.,
        "판만 끌렸다: {pan:?} vs {pan0:?}"
    );
    space(&mut ui, false);
    assert!(ui.update(|_, cx| !spike().read(cx).diagrams.seq.as_ref().unwrap().space));
}
