// ERD 탭의 웹 화면 — WKWebView 안에서 resin 뷰어(@jhzlo/resin/viewer)를 돌린다(gpui/src/erd_web.rs).
// 옛 앱 ErdCanvas.tsx 를 그대로 옮겼다: 그림과 패널, 정보창의 내용은 resin 의 것이고 여기는 둘레의 틀만 만든다.
// 조작: 휠 = 포인터 중심 확대, 드래그 = 이동, 더블클릭 = 맞춤. 표 이름 = 패널, 컬럼 = 정보창, 표 몸통 = 초점만,
// 빈 곳 = 정보창 닫고 초점은 패널의 표로. 패널은 X 와 Esc 로만 닫힌다. ⌘F 는 그려진 표와 컬럼 이름에서 찾는다.
//
// Rust → 웹: amber.init / theme / load / reveal / find. 웹 → Rust: window.webkit.messageHandlers.amber 에 JSON 한 줄
// (ready, drawn, error, view = 보기를 저장, panel = 패널 폭을 저장, focus = 웹뷰가 키보드를 잡았다).
// 아이콘과 글은 Rust 가 넘긴다 — 앱과 같은 사전, 같은 아이콘.

import ELK from "elkjs/lib/elk.bundled.js";
import { CARD_PARTS, compile, toSvg } from "@jhzlo/resin";
import { Canvas, cardParts, columnDetails, tableDetails } from "@jhzlo/resin/viewer";
import "@jhzlo/resin/viewer.css";
import "./page.css";

const PANEL_MIN = 360;
const KEEP_DRAWINGS = 4;
const KEEP_NODES = 100_000;

const post = (m) => window.webkit?.messageHandlers?.amber?.postMessage(JSON.stringify(m));
const elk = new ELK();

let T = {};
let ICONS = {};
const t = (k, vars) => {
  let s = T[k] ?? k;
  for (const [n, v] of Object.entries(vars ?? {})) s = s.replaceAll(`{${n}}`, String(v));
  return s;
};

function cleanView(v) {
  v = v ?? {};
  return {
    columns: v.columns === "keys" || v.columns === "none" ? v.columns : "all",
    audit: v.audit === "expand" ? "expand" : "collapse",
    edges: v.edges === "curved" ? "curved" : "angular",
    direction: v.direction === "right" ? "right" : "down",
    hide: Array.isArray(v.hide) ? CARD_PARTS.filter((p) => v.hide.includes(p)) : [],
    grid: v.grid !== false,
  };
}

const state = {
  view: cleanView(null),
  dark: false,
  model: null,
  drawingId: "",
  inspected: null,
  popped: null,
  viewOpen: false,
  find: { open: false, query: "", idx: 0, hits: [], cleared: false },
  panelWidth: 560,
};

// ---- 틀 ----
const el = (tag, cls, attrs) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  for (const [k, v] of Object.entries(attrs ?? {})) e.setAttribute(k, v);
  return e;
};
const icon = (name, size) => {
  const span = el("span");
  span.style.display = "inline-flex";
  span.innerHTML = (ICONS[name] ?? "").replace("<svg", `<svg width="${size}" height="${size}"`);
  return span;
};

const stage = el("div", "erd-stage");
const viewport = el("div", "erd-viewport");
const status = el("div", "erd-status");
status.hidden = true;
const tl = el("div", "erd-float erd-float-tl");
const viewBtn = el("button", "erd-float-btn", { "aria-haspopup": "dialog" });
tl.append(viewBtn);
const viewPanel = el("div", "erd-view-panel", { role: "dialog" });
viewPanel.hidden = true;
const br = el("div", "erd-float erd-float-br");
const findBar = el("div", "erd-find");
findBar.hidden = true;
const findInput = el("input", "", { type: "text", spellcheck: "false" });
const findCount = el("span", "erd-find-count");
const findPrev = el("button", "erd-find-nav");
const findNext = el("button", "erd-find-nav");
const findClose = el("button", "erd-find-nav");
const pop = el("div", "erd-pop", { role: "dialog" });
pop.hidden = true;
const popBody = el("div", "rz-details");
pop.append(popBody);
const panel = el("aside", "erd-panel");
panel.hidden = true;
const resize = el("div", "erd-panel-resize");
const panelHead = el("div", "erd-panel-head");
const panelLabel = el("span", "erd-panel-label");
const panelTitle = el("span", "erd-panel-title");
const panelClose = el("button", "erd-float-btn");
panelHead.append(panelLabel, panelTitle, panelClose);
const panelBody = el("div", "rz-details");
const panelScroll = el("div", "erd-panel-body");
panelScroll.append(panelBody);
panel.append(resize, panelHead, panelScroll);
const docks = el("div", "erd-docks");
docks.append(tl, br);
stage.append(viewport, docks, viewPanel, findBar, status, pop, panel);

