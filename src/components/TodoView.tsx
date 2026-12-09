// 할 일 섹션: 좌측 미니 캘린더 + 우측 선택 날짜 체크리스트 (2-pane, .claude/DESIGN.md §7).
// 오늘 우선 — 탭을 열면 오늘 + 빠른 추가 입력에 포커스. 정본은 amber.db 의 todos 테이블(lib/todos.ts).

import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent as ReactMouseEvent,
} from "react";
import type { DayTodoCount, TimeBlock, Todo, TodoAncestor, TodoUnit } from "../types";
import {
  createTodo,
  deleteTodo,
  listRangeRows,
  createTodo as createTodoRow,
  listOverdueOpen,
  listParked,
  listParkedAncestors,
  listTodos,
  parkSubtree,
  unparkSubtree,
  listWeekCounts,
  listWeekTodos,
  moveTodos,
  recomputeChainFrom,
  removeCarry,
  reorderTodos,
  reparentTodo,
  setSubtreeDone,
  updateTodoContent,
} from "../lib/todos";
import {
  childrenOf as childrenIn,
  clampDropDepth,
  dayProgress,
  descendantCount,
  flattenSubset,
  resolveDrop,
  subtreeIds,
  visibleRoots,
} from "../lib/todoTree";
import { listBlocks } from "../lib/timeBlocks";
import {
  VACATION_KINDS,
  listVacations,
  removeVacation,
  setVacation,
  vacationLabel,
  type VacationKind,
} from "../lib/vacations";
import { conceptsLearnedOn } from "../lib/db";
import {
  dayRangeMs,
  formatDayLong,
  formatDayShort,
  localDateStr,
  monthGridDates,
  monthOf,
  parseLocalDate,
  shiftDay,
  todayStr,
  weekStartOf,
} from "../lib/date";
import { t } from "../lib/i18n";
import { errText } from "../lib/errors";
import { Checkbox, ConfirmDelete, Select, Tooltip } from "../ui";
import { Icon } from "../icons";
import { MiniCalendar } from "./MiniCalendar";
import { PageFind } from "./PageFind";
import { DayTimetable, type TtView } from "./DayTimetable";
import { DailyReportPanel } from "./DailyReportPanel";
import { useStackCollapse } from "../lib/useStackCollapse";
import { useStackSplit } from "../lib/useStackSplit";
import { WeeklyReportPanel } from "./WeeklyReportPanel";
import { TodoDrawer } from "./TodoDrawer";
import { useReportGeneratingDates } from "../lib/reportRun";
import { usePaneResize } from "../lib/usePaneResize";
import { dropSuggestion, runSuggest, useSuggest } from "../lib/todoSuggest";
import { loadReportConfig, mcpSourcesFrom, rankedSources, reportCollect } from "../lib/report";
import { openConceptInApp } from "../lib/nav";
import type { AppConfig } from "../lib/config";
import { Button } from "@/components/ui/button";

const errMsg = errText; // Rust 코드화 에러까지 번역 (lib/errors.ts)


const OVERDUE_LIMIT = 20;
// 중첩 단계별 들여쓰기(px). 유닛 marginLeft 로 겹쳐 적용돼 단계마다 이만큼 더 들어간다.
const INDENT = 24;

// 타임테이블 뷰 모드 (일/주/월, localStorage 영속)
const TT_VIEW_KEY = "amber.todo.tt-view";
const UNIT_KEY = "amber.todo.unit";
/** '언젠가' 서랍을 열어 뒀는가 — 창 폭이 기기마다 달라 앱 설정이 아니라 로컬에 둔다 */
const PARKED_KEY = "amber.todo.parked-open";
/** 서랍 폭 — 여기와 `.parked-inner` 가 같은 값을 써야 접히는 동안 속이 안 줄어든다 */
const PARKED_W = 296;

/** 뷰별 블록 로드 범위 [from, to] — 일=선택일, 주=일~토, 월=그 달 1일~말일 */
function ttRange(view: TtView, selected: string): [string, string] {
  if (view === "week") {
    const start = weekStartOf(selected);
    return [start, shiftDay(start, 6)];
  }
  if (view === "month") {
    const d = parseLocalDate(selected);
    return [
      localDateStr(new Date(d.getFullYear(), d.getMonth(), 1)),
      localDateStr(new Date(d.getFullYear(), d.getMonth() + 1, 0)),
    ];
  }
  return [selected, selected];
}

// 캘린더 pane 너비(드래그 조절 — 공용 usePaneResize). 캘린더는 트리보다 넓어야 읽히므로
// 기본 치수만 따로 준다: 최소 260 은 셀 안 날짜 원이 들어가는 하한.
const CAL_W_KEY = "amber.todo.cal-width";
const CAL_W_MIN = 260;
const CAL_W_MAX = 780;
const CAL_W_DEFAULT = 460;

