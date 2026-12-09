// 할 일 카드와 리포트 카드 사이의 틈을 위아래로 끌어 두 카드의 높이를 나눈다.
//
// 끈 값은 할 일 카드의 **최대 높이**다(고정 높이가 아니다). 할 일이 적은 날 카드가 빈 칸으로
// 부풀지 않고, 남는 높이는 늘 리포트가 채운다. 끈 적이 없으면 값이 없고 예전처럼 리포트가 먼저
// 줄어든다. 더블클릭하면 그 상태로 돌아간다.
//
// 끄는 동안 React 상태를 쓰지 않는다 — 매 mousemove 마다 할 일 목록 전체가 다시 그려진다.
// 스타일을 직접 바꾸고 놓을 때 한 번 저장한다(useStackCollapse 와 같은 이유).

import { useEffect, type MouseEvent as ReactMouseEvent, type RefObject } from "react";
import { t } from "./i18n";

const KEY = "amber.todo.split";
/** styles.css `.todo-stack > .todo-card` 의 min-height 와 같은 값 */
export const CARD_MIN = 160;
/** styles.css 의 끈 상태 리포트 min-height 와 같은 값 — 머리 띠와 본문 몇 줄 */
export const REPORT_MIN = 120;
/** 본문이 있는 리포트 — styles.css 가 이때만 리포트를 할 일보다 먼저 줄인다(같은 선택자) */
const GROWING = ":has(.report-body, .note-stream-body, .report-edit-split)";

/** 리포트가 더 줄지 않는 높이. 본문이 있으면 REPORT_MIN, 없으면(생성 전, 수집 중) 제 내용 높이다 —
 *  짧은 리포트를 120px 로 늘려 세우면 끈 뒤에 할 일 칸이 오히려 줄어든다 */
function reportFloor(report: HTMLElement): number {
  if (report.matches(GROWING)) return REPORT_MIN;
  const head = report.querySelector<HTMLElement>(":scope > .report-head");
  const scroll = report.querySelector<HTMLElement>(":scope > .report-scroll");
  const border = report.offsetHeight - report.clientHeight;
  return (head?.offsetHeight ?? 0) + (scroll?.scrollHeight ?? 0) + border;
}

/**
 * 끄는 중의 할 일 카드 높이(순수 함수 — 테스트가 붙는 자리).
 * start: 잡을 때 보이던 카드 높이, dy: 그 뒤 커서 이동, reportRoom: 리포트가 내줄 수 있는 높이
 */
export function clampSplit(start: number, dy: number, reportRoom: number): number {
  const hi = Math.max(CARD_MIN, start + Math.max(0, reportRoom));
  return Math.round(Math.min(hi, Math.max(CARD_MIN, start + dy)));
}

function read(): number | null {
  try {
    const v = Number(localStorage.getItem(KEY));
    return v >= CARD_MIN ? v : null;
  } catch {
    return null;
  }
}

function write(h: number | null) {
  try {
    if (h == null) localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, String(h));
  } catch {
    /* 저장 못 해도 이번 세션 동안은 끈 대로 남는다 */
  }
}

/**
 * stackRef(.todo-stack) 안의 cardRef(할 일 카드) 높이를 끈다. 돌려준 props 를 두 카드 사이의
 * 손잡이에 스프레드한다. unfold 는 묶음 접기를 펼친다 — 접힌 채로 높이를 끌면 손잡이가 엉뚱한
 * 자리에서 움직인다.
 */
export function useStackSplit(
  stackRef: RefObject<HTMLElement | null>,
  cardRef: RefObject<HTMLElement | null>,
  unfold: () => void,
) {
  const apply = (h: number | null) => {
    const card = cardRef.current;
    if (!card) return;
    card.style.maxHeight = h == null ? "" : `${h}px`;
    // 리포트가 더 줄어들 수 있게 하는 표식(styles.css) — 끈 적이 없으면 리포트 최소 높이가 예전 그대로다
    if (h == null) delete card.dataset.split;
    else card.dataset.split = "";
  };

  useEffect(() => {
    apply(read());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  function onMouseDown(e: ReactMouseEvent) {
    if (e.button !== 0) return;
    e.preventDefault(); // 끄는 동안 글자가 선택되지 않게
    const stack = stackRef.current;
    const card = cardRef.current;
    const report = stack?.querySelector<HTMLElement>(":scope > .report");
    if (!stack || !card || !report) return;
    // 보이는 높이로 잡는다 — 리포트를 굴려 카드가 위로 밀려 있으면 그 밀린 만큼은 안 보인다
    const start = card.getBoundingClientRect().bottom - stack.getBoundingClientRect().top;
    const room = report.getBoundingClientRect().height - reportFloor(report);
    const startY = e.clientY;
    let last: number | null = null;
    document.body.classList.add("resizing-row");

    const onMove = (ev: MouseEvent) => {
      // 움직이기 전에는 아무것도 바꾸지 않는다 — 클릭만으로 높이가 굳으면 안 된다
      if (last == null) unfold();
      last = clampSplit(start, ev.clientY - startY, room);
      apply(last);
    };
    const onUp = () => {
      document.body.classList.remove("resizing-row");
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      if (last != null) write(last);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }

  function onDoubleClick() {
    apply(null);
    write(null);
  }

  return {
    className: "stack-resizer",
    role: "separator" as const,
    "aria-orientation": "horizontal" as const,
    "aria-label": t("todos.split.resize"),
    onMouseDown,
    onDoubleClick,
  };
}