const canvas = new Canvas(viewport, {
  onView: () => {
    pctBtn.textContent = `${Math.round(canvas.view.scale * 100)}%`;
    requestAnimationFrame(placePop);
  },
  onTap: (hit) => tap(hit),
});
let pctBtn = el("button");

const covered = () => (panel.hidden ? 0 : panel.offsetWidth);

// ---- 패널, 정보창, 초점 ----
function placePop() {
  const p = state.popped;
  if (!p || pop.hidden) return;
  const row = canvas.row(p.table, p.column);
  if (!row) {
    pop.style.visibility = "hidden";
    return;
  }
  const area = stage.getBoundingClientRect();
  const r = row.getBoundingClientRect();
  const w = pop.offsetWidth;
  const h = pop.offsetHeight;
  const cover = covered();
  const left = Math.max(8, Math.min(r.left - area.left, area.width - cover - w - 8));
  const below = r.bottom - area.top + 6;
  const above = r.top - area.top - h - 6;
  const top = below + h <= area.height - 8 || above < 8 ? below : above;
  const seen = r.bottom > area.top && r.top < area.bottom && r.right > area.left && r.left < area.right - cover;
  pop.style.visibility = seen ? "" : "hidden";
  pop.style.translate = `${Math.round(left)}px ${Math.round(Math.max(8, Math.min(top, area.height - h - 8)))}px`;
}

function settleFocus() {
  if (state.inspected) canvas.focusTable(state.inspected);
  else canvas.focus?.clear();
}

function setPopped(p) {
  state.popped = p;
  const body = p && state.model ? columnDetails(state.model, p.table, p.column, (name) => openTable(name)) : null;
  if (p && !body) state.popped = null;
  popBody.replaceChildren(...(body ? [body] : []));
  pop.hidden = !body;
  if (body) placePop();
  reportOpen();
}

function setInspected(name) {
  state.inspected = name;
  const body = name && state.model ? tableDetails(state.model, name, (n) => openTable(n), (tb, col) => pickColumn(tb, col), () => {}) : null;
  if (name && !body) state.inspected = null;
  panelBody.replaceChildren(...(body ? [body] : []));
  panelTitle.textContent = state.inspected ?? "";
  panel.hidden = !body;
  panelScroll.scrollTop = 0;
  layoutFloats();
  reportOpen();
}

function openTable(name, onlyIfCovered = false) {
  setPopped(null);
  setInspected(name);
  canvas.focusTable(name);
  requestAnimationFrame(() => canvas.reveal(name, covered(), onlyIfCovered));
}

let afterDraw = null;
function pickColumn(table, column) {
  const cur = state.popped;
  if (cur && cur.table === table && cur.column === column) {
    setPopped(null);
    settleFocus();
    return;
  }
  // 키만/이름만 보기에서 숨은 컬럼을 패널에서 골랐다 — 컬럼을 펼쳐 그린 뒤에 연다
  if (!canvas.row(table, column)) {
    if (state.view.columns === "all") return;
    afterDraw = () => pickColumn(table, column);
    setView({ columns: "all" });
    return;
  }
  canvas.focus?.row(table, column);
  setPopped({ table, column });
  requestAnimationFrame(() => canvas.revealElement(canvas.row(table, column), covered()));
}

function tap(hit) {
  if (hit.service && hit.rowTable) return openTable(hit.rowTable, true);
  if (hit.table && hit.column) return pickColumn(hit.table, hit.column);
  if (hit.table && hit.header) return openTable(hit.table, true);
  setPopped(null);
  if (hit.table) canvas.focus?.table(hit.table);
  else settleFocus();
}

function closePanel() {
  setPopped(null);
  setInspected(null);
  canvas.focus?.clear();
}