export function TodoView({
  active,
  config,
  onOpenSettings,
}: {
  active: boolean;
  config: AppConfig | null;
  onOpenSettings: () => void;
}) {
  const [selected, setSelected] = useState(() => todayStr());
  const [cursor, setCursor] = useState(() => monthOf(todayStr()));
  // 선택 단위 — 'week' 면 캘린더가 주(월~일)를 고르는 판이 되고, 오른쪽은 주 할 일을 다룬다
  const [unit, setUnit] = useState<TodoUnit>(() =>
    localStorage.getItem(UNIT_KEY) === "week" ? "week" : "day",
  );
  useEffect(() => {
    localStorage.setItem(UNIT_KEY, unit);
  }, [unit]);
  const weekStart = weekStartOf(selected);
  const weekEnd = shiftDay(weekStart, 6);
  const [weekTodos, setWeekTodos] = useState<Todo[]>([]);
  const [weekCounts, setWeekCounts] = useState<Record<string, DayTodoCount>>({});

  const [todos, setTodos] = useState<Todo[]>([]);
  const [blocks, setBlocks] = useState<TimeBlock[]>([]);
  const [ttView, setTtView] = useState<TtView>(() => {
    const s = localStorage.getItem(TT_VIEW_KEY);
    return s === "week" || s === "month" ? s : "day";
  });
  useEffect(() => {
    localStorage.setItem(TT_VIEW_KEY, ttView);
  }, [ttView]);
  // 행에서 시간표로 보내던 길이 없어지면서(시계 버튼 제거) 자동 스크롤할 자리도 사라졌다.
  // 타입은 유지한다 — 시간표가 계속 받는 prop 이고, 다시 생기면 여기에 값을 넣으면 된다
  const ttFocus: { min: number; nonce: number } | null = null;
  const [counts, setCounts] = useState<Record<string, DayTodoCount>>({});
  // 휴가로 표시한 날짜 → 종류. 캘린더 그리드 범위만 들고 있는다(counts 와 같은 주기로 갱신)
  const [vacations, setVacations] = useState<Record<string, VacationKind>>({});
  // 리포트를 생성 중인 날짜 — 캘린더의 그날 점을 깜빡이게 한다
  const generatingDates = useReportGeneratingDates();
  const [overdue, setOverdue] = useState<Todo[]>([]);
  const [overdueOpen, setOverdueOpen] = useState(false);
  const [learned, setLearned] = useState<{ id: number; title: string }[]>([]);

  const [quick, setQuick] = useState("");
  const [editingId, setEditingId] = useState<number | null>(null);
  const [editText, setEditText] = useState("");
  const [addingChildFor, setAddingChildFor] = useState<number | null>(null);
  const [childInput, setChildInput] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // 자손이 딸린 항목 삭제 확인 — count 는 함께 사라질 자손 수
  const [confirmDelete, setConfirmDelete] = useState<{
    todo: Todo;
    count: number;
  } | null>(null);
  /** 이월 기록 한 줄 지우기 — 할 일 자체는 안 지우지만 이것도 지우는 동작이라 묻는다 */
  const [confirmRecord, setConfirmRecord] = useState<Todo | null>(null);

  const quickRef = useRef<HTMLInputElement>(null);
  const childInputRef = useRef<HTMLInputElement>(null);
  // 입력창은 blur 에도 저장한다(§ Esc 만 취소). Enter·Esc 로 이미 끝난 세션에서 unmount 시
  // blur 가 한 번 더 와도 중복 저장/되살아나지 않도록 '이미 정리됨'을 ref 로 기억한다.
  // reloadDay/reloadCounts 세대 번호 — 날짜·달을 빠르게 넘기면 옛 응답이 최신 화면을 덮는다
  const daySeq = useRef(0);
  const countsSeq = useRef(0);
  const weekSeq = useRef(0);
  const editDone = useRef(false);
  const childDone = useRef(false);
  const listRef = useRef<HTMLDivElement>(null);
  const detailRef = useRef<HTMLElement | null>(null); // ⌘F 검색 대상(체크리스트·리포트 전체)
  const stackRef = useRef<HTMLDivElement | null>(null);
  const todoCardRef = useRef<HTMLDivElement | null>(null);
  // 리포트를 굴리면 할 일 카드가 밀려 올라가고 리포트가 커진다 — 날짜/단위가 바뀌면 펼친다
  const unfoldStack = useStackCollapse(stackRef, todoCardRef, `${unit}:${selected}`);
  // 두 카드 사이 틈을 끌어 높이를 나눈다 — 끈 값은 날짜를 옮겨도 남는다
  const split = useStackSplit(stackRef, todoCardRef, unfoldStack);
  // 드래그 모델 소스 = **지금 그려진 목록**(일: todos·주: weekTodos) — 아래 rows 계산 뒤 대입.
  // 일 목록에 고정하면 주 모드에서 startDrag 가 행을 못 찾아 grip 이 조용히 죽는다.
  const dragRowsRef = useRef<Todo[]>([]);

  const pane = usePaneResize({
    storageKey: CAL_W_KEY,
    active,
    min: CAL_W_MIN,
    max: CAL_W_MAX,
    defaultWidth: CAL_W_DEFAULT,
  });

  // 할 일 트리 드래그 (포인터 기반 — WKWebView 에서 HTML5 DnD 보다 안정적).
  // Todoist 문법: **세로 = 삽입 위치, 가로 = 깊이(들여쓰기)**. 한 제스처로 재정렬과
  // 부모 변경(하위로 넣기·꺼내기·다른 부모로)을 모두 처리한다.
  // 피드백: 원본(서브트리째)은 접히고, 삽입 지점 아래 행들이 **실시간으로 밀려 gap 을 연다**
  // (0.35s ease-in-out — 추종 모션 예외, §9). 행 복제 오버레이가 커서를 1:1 로 따라오고, gap 안의 깊이만큼 들여쓴
  // 2px 삽입선이 같은 트랜지션으로 gap 과 함께 미끄러져 떨어질 곳을 보여준다.
  // 드래그 중 리렌더 없이 transform 명령형, 커밋은 놓을 때 한 번.
  function startDrag(e: ReactMouseEvent, id: number) {
    e.preventDefault();
    const listEl = listRef.current;
    if (!listEl) return;
    // 이월 고스트(다른 날로 옮겨간 행·그 기록)도 모델에 **남긴다** — 함께 밀리고, 그 하위로
    // 드롭해 부모 삼을 수 있다(하위 추가(+)와 같은 문법: 새 자식은 보는 날짜에 남고 부모는
    // 다른 날에 산다 — visibleRoots 가 그런 행을 그린다). 대신 커밋에서 둘을 거른다:
    //  · gone(라이브 행이 지워진 기록)은 부모가 될 수 없다 — resolveDrop 이 null 로 거절
    //  · sort_order 재부여는 이 날짜의 라이브 행만 — 고스트의 순서는 실제 날짜의 형제
    //    그룹 소속이라, 같이 매기면 그 날짜에서의 순서가 망가진다
    const cur = dragRowsRef.current;
    const node = cur.find((t) => t.id === id);
    if (!node || node.carried === 1) return; // 고스트 자체는 도착 날짜에서 다룬다(grip 도 없다)
    const goneIds = new Set(
      cur.filter((t) => t.gone === 1).map((t) => t.id),
    );
    const carriedIds = new Set(
      cur.filter((t) => t.carried === 1).map((t) => t.id),
    );

    // 트리 판단(플랫 행·서브트리·깊이 clamp·드롭 해석)은 전부 순수 모듈 lib/todoTree.ts.
    // 여기 남는 건 실측(rect)·오버레이 transform·DB 커밋뿐이다.
    // flattenSubset 인 이유: 이월로 부모만 다른 날에 있는 자식이 이 날 목록에 남을 수 있는데
    // (moveTodos 는 parent_id 를 안 건드린다), flattenTree 는 그런 행을 통째로 잃는다.
    const rows = flattenSubset(cur);
    const srcDepth = rows.find((r) => r.id === id)?.depth ?? 0;
    // 드래그 서브트리 — 자기 자신/자손 안으로는 못 들어간다 (후보에서 제외 = 순환 방지)
    const subtree = subtreeIds(cur, id);

    // 행 요소 맵 (실측은 원본을 접은 뒤 beginVisuals 에서 — 접힘 reflow 반영 좌표가 필요)
    const els = new Map<number, HTMLElement>();
    for (const el of Array.from(
      listEl.querySelectorAll<HTMLElement>(".todo-row[data-todo-id]"),
    )) {
      els.set(Number(el.dataset.todoId), el);
    }
    const srcRowEl = els.get(id);
    const srcUnitEl = listEl.querySelector<HTMLElement>(
      `.todo-unit[data-unit-id="${id}"]`,
    );
    if (!srcRowEl || !srcUnitEl) return;
    const srcRect = srcRowEl.getBoundingClientRect(); // 접기 전 — 오버레이 크기/grab 오프셋용
    const gapH = srcRect.height; // 서브트리는 오버레이 칩(+N)으로 접히므로 gap 은 한 행 높이
    // 삽입 후보 = 서브트리 제외 행들 (세로 순서 유지)
    const others = rows.filter((r) => !subtree.has(r.id) && els.has(r.id));
    const rects = new Map<number, DOMRect>();
    let listRect = listEl.getBoundingClientRect();
    // 목록은 카드 안의 스크롤 칸이고 손잡이 자리만큼 좌우로 넓혀 둔 여백이 있다(styles.css
    // .todo-card > .todo-listing). 삽입선은 이 칸 안의 absolute 라 좌표를 여백과 스크롤만큼 되돌린다.
    const listCss = getComputedStyle(listEl);
    const padL = parseFloat(listCss.paddingLeft) || 0;
    const padR = parseFloat(listCss.paddingRight) || 0;
    const padT = parseFloat(listCss.paddingTop) || 0;

    const startX = e.clientX;
    const startY = e.clientY;
    const grabX = e.clientX - srcRect.left;
    const grabY = e.clientY - srcRect.top;
    let moved = false;
    let overlay: HTMLDivElement | null = null;
    let line: HTMLDivElement | null = null;
    let slot: { idx: number; depth: number } | null = null;

    const beginVisuals = () => {
      document.body.classList.add("dragging-rows");
      listEl.classList.add("reordering"); // 드래그 중에만 밀림 트랜지션 활성
      // 원본(서브트리째) 접기 → 아래 행들이 자연 reflow 로 올라온 좌표를 실측
      srcUnitEl.style.display = "none";
      for (const r of others) {
        rects.set(r.id, els.get(r.id)!.getBoundingClientRect());
      }
      listRect = listEl.getBoundingClientRect();
      // 커서를 따라오는 행 복제 오버레이 (본문 + 자손 수 칩)
      overlay = document.createElement("div");
      overlay.className = "todo-drag-overlay";
      overlay.style.width = `${Math.min(srcRect.width, 420)}px`;
      const label = document.createElement("span");
      label.className = "todo-drag-label";
      label.textContent = node.content;
      overlay.appendChild(label);
      const descCount = subtree.size - 1;
      if (descCount > 0) {
        const chip = document.createElement("span");
        chip.className = "todo-drag-count";
        chip.textContent = `+${descCount}`;
        overlay.appendChild(chip);
      }
      document.body.appendChild(overlay);
      // 삽입선은 첫 배치 좌표가 정해진 뒤(apply)에 붙인다 — 미리 붙이면 (0,0)에서
      // 첫 슬롯까지 날아오는 트랜지션이 보인다
      line = document.createElement("div");
      line.className = "todo-drop-line";
    };

    const apply = (clientX: number, clientY: number) => {
      if (!overlay || !line) return;
      overlay.style.transform = `translate(${clientX - grabX}px, ${clientY - grabY}px)`;
      // 삽입 index: 커서 Y 가 중심을 지난 행 수 (others 는 세로 정렬 상태, 접힘 후 좌표)
      let idx = 0;
      for (const r of others) {
        const rc = rects.get(r.id)!;
        if (clientY > rc.top + rc.height / 2) idx++;
        else break;
      }
      const above = others[idx - 1] ?? null;
      const below = others[idx] ?? null;
      const desired = srcDepth + Math.round((clientX - startX) / INDENT);
      const depth = clampDropDepth(desired, above, below);
      slot = { idx, depth };
      // 밀림: 슬롯 아래 행 전부 gap 높이만큼 내려 자리를 비운다 (트랜지션은 .reordering CSS)
      for (let j = 0; j < others.length; j++) {
        const el = els.get(others[j].id)!;
        el.style.transform = j >= idx ? `translateY(${gapH}px)` : "";
      }
      // 삽입선: 열린 gap 의 세로 중앙 + 깊이만큼 들여쓴 왼쪽 (listing 좌표계).
      // 위치는 transform — 세로 이동은 행 밀림과 같은 트랜지션으로 함께 미끄러진다(styles.css)
      const y = below
        ? rects.get(below.id)!.top + gapH / 2
        : above
          ? rects.get(above.id)!.bottom + 4
          : listRect.top + padT + 2;
      const lx = padL + 10 + depth * INDENT;
      line.style.width = `${Math.max(0, listRect.width - padR - lx - 8)}px`;
      line.style.transform = `translate(${lx}px, ${y - listRect.top + listEl.scrollTop - 1}px)`;
      if (!line.isConnected) {
        listEl.appendChild(line); // 첫 배치 — 좌표를 갖고 붙어 그 자리에서 페이드인만
        requestAnimationFrame(() => line?.classList.add("on"));
      }
    };

    const onMove = (ev: MouseEvent) => {
      if (!moved) {
        if (
          Math.abs(ev.clientY - startY) < 5 &&
          Math.abs(ev.clientX - startX) < 5
        )
          return;
        moved = true;
        beginVisuals();
      }
      apply(ev.clientX, ev.clientY);
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      document.body.classList.remove("dragging-rows");
      // 트랜지션을 먼저 끄고(즉시 스냅) 밀림 transform 제거 + 원본 복원 → reload 결과가 정본
      listEl.classList.remove("reordering");
      for (const r of others) {
        const el = els.get(r.id);
        if (el) el.style.transform = "";
      }
      srcUnitEl.style.display = "";
      overlay?.remove();
      line?.remove();
      if (!moved || !slot) return;

      const drop = resolveDrop(cur, others, id, slot, goneIds); // null = 제자리·불가 슬롯
      if (!drop) return;
      const newParent = drop.newParentId;
      const oldParent = node.parent_id ?? null;
      // 고스트 형제는 재부여에서 제외 — 그 행들의 sort_order 는 실제 날짜의 그룹 것이다
      const liveOrder = drop.orderedSiblingIds.filter(
        (sid) => !carriedIds.has(sid),
      );
      void (async () => {
        try {
          if (newParent !== oldParent) await reparentTodo(id, newParent);
          await reorderTodos(liveOrder);
          // 완료 상태 재계산: 떠난 그룹(마지막 미완료가 빠졌을 수 있음) + 새 그룹
          await recomputeChainFrom(oldParent);
          if (newParent !== oldParent) await recomputeChainFrom(newParent);
          await reloadDay();
          await reloadWeek();
          void reloadCounts();
        } catch (err) {
          setError(errMsg(err));
        }
      })();
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }

  // 선택 날짜의 목록 + 밀린 할 일 + 이날 학습완료 개념
  // '언젠가' — 날짜에서 내려놓은 것들. 날짜와 무관하므로 선택 날짜가 바뀌어도 다시 읽지 않는다
  const [parked, setParked] = useState<Todo[]>([]);
  // 서랍 밖에 남아 있는 조상 행 — 카드가 "DEVOPS ›" 로 문맥을 되돌려 준다
  const [parkedAnc, setParkedAnc] = useState<TodoAncestor[]>([]);
  const [parkedOpen, setParkedOpen] = useState(
    () => localStorage.getItem(PARKED_KEY) === "1",
  );
  const reloadParked = useCallback(async () => {
    try {
      const [rows, anc] = await Promise.all([listParked(), listParkedAncestors()]);
      setParked(rows);
      setParkedAnc(anc);
    } catch (e) {
      setError(errMsg(e));
    }
  }, []);
  useEffect(() => {
    if (active) void reloadParked();
  }, [active, reloadParked]);
  useEffect(() => {
    localStorage.setItem(PARKED_KEY, parkedOpen ? "1" : "0");
  }, [parkedOpen]);

  // '오늘 후보' — 모듈 스토어라 탭을 옮겨도 계속 돈다(lib/todoSuggest)
  const suggest = useSuggest();

  /** 훑기 — 오늘 **실제로 움직인 것**을 모아 목록에 없는 할 일을 찾는다.
   *  수집기는 일간 리포트가 쓰는 것과 같다(report_collect): 저장소 이벤트와 AI 세션.
   *  둘 다 `gh` CLI 와 로컬 세션 파일을 읽는 Rust 쪽이라 MCP 커넥터 없이 동작한다. */
  async function lookAgain() {
    if (!config) return;
    const today = todayStr();
    await runSuggest({
      today: todos,
      overdue,
      anytime: parked,
      todayDate: today,
      config,
      // 수집은 runSuggest 안에서 일어난다 — 여기서 await 하면 로딩 표시가 그만큼 늦게 뜬다
      collect: async () => {
        const rc = await loadReportConfig();
        const ranked = rankedSources(rc);
        const gh = ranked.find((x) => x.id === "github");
        const sess = ranked.find((x) => x.id === "ai_sessions");
        // 오늘은 아직 안 끝났다 — 하루 끝이 아니라 **지금까지**를 본다
        const [startMs] = dayRangeMs(today);
        const digests = await reportCollect(
          {
            date: today,
            startMs,
            endMs: Date.now(),
            tzOffsetMin: new Date().getTimezoneOffset(),
            github: gh
              ? {
                  rank: gh.rank,
                  path: rc.githubPath || null,
                  repos: rc.githubRepos,
                  account: rc.githubAccount || null,
                }
              : null,
            aiSessions: sess
              ? { rank: sess.rank, claude: rc.sessionsClaude, codex: rc.sessionsCodex }
              : null,
            todos: null,
          },
          () => {},
        );
        return {
          activity: digests
            .filter((d) => d.ok && d.digest_md.trim())
            .map((d) => d.digest_md.trim())
            .join("\n\n"),
          // 같은 스위치가 리포트와 후보를 함께 다스린다 — 설정을 두 군데 두지 않는다
          mcpSources: config.provider === "claude" ? mcpSourcesFrom(rc) : [],
        };
      },
    });
  }

  /** 후보를 받아들인다 — 그때 비로소 todos 행이 된다. 목록에서는 빠진다(비우는 게 목표) */
  async function acceptSuggestion(index: number) {
    const item = suggest.items[index];
    if (!item) return;
    try {
      await createTodoRow(item.text, todayStr(), null, "day");
      dropSuggestion(index);
      await reloadCurrent();
      void reloadCounts();
    } catch (e) {
      setError(errMsg(e));
    }
  }

  /** 오늘 목록에서 내려놓는다 — 서브트리째. 부모만 내려놓으면 자식이 부모 없는 날짜에 남는다 */
  async function park(todo: Todo) {
    try {
      await parkSubtree(todo.id);
      if (todo.parent_id != null) await recomputeChainFrom(todo.parent_id);
      await reloadCurrent();
      void reloadCounts();
      void reloadParked();
    } catch (e) {
      setError(errMsg(e));
    }
  }

  /** 서랍에서 오늘로 올린다. 보고 있는 날짜가 아니라 **오늘**로 — 서랍은 날짜를 모르는 곳이고,
   *  꺼내는 동작의 뜻이 '지금 한다'이지 '이 날에 한다'가 아니다 */
  async function pull(todo: Todo) {
    try {
      // 붙은 자리는 원래 부모일 수도, 그 날짜에 새로 살아난 묶음일 수도 있다(unparkSubtree)
      const parentId = await unparkSubtree(todo.id, todayStr());
      // 내려놓는 동안 부모는 이 자식을 안 세고 완료로 넘어갔을 수 있다 — 돌아오면 다시 연다
      if (parentId != null) await recomputeChainFrom(parentId);
      await reloadCurrent();
      void reloadCounts();
      void reloadParked();
    } catch (e) {
      setError(errMsg(e));
    }
  }

  async function removeParked(todo: Todo) {
    try {
      await deleteTodo(todo.id);
      void reloadParked();
    } catch (e) {
      setError(errMsg(e));
    }
  }

  const reloadDay = useCallback(async () => {
    const seq = ++daySeq.current;
    try {
      const today = todayStr();
      const rows = await listTodos(selected);
      if (seq !== daySeq.current) return; // 그 사이 다른 날짜를 골랐다 — 밀려난 응답은 버린다
      setTodos(rows);
      const [ttFrom, ttTo] = ttRange(ttView, selected);
      const bl = await listBlocks(ttFrom, ttTo);
      // 지난 날에도 띄운다 — 그 날 적지 못한 일을 나중에 그 날로 옮겨 그 날의 기록으로 남긴다
      const ov = selected <= today ? await listOverdueOpen(selected) : [];
      const [start, end] = dayRangeMs(selected);
      const lr = await conceptsLearnedOn(start, end);
      if (seq !== daySeq.current) return;
      setBlocks(bl);
      setOverdue(ov);
      setLearned(lr);
      setError(null);
    } catch (e) {
      if (seq !== daySeq.current) return;
      setError(errMsg(e));
    }
  }, [selected, ttView]);

  // 선택한 주의 '주 할 일'. 이월·고스트 개념이 없어 일별 로직보다 단순하다.
  const reloadWeek = useCallback(async () => {
    const seq = ++weekSeq.current;
    try {
      const rows = await listWeekTodos(weekStart);
      if (seq !== weekSeq.current) return;
      setWeekTodos(rows);
      setError(null);
    } catch (e) {
      if (seq !== weekSeq.current) return;
      setError(errMsg(e));
    }
  }, [weekStart]);

  // 표시 중인 달 그리드 범위의 날짜별 개수 + 휴가 (캘린더 점·월 요약)
  const reloadCounts = useCallback(async () => {
    const seq = ++countsSeq.current;
    try {
      const dates = monthGridDates(cursor.year, cursor.month);
      const [from, to] = [dates[0], dates[dates.length - 1]];
      const rows = await listRangeRows(from, to);
      const vac = await listVacations(from, to);
      if (seq !== countsSeq.current) return; // 달을 연달아 넘겼다 — 옛 응답은 버린다
      // 날짜별로 묶어 목록 아래 요약과 같은 규칙(dayProgress)으로 센다
      const byDay = new Map<string, typeof rows>();
      for (const r of rows) {
        const list = byDay.get(r.day);
        if (list) list.push(r);
        else byDay.set(r.day, [r]);
      }
      const map: Record<string, DayTodoCount> = {};
      for (const [day, list] of byDay) {
        const p = dayProgress(list);
        if (p.total > 0) map[day] = { due_date: day, ...p };
      }
      setCounts(map);
      setVacations(vac);
      // 주 표식은 그 주 첫 칸에만 찍으므로 주 시작일 키로 따로 센다
      const wk = await listWeekCounts(weekStartOf(from), weekStartOf(to));
      if (seq !== countsSeq.current) return;
      const wmap: Record<string, DayTodoCount> = {};
      for (const r of wk) wmap[r.due_date] = r;
      setWeekCounts(wmap);
    } catch (e) {
      if (seq !== countsSeq.current) return;
      setError(errMsg(e));
    }
  }, [cursor]);

  useEffect(() => {
    if (active) void reloadDay();
  }, [active, reloadDay]);
  useEffect(() => {
    if (active) void reloadCounts();
  }, [active, reloadCounts]);
  useEffect(() => {
    if (active) void reloadWeek();
  }, [active, reloadWeek]);

  // 탭 진입 시 빠른 추가 입력에 포커스 (마찰 0)
  useEffect(() => {
    if (active) quickRef.current?.focus();
  }, [active]);

  // 창 포커스 복귀 시 갱신(다른 창 변경·자정 넘김 흡수). stale closure 방지용 ref.
  const activeRef = useRef(active);
  activeRef.current = active;
  const reloadDayRef = useRef(reloadDay);
  reloadDayRef.current = reloadDay;
  const reloadCountsRef = useRef(reloadCounts);
  reloadCountsRef.current = reloadCounts;
  const reloadWeekRef = useRef(reloadWeek);
  reloadWeekRef.current = reloadWeek;
  useEffect(() => {
    const onFocus = () => {
      if (!activeRef.current) return;
      void reloadDayRef.current();
      void reloadCountsRef.current();
      void reloadWeekRef.current();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);

  const refreshAll = () => {
    void reloadDay();
    void reloadCounts();
    void reloadWeek();
  };

  /** 지금 화면에 그려진 목록만 다시 읽는다 — 체크·이름변경처럼 그 목록 안에서 끝나는 변경용.
   *  주 모드에서 reloadDay 만 부르면 방금 누른 항목이 그대로 남아 안 먹힌 것처럼 보인다. */
  const reloadCurrent = () =>
    unit === "week" ? reloadWeek() : reloadDay();

  const goDate = (date: string) => {
    setSelected(date);
    setCursor(monthOf(date));
    setEditingId(null);
  };

  // 선택한 날의 휴가. 하루에 하나뿐이라(vacations.date PK) 상태는 '있다/없다' 둘뿐 —
  // kind=null 이 곧 해제다. 갱신은 reloadCounts 하나로 끝난다(캘린더가 유일한 표시처).
  const selectedVac = vacations[selected] ?? null;
  async function changeVacation(kind: VacationKind | null) {
    try {
      if (kind) await setVacation(selected, kind);
      else await removeVacation(selected);
      await reloadCounts();
    } catch (e) {
      setError(errMsg(e));
    }
  }

  /** keepFocus=false 는 blur 로 저장하는 경로 — 사용자가 방금 클릭한 곳에서 포커스를 뺏지 않는다 */
  async function add(keepFocus = true) {
    const content = quick.trim();
    if (!content || busy) return;
    setBusy(true);
    try {
      // 주 모드에서 적은 건 요일이 없는 '이번 주' 항목 — due_date 는 그 주 시작일이 된다
      if (unit === "week") await createTodo(content, weekStart, null, "week");
      else await createTodo(content, selected);
      setQuick("");
      refreshAll();
    } catch (e) {
      setError(errMsg(e));
    } finally {
      setBusy(false);
      if (keepFocus) quickRef.current?.focus();
    }
  }

  // 메인 목록 토글 — 다단계 완료 전파. 어떤 노드든 그 서브트리 전체를 같은 상태로 하향 전파하고,
  // 위로는 조상 체인의 완료 상태를 재계산(자식이 모두 완료면 부모도 완료).
  // 전파 결과를 정확히 반영하려고 토글 후 reloadDay (정렬은 sort_order 고정이라 행 안 튐).
  async function toggle(t: Todo) {
    const next: 0 | 1 = t.done === 1 ? 0 : 1;
    try {
      await setSubtreeDone(t.id, next);
      await recomputeChainFrom(t.parent_id);
      await reloadCurrent();
      void reloadCounts();
    } catch (e) {
      setError(errMsg(e));
    }
  }

  // 밀린 스트립 항목 토글 — 메인 토글과 같은 전파(하향 서브트리 + 상향 재계산). 예전엔 단일 행만
  // 바꿔서 마지막 자식을 완료해도 부모가 스트립에 남았다. 완료하면 스트립에서 빠지므로 전체 갱신.
  async function toggleOverdue(t: Todo) {
    const next: 0 | 1 = t.done === 1 ? 0 : 1;
    try {
      await setSubtreeDone(t.id, next);
      await recomputeChainFrom(t.parent_id);
      refreshAll();
    } catch (e) {
      setError(errMsg(e));
    }
  }

  function startEdit(t: Todo) {
    editDone.current = false;
    setEditingId(t.id);
    setEditText(t.content);
  }

  /** 편집 칸을 글 높이에 맞춘다. 이 WebView 에는 field-sizing 이 없어 직접 잰다 */
  function growToFit(el: HTMLTextAreaElement | null) {
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${el.scrollHeight + (el.offsetHeight - el.clientHeight)}px`;
  }

  /** 편집 취소(Esc) — 저장하지 않고 닫는다 */
  function cancelEdit() {
    editDone.current = true;
    setEditingId(null);
  }

  async function saveEdit(t: Todo) {
    if (editDone.current) return; // Enter/Esc 로 이미 끝난 세션 (unmount blur 중복 방지)
    editDone.current = true;
    const content = editText.trim();
    setEditingId(null);
    if (!content || content === t.content) return; // 빈 값·무변경은 취소로 처리
    try {
      await updateTodoContent(t.id, content);
      void reloadCurrent();
    } catch (e) {
      setError(errMsg(e));
    }
  }

  // 삭제는 서브트리째라 비가역이다 — 자손이 있을 때만 확인을 받는다(DESIGN §8: 확인 모달 남발 금지).
  // 홑 항목(대부분)은 예전처럼 원클릭. 자손 수는 트리 모듈이 세고, 밀린 스트립 행은 그 스트립에서 센다.
  function askRemove(todo: Todo, isOverdue: boolean) {
    // 기록 줄(gone)은 이미 없는 행이라 지울 자손이 아니다 — 분모에서 빼야 확인 개수가 맞다
    const n = descendantCount(
      isOverdue ? overdue : todos.filter((x) => x.gone !== 1),
      todo.id,
    );
    // 하위가 없어도 묻는다. 예전엔 바로 지웠는데, **지우는 동작에 예외를 두는 순간**
    // "어떤 건 묻고 어떤 건 안 묻는다"가 되어 손이 먼저 나간다(§3 파괴 동작).
    setConfirmDelete({ todo, count: n });
  }

  async function remove(t: Todo) {
    setConfirmDelete(null);
    try {
      await deleteTodo(t.id);
      // 서브트리를 지웠으니 부모 완료 상태 재계산(마지막 미완료 자식이 사라졌을 수 있음)
      await recomputeChainFrom(t.parent_id);
      refreshAll();
    } catch (e) {
      setError(errMsg(e));
    }
  }

  // 이월 기록 한 줄 치우기 — 라이브 행은 이미 없으니 지울 대상은 '이 날짜의 기록'뿐이다.
  async function dropRecord(t: Todo) {
    try {
      setConfirmRecord(null);
      await removeCarry(t.id, selected);
      refreshAll();
    } catch (e) {
      setError(errMsg(e));
    }
  }

  /** 밀린 할 일을 보고 있는 날(오늘 또는 지난 날)로 옮긴다 */
  async function moveHere(ids: number[]) {
    if (!ids.length) return;
    try {
      // 완료 재계산을 하지 않는다 — 옮기는 건 끝내는 게 아니다(lib/todos.moveTodos 주석)
      await moveTodos(ids, selected);
      refreshAll();
    } catch (e) {
      setError(errMsg(e));
    }
  }

  // 하위 항목 추가 (부모 hover '+하위'). 추가 후 부모 완료 재계산 + 입력 유지(연속 추가)
  async function addChild(parentId: number, keepFocus = true) {
    const content = childInput.trim();
    if (!content || busy) return;
    setBusy(true);
    try {
      // 자식은 부모와 같은 좌표를 써야 한다 — 주 항목 아래에 scope='day' 자식을 만들면
      // 그 자식은 주 목록에도, 그 날짜 목록에도 안 보이는 유령이 된다
      if (unit === "week") {
        await createTodo(content, weekStart, parentId, "week");
      } else {
        await createTodo(content, selected, parentId);
      }
      await recomputeChainFrom(parentId);
      setChildInput("");
      if (unit === "week") await reloadWeek();
      else await reloadDay();
      void reloadCounts();
    } catch (e) {
      setError(errMsg(e));
    } finally {
      setBusy(false);
      if (keepFocus) childInputRef.current?.focus();
    }
  }

  const today = todayStr();
  const isToday = selected === today;
  // 부모가 이 날에 없는 항목(이월로 부모만 다른 날에 있는 자식)도 루트로 그린다 —
  // childrenIn(todos, null) 로만 고르면 그런 행이 어느 날에도 안 보인다
  const topLevel = visibleRoots(todos);
  // 주 목록도 같은 트리 렌더를 탄다 — 하위 항목·드래그·완료 전파가 전부 같은 모델이다.
  // renderUnit 안에서 childrenOf 를 쓰므로, 그 소스도 단위에 맞춰 갈아준다.
  const weekTop = visibleRoots(weekTodos);
  const rows = unit === "week" ? weekTodos : todos;
  dragRowsRef.current = rows;
  const childrenOf = (pid: number) => childrenIn(rows, pid);
  // 하단 진행률은 달력 칸과 같은 규칙으로 센다(todoTree.dayProgress) — 넘긴 줄도 그 날 한 일이고,
  // 묶음 머리글은 일이 아니라 제목이다. 최상위 줄만 세던 때는 묶음 셋인 날이 '1 of 1'로 나왔다.
  const progress = dayProgress(todos);
  // 밀린 목록도 본문처럼 계층으로 — 부모가 빠질 수 있는 부분 집합이라 flattenSubset
  // 렌더 본문에서 계산하면 빠른 추가 입력의 키 입력마다 재계산된다 (overdue 는 안 바뀌는데도)
  const overdueRows = useMemo(() => flattenSubset(overdue), [overdue]);
  // 렌더마다 Map 을 새로 만들면 밀린 항목이 수천 개 쌓인 날 키 입력마다 그 비용을 낸다
  const overdueById = useMemo(
    () => new Map(overdue.map((o) => [o.id, o])),
    [overdue],
  );

  // 파라미터를 todo 로 둔다 — t 로 줄이면 i18n 의 t() 를 가려서(shadowing) 번역 호출이 깨진다
  function renderRow(todo: Todo, opts?: { overdue?: boolean; group?: boolean }) {
    const isOverdue = opts?.overdue ?? false;
    // 묶음 머리글 — 최상위에서 하위를 거느린 행. 체크박스를 떼고 작은 대문자 + 가는 선으로 내린다.
    // 왜: 모든 행이 같은 빈 원으로 시작하면 그 열은 정보가 아니라 무늬가 된다. 그리고 컨테이너는
    // 원래 체크하는 물건이 아니다 — 하위가 다 끝나면 recomputeChainFrom 이 알아서 닫아 준다.
    const isGroup = opts?.group ?? false;
    // 이월 고스트 — 이 날짜에 있었지만 다른 날로 넘어간 행. **체크는 된다**(그게 요점: 어제
    // 화면에서 끝내면 그 할 일이 완료되고 도착 날짜에도 체크된 채로 남는다). 편집·드래그·
    // 삭제·하위추가는 막는다 — 그 할 일이 지금 사는 곳은 도착 날짜라 거기서 다루게 한다.
    const isCarried = !isOverdue && todo.carried === 1;
    // 라이브 행이 사라진 기록 — 그 날 이런 게 있었다는 줄. 완료할 할 일이 더는 없으므로
    // 체크도 막는다(살아있는 고스트와 다른 점은 그것과, 갈 곳이 없어 '→ 날짜' 뱃지가 없는 것).
    const isGone = isCarried && todo.gone === 1;
    const readOnly = isOverdue || isCarried;
    const onToggle = () => {
      if (isGone) return;
      if (isOverdue) toggleOverdue(todo);
      else toggle(todo);
    };
    // 진행 배지는 **끝낼 수 있는 하위**만 센다 — 라이브 행이 사라진 기록(gone)은 체크할
    // 대상이 아니라 분모에만 남아 부모가 영원히 안 닫히게 만든다(0014 가 고친 것).
    const kids = isOverdue
      ? []
      : childrenOf(todo.id).filter((k) => k.gone !== 1);
    const kidsDone = kids.filter((k) => k.done === 1).length;
    return (
      <div
        className={`todo-row ${isGroup ? "todo-group" : ""} ${todo.done === 1 ? "done" : ""} ${isCarried ? "carried" : ""} ${isGone ? "gone" : ""}`}
        data-todo-id={todo.id}
      >
        {!readOnly && (
          <span
            className="todo-grip"
            title={t("todos.row.grip")}
            aria-hidden="true"
            onMouseDown={(e) => startDrag(e, todo.id)}
          >
            <Icon name="grip" size={14} />
          </span>
        )}
        {!isGroup && (
          <Checkbox
            checked={todo.done === 1}
            onChange={onToggle}
            label={todo.content}
          />
        )}
        {editingId === todo.id && !readOnly ? (
          // textarea — Shift+Enter 로 줄을 바꾼다(Enter 는 저장). 글이 늘면 칸도 따라 자란다
          <textarea
            ref={growToFit}
            className="input todo-edit"
            autoFocus
            rows={1}
            value={editText}
            onChange={(e) => {
              setEditText(e.target.value);
              growToFit(e.target);
            }}
            onFocus={(e) => {
              // 끝에 커서 — 여러 줄 글을 열면 첫 줄 맨 앞에 서 있어서 이어 쓰려면 끝까지 가야 했다
              const n = e.target.value.length;
              e.target.setSelectionRange(n, n);
            }}
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing) return;
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                void saveEdit(todo);
              }
              if (e.key === "Escape") cancelEdit();
            }}
            // 바깥을 클릭해도 편집 내용을 버리지 않는다 — 취소는 Esc
            onBlur={() => void saveEdit(todo)}
          />
        ) : (
          <span
            className="todo-text"
            title={isGone ? t("todos.row.goneRecord") : undefined}
            onClick={() => (readOnly ? onToggle() : startEdit(todo))}
          >
            {todo.content}
          </span>
        )}

        {isGroup && <span className="todo-group-rule" aria-hidden="true" />}

        {kids.length > 0 && (
          <span className="todo-progress" title={t("todos.row.progress")}>
            {kidsDone}/{kids.length}
          </span>
        )}

        {isOverdue ? (
          // 밀린 스트립: 원래 날짜 + 가져오기/버리기 — 발견성 위해 항상 표시(hover 오버레이 아님)
          <span className="todo-overdue-actions">
            <span className="todo-row-date">{formatDayShort(todo.due_date)}</span>
            <Button
              size="sm"
              onClick={() => void moveHere([todo.id])}
            >
              {t(isToday ? "todos.overdue.moveOne" : "todos.overdue.moveOneDay")}
            </Button>
            <Tooltip label={t("common.delete")}>
              <Button
                aria-label={t("common.delete")}
                variant="danger" size="icon-sm"
                onClick={() => askRemove(todo, true)}
              >
                <Icon name="trash" size={13} />
              </Button>
            </Tooltip>
          </span>
        ) : isGone ? (
          // 기록만 남은 줄: '→ 날짜' 뱃지도, '삭제됨' 표식도 달지 않는다 — 오늘 지운 일이
          // 어제 화면에 스탬프로 찍히면 안 된다(migrations/0014). 대신 기록이 자립했으므로
          // 이 날짜에서 따로 치울 수 있다(라이브 행과 달리 지울 게 이 한 줄뿐이라 즉시 삭제).
          <span className="row-actions" onClick={(e) => e.stopPropagation()}>
            <Tooltip label={t("todos.row.removeRecord")}>
              <Button
                aria-label={t("todos.row.removeRecord")}
                variant="danger" size="icon-sm"
                onClick={() => setConfirmRecord(todo)}
              >
                <Icon name="trash" size={13} />
              </Button>
            </Tooltip>
          </span>
        ) : isCarried ? (
          // 이월 고스트: 편집/삭제는 그 할 일이 지금 사는 도착 날짜에서 한다. 단 **하위 추가는
          // 된다** — 체크처럼 '그 날의 기록'을 채우는 행위라서다: 그 날 실제로 한 일이 뒤늦게
          // 기억나면 여기서 추가·체크해 원래 날짜에 남긴다(새 자식의 due_date 는 보는 날짜).
          <>
            <span className="row-actions" onClick={(e) => e.stopPropagation()}>
              <Tooltip label={t("todos.row.addChild")}>
                <Button
                  aria-label={t("todos.row.addChild")}
                  size="icon-sm"
                  onClick={() => {
                    childDone.current = false;
                    setAddingChildFor(todo.id);
                    setChildInput("");
                  }}
                >
                  <Icon name="plus" size={13} />
                </Button>
              </Tooltip>
            </span>
            <span
              className="todo-row-date todo-carried-to"
              title={t("todos.row.carriedTo", {
                date: formatDayLong(todo.due_date),
              })}
            >
              <Icon name="chevron-right" size={12} />
              {formatDayShort(todo.due_date)}
            </span>
          </>
        ) : (
          // 메인 목록: 하위추가/편집/삭제는 hover 오버레이(레이아웃을 밀지 않음)
          <span className="row-actions" onClick={(e) => e.stopPropagation()}>
            <Tooltip label={t("todos.row.addChild")}>
              <Button
                aria-label={t("todos.row.addChild")}
                size="icon-sm"
                onClick={() => {
                  childDone.current = false;
                  setAddingChildFor(todo.id);
                  setChildInput("");
                }}
              >
                <Icon name="plus" size={13} />
              </Button>
            </Tooltip>
            <Tooltip label={t("todos.row.park")}>
              <Button
                aria-label={t("todos.row.park")}
                size="icon-sm"
                onClick={() => void park(todo)}
              >
                <Icon name="arrow-right" size={13} />
              </Button>
            </Tooltip>
            {/* 이름 변경 버튼은 두지 않는다 — 글자를 클릭하면 바로 인라인 편집이고(.todo-text 의
                cursor: text 가 그걸 말한다), 같은 일을 하는 아이콘을 하나 더 두면 hover 줄만
                길어진다. 아이콘은 **글자를 눌러서는 할 수 없는 일**에만 쓴다. */}
            <Tooltip label={t("common.delete")}>
              <Button
                aria-label={t("common.delete")}
                variant="danger" size="icon-sm"
                onClick={() => askRemove(todo, false)}
              >
                <Icon name="trash" size={13} />
              </Button>
            </Tooltip>
          </span>
        )}
      </div>
    );
  }

  // 항목 유닛(항목 + 그 서브트리) 재귀 렌더. 각 유닛은 data-parent-id 로 형제 그룹을 표시(드래그용),
  // depth>0 이면 marginLeft 로 들여쓴다(중첩이 겹쳐 단계마다 더 들어간다).
  function renderUnit(node: Todo, depth: number) {
    // 최상위에서 하위를 거느린 것만 머리글이다. 하위가 없으면 그냥 할 일이고,
    // 하위의 하위는 계속 할 일이다 — 깊이가 아니라 **역할**이 모양을 정한다
    const isGroup = depth === 0 && childrenOf(node.id).length > 0;
    return (
      <div
        key={node.id}
        className={`todo-unit ${isGroup ? "is-group" : ""}`}
        data-unit-id={node.id}
        data-parent-id={node.parent_id == null ? "root" : String(node.parent_id)}
        style={depth > 0 ? { marginLeft: INDENT } : undefined}
      >
        {renderRow(node, { group: isGroup })}
        {childrenOf(node.id).map((c) => renderUnit(c, depth + 1))}
        {addingChildFor === node.id && (
          <div className="todo-row todo-subadd" style={{ marginLeft: INDENT }}>
            <input
              ref={childInputRef}
              className="input todo-edit"
              autoFocus
              placeholder={t("todos.child.placeholder")}
              value={childInput}
              onChange={(e) => setChildInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.nativeEvent.isComposing) return;
                if (e.key === "Enter") void addChild(node.id);
                if (e.key === "Escape") {
                  childDone.current = true;
                  setAddingChildFor(null);
                  setChildInput("");
                }
              }}
              // 바깥을 클릭하면 적던 하위 항목을 버리지 않고 저장하며 닫는다 — 취소는 Esc
              onBlur={() => {
                if (childDone.current) return;
                childDone.current = true;
                setAddingChildFor(null);
                if (childInput.trim()) void addChild(node.id, false);
                else setChildInput("");
              }}
            />
          </div>
        )}
      </div>
    );
  }

  return (
    <div
      className="body todo-body"
      {...pane.bodyProps}
      style={{
        ...pane.bodyProps.style,
        // 서랍 칸을 **명시**해야 여닫기를 전이할 수 있다 — 암묵 트랙은 전이할 대상이 없다
        gridTemplateColumns: `${pane.width}px 1fr ${parkedOpen ? PARKED_W : 0}px`,
      }}
    >
      <aside className="list todo-cal-pane">
        <MiniCalendar
          year={cursor.year}
          month={cursor.month}
          selected={selected}
          today={today}
          counts={counts}
          vacations={vacations}
          generating={generatingDates}
          unit={unit}
          onUnitChange={setUnit}
          weekCounts={weekCounts}
          onSelect={goDate}
          onCursor={(y, m) => setCursor({ year: y, month: m })}
        />
        <DayTimetable
          view={ttView}
          onViewChange={setTtView}
          date={selected}
          days={
            ttView === "week"
              ? Array.from({ length: 7 }, (_, i) =>
                  shiftDay(weekStartOf(selected), i),
                )
              : [selected]
          }
          today={today}
          active={active}
          blocks={blocks}
          todos={todos}
          focus={ttFocus}
          onChanged={() => void reloadDay()}
          onError={setError}
          onSelectDate={goDate}
        />
      </aside>

      <div {...pane.resizerProps} />

      <section className="detail" ref={detailRef}>
        <PageFind containerRef={detailRef} active={active} />
        {error && <div className="error-note">{error}</div>}

        {/* 할 일 카드 — 왼쪽의 달력/시간표 카드와 같은 문법이다. **날짜 줄이 카드의 머리 띠**다:
            달력 카드가 월 제목과 ‹ › 를 카드 안에 두듯, 이 날짜의 제목과 이동도 카드 안에 둔다.
            카드 밖 맨바닥에 두면 판 위에서 이 줄만 혼자 떠 보인다(카드 판 §7). */}
        {/* 카드 묶음 — 둥근 틀 하나로 자른다. 리포트를 읽으려고 굴리면 할 일 카드가 이 틀 위로 밀려
            올라가고(useStackCollapse) 리포트가 그만큼 커진다. 밀려 나가는 카드도 둥근 모서리로 잘린다 */}
        <div className="todo-stack" ref={stackRef}>
        <div className="todo-card" ref={todoCardRef}>
        <div className="detail-head todo-head">
          <h1 className="detail-title">
            {unit === "week"
              ? t("todos.week.title", {
                  range: `${formatDayShort(weekStart)} – ${formatDayShort(weekEnd)}`,
                })
              : formatDayLong(selected)}
          </h1>
          {/* 휴가 — 날짜 제목 옆(왼쪽 그룹)에 둔다. 이 날에 붙는 성질이라 날짜와 함께 읽히고,
              오른쪽 날짜 이동(오늘 ‹ ›)과 섞이지 않는다(오클릭 방지).
              꺼짐/켜짐이 같은 자리·같은 크기의 Select 하나다 — 꺼짐은 표준 트리거,
              켜짐은 노랑 필(DESIGN §2·§3). 누르면 곧장 쓰이지 않고 종류 목록이 열린다. */}
          {/* 휴가는 하루에 거는 표식이라 주 모드에서는 숨긴다 */}
          {unit === "week" ? null : (
            <div className={`todo-vac ${selectedVac ? "on" : "off"}`}>
              <Select<VacationKind | "">
                value={selectedVac ?? ""}
                placeholder={t("todos.vac.set")}
                options={[
                  ...VACATION_KINDS.map((k) => ({
                    value: k as VacationKind | "",
                    label: vacationLabel(k),
                  })),
                  // 해제는 이미 잡혀 있을 때만 — 빈 상태에서 '해제'는 고를 게 없다
                  ...(selectedVac
                    ? [{ value: "" as VacationKind | "", label: t("todos.vac.clear") }]
                    : []),
                ]}
                onChange={(v) => void changeVacation(v || null)}
              />
            </div>
          )}
          <span className="spacer" />
          {/* 캘린더 앱 표준: [오늘] ‹ › — 오늘이면 '오늘' 버튼 비활성(이미 오늘임을 표시) */}
          <div className="todo-nav">
            <Button
              size="sm"
              onClick={() => goDate(today)}
              disabled={isToday}
            >
              {t("todos.today")}
            </Button>
            <Tooltip label={t("todos.nav.prevDay")}>
              <Button
                aria-label={t("todos.nav.prevDay")}
                variant="ghost" size="icon"
                onClick={() => goDate(shiftDay(selected, unit === "week" ? -7 : -1))}
              >
                <Icon name="chevron-left" size={16} />
              </Button>
            </Tooltip>
            <Tooltip label={t("todos.nav.nextDay")}>
              <Button
                aria-label={t("todos.nav.nextDay")}
                variant="ghost" size="icon"
                onClick={() => goDate(shiftDay(selected, unit === "week" ? 7 : 1))}
              >
                <Icon name="chevron-right" size={16} />
              </Button>
            </Tooltip>
          </div>
          {/* '언젠가' 토글 — 사이드 패널 토글은 오른쪽 위 구석이 자리다. 가장자리에 세로 탭을
              세우면 스크롤바와 붙어 창에 붙은 군더더기로 읽히고, 닫혀 있는데도 폭을 먹는다.
              날짜 이동과 같은 줄이되 구분선으로 가른다 — 이건 날짜를 바꾸는 버튼이 아니다. */}
          {unit === "day" && (
            <Button
              size="sm"
              className={`todo-parked-toggle ${parkedOpen ? "on" : ""}`}
              aria-pressed={parkedOpen}
              onClick={() => setParkedOpen((v) => !v)}
            >
              <Icon name="panel" size={14} />
              {t("todos.drawer.title")}
              {parked.length + suggest.items.length > 0 && (
                <span className="todo-parked-n">{parked.length + suggest.items.length}</span>
              )}
            </Button>
          )}
        </div>

        {/* 밀린 할 일은 '오늘 계획의 재료'라 날짜 바로 아래. 입력창과 그 입력이 들어갈 목록
            사이에 끼우면 타이핑한 것이 무관한 블록 아래에 나타나 매핑이 깨진다(DESIGN §7).
            지난 날에도 뜬다(그 날로 옮겨 기록한다). 비어 있는 날만으로 좁히지 않는다 — 하나를 옮기는
            순간 그 날이 비지 않아 나머지가 사라진다. 앞날은 아직 밀린 게 아니라 띄우지 않는다. */}
        {unit === "day" && selected <= today && overdue.length > 0 && (
          <div className={`todo-overdue ${overdueOpen ? "open" : ""}`}>
            <div
              className="todo-overdue-head"
              onClick={() => setOverdueOpen((v) => !v)}
            >
              <span className="todo-overdue-caret">
                <Icon name="chevron-right" size={14} />
              </span>
              <b>{t("todos.overdue.title")}</b>
              <span className="todo-overdue-cnt">{overdue.length}</span>
              <span className="spacer" />
              <Button
                size="sm"
                onClick={(e) => {
                  e.stopPropagation();
                  void moveHere(overdue.map((o) => o.id));
                }}
              >
                {t(isToday ? "todos.overdue.moveAll" : "todos.overdue.moveAllDay")}
              </Button>
            </div>
            <div className="todo-overdue-body">
              <div className="todo-overdue-inner">
                {overdueRows.slice(0, OVERDUE_LIMIT).map((r) => (
                  <div
                    key={r.id}
                    style={
                      r.depth ? { marginLeft: r.depth * INDENT } : undefined
                    }
                  >
                    {renderRow(overdueById.get(r.id)!, { overdue: true })}
                  </div>
                ))}
                {overdue.length > OVERDUE_LIMIT && (
                  <div className="hint todo-overdue-more">
                    {t("todos.overdue.more", { n: overdue.length - OVERDUE_LIMIT })}
                  </div>
                )}
              </div>
            </div>
          </div>
        )}

        <div className="todo-quick">
          <span className="todo-quick-ico">
            <Icon name="plus" size={15} />
          </span>
          <input
            ref={quickRef}
            className="input todo-quick-input"
            placeholder={
              unit === "week" ? t("todos.week.add") : t("todos.quick.placeholder")
            }
            value={quick}
            onChange={(e) => setQuick(e.target.value)}
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing) return;
              if (e.key === "Enter") void add();
              if (e.key === "Escape") setQuick("");
            }}
            // 바깥을 클릭해도 적던 할 일을 잃지 않는다 — 비우려면 Esc
            onBlur={() => void add(false)}
          />
        </div>

        <div className="todo-listing" ref={listRef}>
          {unit === "week" ? (
            weekTodos.length === 0 ? (
              <div className="hint todo-day-empty">{t("todos.week.empty")}</div>
            ) : (
              weekTop.map((p) => renderUnit(p, 0))
            )
          ) : todos.length === 0 ? (
            <div className="hint todo-day-empty">{t("todos.empty.day")}</div>
          ) : (
            topLevel.map((p) => renderUnit(p, 0))
          )}
        </div>

        {unit === "week" ? (
          <div className="detail-meta">
            {weekTodos.length > 0 &&
              `${t("todos.week.done", {
                total: weekTodos.length,
                done: weekTodos.filter((w) => w.done === 1).length,
              })} · `}
            {t("todos.week.hint")}
          </div>
        ) : (
          progress.total > 0 && (
            <div className="detail-meta">
              {t("todos.meta.done", progress)}
            </div>
          )
        )}
        </div>

        {/* 할 일 / 리포트 높이 손잡이 — 두 카드 사이 틈이 곧 잡을 곳이다(선 없음, 커서만 row-resize) */}
        <div {...split} />

        {/* key={selected} — 날짜별로 패널을 격리. 생성 중 다른 날짜로 넘어가도 로딩/스트리밍 상태가
            새 날짜로 새지 않는다(진행 중 생성은 백그라운드에서 계속 저장됨) */}
        {unit === "day" && (
          <DailyReportPanel
            key={selected}
            date={selected}
            config={config}
            active={active}
            onOpenSettings={onOpenSettings}
          />
        )}

        {/* 주간 리포트 — 캘린더가 '주' 단위일 때만. 그 모드가 곧 '이번 주를 보겠다'는 뜻이라
            접힘 단계를 두지 않는다. key 가 주 시작일이라 주 안에서 날짜를 옮겨도 상태가 유지된다 */}
        {unit === "week" && (
          <WeeklyReportPanel
            key={weekStart}
            weekStart={weekStart}
            config={config}
            active={active}
            onOpenSettings={onOpenSettings}
          />
        )}

        {learned.length > 0 && (
          <div className="todo-learned">
            <div className="todo-learned-label">
              {t("todos.learned.label", { n: learned.length })}
            </div>
            <div className="todo-learned-chips">
              {learned.map((c) => (
                <button
                  key={c.id}
                  className="chip btn-like"
                  title={t("todos.learned.open")}
                  onClick={() => openConceptInApp(c.id)}
                >
                  {c.title}
                </button>
              ))}
            </div>
          </div>
        )}
        </div>
      </section>

      {/* '언젠가' 서랍 — .body 그리드의 **암묵 3열**에 얹는다(grid-column: 3).
          usePaneResize 가 gridTemplateColumns 를 인라인으로 잡고 있어서, 명시 열을 늘리면
          손잡이와 싸운다. 암묵 열은 내용 폭으로 잡히고 2열의 1fr 이 나머지를 가져간다.
          일 단위에서만 — 주 목록은 이번 주라는 기한이 있어 '날짜 없음'과 섞이지 않는다 */}
      {unit === "day" && (
        <TodoDrawer
          rows={parked}
          ancestors={parkedAnc}
          suggest={suggest}
          open={parkedOpen}
          onClose={() => setParkedOpen(false)}
          onRun={() => void lookAgain()}
          onAccept={(i) => void acceptSuggestion(i)}
          onPull={(todo) => void pull(todo)}
          onDelete={(todo) => void removeParked(todo)}
        />
      )}

      <ConfirmDelete
        open={confirmDelete != null}
        title={t("todos.delete.title")}
        name={confirmDelete?.todo.content ?? ""}
        body={
          confirmDelete && confirmDelete.count > 0
            ? t("todos.delete.confirm", { name: "{name}", n: confirmDelete.count })
            : t("todos.delete.confirmOne", { name: "{name}" })
        }
        onCancel={() => setConfirmDelete(null)}
        onConfirm={() => confirmDelete && void remove(confirmDelete.todo)}
      />

      <ConfirmDelete
        open={confirmRecord != null}
        title={t("todos.record.deleteTitle")}
        name={confirmRecord?.content ?? ""}
        body={t("todos.record.deleteConfirm", { name: "{name}" })}
        onCancel={() => setConfirmRecord(null)}
        onConfirm={() => confirmRecord && void dropRecord(confirmRecord)}
      />
    </div>
  );
}