// ---- 찾기 ----
function runFind(q, move = true) {
  const f = state.find;
  for (const e of viewport.querySelectorAll(".erd-find-hit")) e.classList.remove("erd-find-hit", "erd-find-cur");
  const term = q.trim().toLowerCase();
  const hits = [];
  if (term) {
    for (const card of viewport.querySelectorAll(".rz-t[data-t]")) {
      const head = card.querySelector(".rz-head");
      if (head && card.dataset.t.toLowerCase().includes(term)) hits.push(head);
      for (const row of card.querySelectorAll(".rz-c[data-c]")) if (row.dataset.c.toLowerCase().includes(term)) hits.push(row);
    }
  }
  for (const e of hits) e.classList.add("erd-find-hit");
  f.hits = hits;
  f.idx = 0;
  if (hits.length) markFind(0, move);
  if (term) {
    canvas.focus?.clear();
    f.cleared = true;
  } else if (f.cleared) {
    f.cleared = false;
    restoreFocus();
  }
  renderFindCount();
}

function restoreFocus() {
  const p = state.popped;
  if (p && canvas.row(p.table, p.column)) canvas.focus?.row(p.table, p.column);
  else settleFocus();
}

function markFind(i, move = true, animate = false) {
  const hits = state.find.hits;
  for (const e of hits) e.classList.remove("erd-find-cur");
  hits[i]?.classList.add("erd-find-cur");
  if (move) canvas.revealElement(hits[i] ?? null, covered(), animate);
}

function stepFind(delta, animate = false) {
  const f = state.find;
  const n = f.hits.length;
  if (!n) return;
  f.idx = (((f.idx + delta) % n) + n) % n;
  canvas.focus?.clear();
  f.cleared = true;
  markFind(f.idx, true, animate);
  renderFindCount();
}

function renderFindCount() {
  const f = state.find;
  findCount.textContent = f.hits.length ? `${f.idx + 1}/${f.hits.length}` : f.query.trim() ? "0" : "";
  findPrev.disabled = findNext.disabled = !f.hits.length;
}

function openFind() {
  state.find.open = true;
  findBar.hidden = false;
  layoutFloats();
  findInput.focus();
  findInput.select();
}

function closeFind() {
  state.find.open = false;
  state.find.query = "";
  findInput.value = "";
  findBar.hidden = true;
  runFind("", false);
}

// ---- 보기 ----
function setView(patch) {
  state.view = { ...state.view, ...patch };
  post({ kind: "view", view: state.view });
  renderView();
  draw();
}

function renderView() {
  const v = state.view;
  const levels = [
    { id: "all", label: t("erd.canvas.columns.all") },
    { id: "keys", label: t("erd.canvas.columns.keys") },
    { id: "none", label: t("erd.canvas.columns.none") },
  ];
  const shown = CARD_PARTS.length - v.hide.length;
  const summary = [
    levels.find((c) => c.id === v.columns).label,
    t(v.direction === "down" ? "erd.canvas.direction.down" : "erd.canvas.direction.right"),
    shown < CARD_PARTS.length ? t("erd.canvas.partsCount", { n: shown, total: CARD_PARTS.length }) : "",
  ]
    .filter(Boolean)
    .join(", ");
  const sum = el("span", "erd-view-summary");
  sum.textContent = summary;
  viewBtn.classList.toggle("on", state.viewOpen);
  viewBtn.setAttribute("aria-expanded", String(state.viewOpen));
  viewBtn.replaceChildren(t("erd.canvas.view"), sum, icon("chevron-down", 14));

  viewPanel.hidden = !state.viewOpen;
  reportOpen();
  viewGrid.classList.toggle("on", v.grid);
  canvas.setGrid(v.grid);
  if (!state.viewOpen) return;
  const btn = (label, on, onClick) => {
    const b = el("button", `erd-float-btn${on ? " on" : ""}`, { "aria-pressed": String(on) });
    b.textContent = label;
    b.onclick = onClick;
    return b;
  };
  const title = (text, note) => {
    const d = el("div", "erd-view-title");
    d.textContent = text;
    if (note) {
      const n = el("span", "erd-view-note");
      n.textContent = note;
      d.append(n);
    }
    return d;
  };
  const rows = el("div", "erd-view-row");
  for (const c of levels) rows.append(btn(c.label, v.columns === c.id, () => setView({ columns: c.id })));
  const parts = el("div", `erd-view-parts${v.columns === "none" ? " is-locked" : ""}`);
  parts.append(
    cardParts(new Set(v.hide), (part) => {
      if (state.view.columns === "none") return;
      setView({ hide: CARD_PARTS.filter((p) => (p === part) !== state.view.hide.includes(p)) });
    }),
  );
  const drawing = el("div", "erd-view-row");
  for (const d of ["down", "right"])
    drawing.append(btn(t(d === "down" ? "erd.canvas.direction.down" : "erd.canvas.direction.right"), v.direction === d, () => setView({ direction: d })));
  drawing.append(el("span", "erd-float-sep"));
  for (const e of ["angular", "curved"])
    drawing.append(btn(t(e === "angular" ? "erd.canvas.edges.angular" : "erd.canvas.edges.curved"), v.edges === e, () => setView({ edges: e })));
  drawing.append(el("span", "erd-float-sep"));
  const audit = btn(t("erd.canvas.audit"), v.audit === "expand", () => setView({ audit: v.audit === "expand" ? "collapse" : "expand" }));
  audit.title = t("erd.canvas.auditHint");
  drawing.append(audit);
  viewPanel.replaceChildren(
    title(t("erd.canvas.rows")),
    rows,
    title(t("erd.canvas.parts"), v.columns === "none" ? t("erd.canvas.partsLocked") : t("erd.canvas.partsHint")),
    parts,
    title(t("erd.canvas.drawing")),
    drawing,
  );
}

let viewGrid = el("button");
let fullBtn = el("button");
let fullscreen = false;
function renderFull() {
  const label = t(fullscreen ? "diagrams.canvas.fullscreenClose" : "diagrams.canvas.fullscreen");
  fullBtn.replaceChildren(icon(fullscreen ? "x" : "expand", 15));
  fullBtn.title = label;
  fullBtn.setAttribute("aria-label", label);
}
function buildControls() {
  viewBtn.onclick = () => {
    state.viewOpen = !state.viewOpen;
    renderView();
  };
  const ctl = (name, size, label, onClick) => {
    const b = el("button", "erd-float-btn", { "aria-label": label, title: label });
    b.append(icon(name, size));
    b.onclick = onClick;
    return b;
  };
  pctBtn = el("button", "erd-float-btn erd-float-pct", { title: t("erd.canvas.actualSize") });
  pctBtn.textContent = `${Math.round(canvas.view.scale * 100)}%`;
  pctBtn.onclick = () => canvas.view.actualSize();
  viewGrid = ctl("grid", 15, t("erd.canvas.grid"), () => setView({ grid: !state.view.grid }));
  br.replaceChildren(
    ctl("fit-screen", 16, t("erd.canvas.fit"), () => canvas.view.fit(true)),
    ctl("zoom-out", 16, t("erd.canvas.zoomOut"), () => canvas.view.zoomBy(0.8, undefined, undefined, true)),
    pctBtn,
    ctl("zoom-in", 16, t("erd.canvas.zoomIn"), () => canvas.view.zoomBy(1.25, undefined, undefined, true)),
    el("span", "erd-float-sep"),
    viewGrid,
    fullBtn,
  );
  fullBtn.className = "erd-float-btn";
  fullBtn.onclick = () => post({ kind: "fullscreen" });
  renderFull();
  findInput.placeholder = t("erd.canvas.findPh");
  findPrev.append(icon("chevron-left", 14));
  findNext.append(icon("chevron-right", 14));
  findClose.append(icon("x", 14));
  findPrev.setAttribute("aria-label", t("common.find.prev"));
  findNext.setAttribute("aria-label", t("common.find.next"));
  findClose.setAttribute("aria-label", t("common.close"));
  findPrev.onclick = () => stepFind(-1, true);
  findNext.onclick = () => stepFind(1, true);
  findClose.onclick = closeFind;
  findBar.replaceChildren(icon("search", 14), findInput, findCount, findPrev, findNext, findClose);
  findInput.oninput = () => {
    state.find.query = findInput.value;
    runFind(findInput.value);
  };
  findInput.onkeydown = (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      stepFind(e.shiftKey ? -1 : 1);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      closeFind();
    }
  };
  panelLabel.textContent = t("erd.canvas.table");
  panelClose.replaceChildren(icon("x", 15));
  panelClose.setAttribute("aria-label", t("common.close"));
  panelClose.onclick = closePanel;
  resize.title = t("common.resizePane");
}

// 패널이 열리면 아래 두 독은 패널 왼쪽 캔버스의 가운데로, 찾기 바는 패널 왼쪽으로 비켜선다
function layoutFloats() {
  stage.style.setProperty("--erd-panel-w", `${state.panelWidth}px`);
  const right = panel.hidden ? "" : `calc(min(${state.panelWidth}px, 100% - 148px) + 24px)`;
  stage.style.setProperty("--erd-covered", right || "0px");
  findBar.style.right = right;
  findBar.style.maxWidth = panel.hidden ? "" : `calc(100% - min(${state.panelWidth}px, 100% - 148px) - 34px)`;
  if (!findBar.hidden) {
    const free = stage.clientWidth - covered();
    findBar.toggleAttribute("data-low", free < findBar.offsetWidth + 20);
  }
  requestAnimationFrame(placePop);
}
new ResizeObserver(layoutFloats).observe(stage);

resize.addEventListener("pointerdown", (e) => {
  e.preventDefault();
  resize.setPointerCapture(e.pointerId);
  const max = () => Math.max(PANEL_MIN, stage.clientWidth - 120);
  const move = (ev) => {
    state.panelWidth = Math.round(Math.min(max(), Math.max(PANEL_MIN, stage.getBoundingClientRect().right - 14 - ev.clientX)));
    layoutFloats();
  };
  const up = () => {
    resize.removeEventListener("pointermove", move);
    resize.removeEventListener("pointerup", up);
    resize.removeEventListener("pointercancel", up);
    post({ kind: "panel", width: state.panelWidth });
  };
  resize.addEventListener("pointermove", move);
  resize.addEventListener("pointerup", up);
  resize.addEventListener("pointercancel", up);
});

// [보기] 판은 드롭다운이라 바깥을 누르면 닫힌다
document.addEventListener("pointerdown", (e) => {
  if (state.viewOpen && !viewPanel.contains(e.target) && !tl.contains(e.target)) {
    state.viewOpen = false;
    renderView();
  }
});

// Esc — 안쪽부터: [보기] 판, 정보창, 그다음 패널. 닫은 게 있으면 true
function escape() {
  if (state.viewOpen) {
    state.viewOpen = false;
    renderView();
  } else if (state.popped) {
    setPopped(null);
    settleFocus();
  } else if (state.inspected) {
    closePanel();
  } else return false;
  return true;
}

// Rust 는 Esc 를 웹에 넘길지 이것으로 정한다(GPUI 가 키보드를 쥐고 있을 때)
let lastOpen = false;
function reportOpen() {
  const open = state.viewOpen || !!state.popped || !!state.inspected;
  if (open !== lastOpen) {
    lastOpen = open;
    post({ kind: "open", open });
  }
}

// ⌘F — 찾기. Esc 는 웹뷰가 키보드를 쥐었을 때 여기로 온다
window.addEventListener("keydown", (e) => {
  if ((e.metaKey || e.ctrlKey) && !e.altKey && e.key.toLowerCase() === "f") {
    e.preventDefault();
    openFind();
    return;
  }
  if (e.key === "Escape" && escape()) e.preventDefault();
});
window.addEventListener("focus", () => post({ kind: "focus" }));

// ---- 그리기 ----
const cache = new Map();
const mounted = new Map();
let shown = { key: "", drawing: null, id: "", direction: "" };
let seq = 0;

async function draw() {
  canvas.setLook(state.dark);
  const model = state.model;
  const s = ++seq;
  if (!model) return;
  const v = state.view;
  const ink = canvas.drawOptions();
  const key = JSON.stringify([state.drawingId, v.columns, v.audit, v.edges, v.direction, v.hide, ink.look, ink.stage]);
  const fit = shown.id !== state.drawingId || shown.direction !== v.direction;
  if (key === shown.key) {
    status.hidden = true;
    if (fit) canvas.view.fit();
    shown.id = state.drawingId;
    const next = afterDraw;
    afterDraw = null;
    next?.();
    return;
  }
  const restored = mounted.get(key);
  if (!restored) {
    status.textContent = t("erd.canvas.laying");
    status.hidden = false;
  }
  try {
    let drawing = restored ?? cache.get(key);
    if (!drawing) {
      drawing = await toSvg(model, elk, { ...ink, columns: v.columns, audit: v.audit, edges: v.edges, direction: v.direction, hide: v.hide, idPrefix: "erd-" });
      cache.set(key, drawing);
      while (cache.size > 8) cache.delete(cache.keys().next().value);
    }
    if (s !== seq) return;
    const prev = shown.drawing;
    if (prev && shown.key && prev.nodes <= KEEP_NODES) {
      mounted.delete(shown.key);
      mounted.set(shown.key, prev);
      let nodes = [...mounted.values()].reduce((n, d) => n + d.nodes, 0);
      while (mounted.size > KEEP_DRAWINGS || nodes > KEEP_NODES) {
        const first = mounted.keys().next().value;
        nodes -= mounted.get(first).nodes;
        mounted.delete(first);
      }
    }
    mounted.delete(key);
    shown = { key, drawing: canvas.show(drawing, fit), id: state.drawingId, direction: v.direction };
    const { inspected, popped } = state;
    if (popped && canvas.row(popped.table, popped.column)) canvas.focus?.row(popped.table, popped.column);
    else {
      if (popped) setPopped(null);
      if (inspected) canvas.focusTable(inspected);
    }
    runFind(state.find.open ? state.find.query : "", false);
    const next = afterDraw;
    afterDraw = null;
    next?.();
    requestAnimationFrame(placePop);
    status.hidden = true;
    post({ kind: "drawn", id: state.drawingId, tables: drawing.boxes.length });
  } catch (e) {
    if (s !== seq) return;
    status.textContent = String(e?.message ?? e);
    status.hidden = false;
    post({ kind: "error", message: status.textContent });
  }
}

let pendingReveal = null;
window.amber = {
  /** 처음 한 번 — 글, 아이콘, 저장된 보기와 패널 폭 */
  init({ strings, icons, view, panelWidth }) {
    T = strings ?? {};
    ICONS = icons ?? {};
    state.view = cleanView(view);
    if (panelWidth >= PANEL_MIN) state.panelWidth = panelWidth;
    buildControls();
    renderView();
    layoutFloats();
  },
  /** 앱 테마 — 토큰을 CSS 변수로 */
  theme(vars, dark) {
    for (const [k, v] of Object.entries(vars)) document.documentElement.style.setProperty(`--${k}`, v);
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    if (state.dark !== dark) {
      state.dark = dark;
      draw();
    }
  },
  /** 그릴 원문. drawingId 가 바뀌면(다른 스키마, 다른 구조) 패널과 정보창을 닫고 화면에 맞춘다 */
  load(source, drawingId) {
    if (drawingId !== state.drawingId) {
      setPopped(null);
      setInspected(null);
      afterDraw = null;
    }
    state.drawingId = drawingId;
    const r = compile(source);
    if (!r.model) {
      const d = r.diagnostics.find((x) => x.severity === "error");
      state.model = null;
      status.textContent = d ? `${d.span?.line ?? ""}:${d.span?.col ?? ""} ${d.message}` : "error";
      status.hidden = false;
      post({ kind: "error", message: status.textContent });
      return;
    }
    state.model = r.model;
    if (state.inspected) setInspected(state.inspected);
    draw();
    if (pendingReveal) {
      const name = pendingReveal;
      pendingReveal = null;
      afterDraw = () => openTable(name);
    }
  },
  /** 트리에서 표를 골랐다 — 그려진 뒤 그 표의 패널을 연다 */
  reveal(table, drawingId) {
    if (drawingId === shown.id && state.model) openTable(table);
    else if (drawingId === state.drawingId) afterDraw = () => openTable(table);
    else pendingReveal = table;
  },
  find: openFind,
  /** 전체 화면 단추의 모양 — 판을 덮는 건 앱이 한다 */
  fullscreen(on) {
    fullscreen = on;
    renderFull();
  },
  escape: () => escape(),
  /** 시험과 찍기용 — 지금 상태 */
  state: () => ({ inspected: state.inspected, popped: state.popped, view: state.view, drawn: shown.id, find: state.find.hits.length }),
};

document.body.append(stage);
post({ kind: "ready" });
