// Amber landing. Two copies of a working HTML replica of the app (the desk):
//  - the day: scrolling is the clock. Everything on the desk is a pure function of the time, so scrolling back rewinds it.
//  - your turn: the same desk unlocked, with a list of things to try that checks itself off.
// Lenis (loaded before this module, optional) gives the page inertia; one frame loop reads the scroll position.

const $ = (s, r = document) => r.querySelector(s), $$ = (s, r = document) => [...r.querySelectorAll(s)];
const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const lerp = (a, b, t) => a + (b - a) * t;
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
const hm = (m) => `${String(Math.floor(m / 60)).padStart(2, "0")}:${String(Math.round(m % 60)).padStart(2, "0")}`;
const dur = (m) => (m >= 60 ? `${Math.floor(m / 60)}h${m % 60 ? ` ${m % 60}m` : ""}` : `${m}m`);

const ICON = {
  todo: '<rect x="3" y="4" width="18" height="17" rx="2.5"/><path d="M16 2.5v3M8 2.5v3M3 9.5h18M9 15l2 2 4-4"/>',
  notes: '<path d="M2.5 4.5h6a3.5 3.5 0 0 1 3.5 3.5v12.5a2.6 2.6 0 0 0-2.6-2.6H2.5zM21.5 4.5h-6A3.5 3.5 0 0 0 12 8v12.5a2.6 2.6 0 0 1 2.6-2.6h6.9z"/>',
  erd: '<ellipse cx="12" cy="5.5" rx="7.5" ry="3"/><path d="M4.5 5.5v13c0 1.7 3.4 3 7.5 3s7.5-1.3 7.5-3v-13M4.5 12c0 1.7 3.4 3 7.5 3s7.5-1.3 7.5-3"/>',
  dgm: '<rect x="3" y="3" width="7" height="7" rx="1.6"/><rect x="14" y="14" width="7" height="7" rx="1.6"/><path d="M6.5 10v3.5a3 3 0 0 0 3 3H14"/>',
  gear: '<circle cx="12" cy="12" r="3"/><path d="M12 2.8v2.4M12 18.8v2.4M4.9 4.9l1.7 1.7M17.4 17.4l1.7 1.7M2.8 12h2.4M18.8 12h2.4M4.9 19.1l1.7-1.7M17.4 6.6l1.7-1.7"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2.5v2M12 19.5v2M4.6 4.6l1.4 1.4M18 18l1.4 1.4M2.5 12h2M19.5 12h2M4.6 19.4L6 18M18 6l1.4-1.4"/>',
  moon: '<path d="M20.5 13.2A8.5 8.5 0 1 1 10.8 3.5a6.6 6.6 0 0 0 9.7 9.7z"/>',
  plus: '<path d="M12 5v14M5 12h14"/>', spark: '<path d="M12 3l1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9z"/>',
  left: '<path d="M15 6l-6 6 6 6"/>', right: '<path d="M9 6l6 6-6 6"/>', search: '<circle cx="11" cy="11" r="6.5"/><path d="M20 20l-4.2-4.2"/>',
  sync: '<path d="M20 11a8 8 0 0 0-14.3-4.5L4 8.5M4 13a8 8 0 0 0 14.3 4.5L20 15.5M4 4v4.5h4.5M20 20v-4.5h-4.5"/>',
  msg: '<path d="M20.5 12a8.5 8.5 0 0 1-12.3 7.6L3.5 20.5l1-4.4A8.5 8.5 0 1 1 20.5 12z"/>', cut: '<circle cx="6" cy="6" r="2.6"/><circle cx="6" cy="18" r="2.6"/><path d="M8.2 7.6L20 18M8.2 16.4L20 6"/>',
  edit: '<path d="M4 20h4L19 9l-4-4L4 16z"/>', copy: '<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3"/>',
  trash: '<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>', file: '<path d="M14 3H6v18h12V7z"/><path d="M14 3v4h4"/>', folder: '<path d="M3 6.5A1.5 1.5 0 0 1 4.5 5H9l2 2.2h8.5A1.5 1.5 0 0 1 21 8.7V18a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18z"/>',
  drawer: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/>',
};
const ic = (n) => `<svg class="i" viewBox="0 0 24 24">${ICON[n]}</svg>`;

/* ---------- theme: a circle spreads from where you clicked ---------- */
const root = document.documentElement, mq = matchMedia("(prefers-color-scheme: dark)");
const isDark = () => (root.dataset.theme ? root.dataset.theme === "dark" : mq.matches);
const themeHooks = [];
function setTheme(dark, x, y) {
  const apply = () => { root.dataset.theme = dark ? "dark" : "light"; themeHooks.forEach((f) => f()); };
  if (!document.startViewTransition || reduce) return apply();
  const r = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  const vt = document.startViewTransition(apply);
  vt.ready.then(() => root.animate({ clipPath: [`circle(0px at ${x}px ${y}px)`, `circle(${r}px at ${x}px ${y}px)`] }, { duration: 650, easing: "cubic-bezier(.6,0,.2,1)", pseudoElement: "::view-transition-new(root)" }));
}
$("#theme").addEventListener("click", (e) => setTheme(!isDark(), e.clientX, e.clientY));
mq.addEventListener("change", () => themeHooks.forEach((f) => f()));

/* ---------- magnetic pills, a headline that leans toward the pointer ---------- */
$$(".mag").forEach((m) => {
  m.addEventListener("pointermove", (e) => { const r = m.getBoundingClientRect(); m.style.transform = `translate(${(e.clientX - r.left - r.width / 2) * .22}px, ${(e.clientY - r.top - r.height / 2) * .32}px)`; });
  m.addEventListener("pointerleave", () => { m.style.transform = ""; });
});
const h1 = $(".hero h1");
h1.innerHTML = h1.textContent.split(" ").map((w) => `<span class="w">${esc(w)}</span>`).join(" ");
addEventListener("pointermove", (e) => {
  if (reduce || scrollY > innerHeight) return;
  for (const w of $$(".w", h1)) { const r = w.getBoundingClientRect(); const dx = e.clientX - (r.left + r.width / 2), dy = e.clientY - (r.top + r.height / 2); const f = Math.max(0, 1 - Math.hypot(dx, dy) / 420); w.style.transform = `translate(${dx * f * .06}px, ${dy * f * .1 - f * 6}px)`; }
}, { passive: true });

/* ================= the desk ================= */
function makeDesk(host, opt = {}) {
  const S = {
    tab: "todo", day: 5, extra: {},
    todos: opt.todos || [
      { id: 1, text: "Review the parity fixtures", done: false },
      { id: 2, group: "Release v0.24", text: "Write the changelog", done: false },
      { id: 3, group: "Release v0.24", text: "Tag and push", done: false },
      { id: 4, group: "Release v0.24", text: "Rebuild the app", done: false },
      { id: 5, text: "Reply to the design thread", done: false },
      { id: 6, text: "Book the meeting room", done: false },
    ],
    blocks: opt.blocks || [{ id: 1, title: "Standup", s: 540, e: 555 }, { id: 2, title: "Deep work", s: 600, e: 720 }, { id: 3, title: "Lunch", s: 750, e: 810 }],
    report: { phase: "idle", text: "", shown: 0, srcs: [] }, nid: 10, bid: 10,
  };
  const emit = opt.on || (() => {});
  const W = document.createElement("div");
  W.className = "win";
  W.innerHTML = `
  <div class="d-rail">
    <div class="d-lights"><i></i><i></i><i></i></div>
    <img class="d-mark" src="apple-touch-icon.png" alt="">
    <button class="d-tab on" data-tab="todo">${ic("todo")}To-dos<i class="dot"></i></button>
    <button class="d-tab" data-tab="notes">${ic("notes")}Notes<i class="dot"></i></button>
    <button class="d-tab" data-tab="erd">${ic("erd")}ERD<i class="dot"></i></button>
    <button class="d-tab" data-tab="dgm">${ic("dgm")}Diagrams<i class="dot"></i></button>
    <span class="grow"></span>
    <button class="d-tab" data-tab="set" tabindex="-1">${ic("gear")}Settings</button>
  </div>
  <div class="d-panel">
    <div class="d-top"><div class="d-title"><span>To-dos</span></div><button class="d-kbd" data-qs>${ic("search")}Search <b>⌘K</b></button><button class="d-theme" aria-label="Toggle theme"></button></div>
    <div class="d-body">
      <section class="d-pane on" data-pane="todo">
        <div class="t-left">
          <div class="t-card d-box">
            <div class="t-head"><span class="t-date"></span><span class="d-chip">Time off</span><span style="flex:1"></span><span class="d-chip" data-today>Today</span><span class="d-chip" data-prev>${ic("left")}</span><span class="d-chip" data-next>${ic("right")}</span><span class="d-chip">${ic("drawer")}Drawer</span></div>
            <div class="t-sub"><span class="t-bar"><i></i></span><span data-done></span><span data-plan></span></div>
            <label class="t-add">${ic("plus")}<input type="text" placeholder="Add a to-do and press Enter" aria-label="Add a to-do"></label>
            <div class="t-list"></div>
          </div>
          <div class="t-rep d-box">
            <div class="hd"><span class="d-k">${ic("spark")}Daily report</span><span class="grow"></span><span class="icons"></span></div>
            <div class="body"></div>
          </div>
        </div>
        <div class="t-right">
          <div class="t-cal d-box"><div class="hd"><span class="mini-seg"><span class="on">Day</span><span>Week</span></span><b>November 2026</b></div><div class="cal"></div></div>
          <div class="t-about d-box"></div>
          <div class="t-tt d-box"><div class="hd"><span class="d-k">Timetable</span><span class="pl"></span><span class="grow"></span><span class="mini-seg"><span class="on">Day</span><span>Week</span><span>Month</span></span></div><div class="grid"><div class="grid-in"></div></div></div>
        </div>
      </section>
      <section class="d-pane" data-pane="notes">
        <div class="n-tree d-box">
          <div class="hd">${ic("folder")}Default vault</div>
          <div class="n-item">${ic("folder")}Engineering</div>
          <div class="n-item" style="padding-left:22px">${ic("folder")}Runbooks</div>
          <div class="n-item" style="padding-left:38px">${ic("file")}Release</div>
          <div class="n-item" style="padding-left:22px">${ic("file")}Inbox</div>
          <div class="n-item on" style="padding-left:22px">${ic("file")}Parity harness</div>
          <div class="n-item">${ic("file")}Reading</div>
        </div>
        <div class="n-doc d-box">
          <div class="n-crumb">Default vault › Engineering</div>
          <div class="n-h1">Parity harness</div>
          <div class="n-tools"><span class="d-chip">${ic("edit")}Edit</span><span class="d-chip">${ic("spark")}Write with AI</span><span class="d-chip">${ic("copy")}Copy</span><span class="d-chip">${ic("cut")}Edit section</span></div>
          <div class="n-body"></div>
        </div>
      </section>
      <section class="d-pane" data-pane="erd">
        <div class="cv-wrap d-box"><div class="cv erd"><div class="world"><svg class="wires"></svg></div></div>
          <div class="cv-ui"><span class="mini-seg"><span class="on">ERD</span><span>Overview</span></span><button class="d-chip" data-sync>${ic("sync")}<span>synced 2m ago</span></button></div>
          <div class="banner"></div><div class="side"></div></div>
      </section>
      <section class="d-pane" data-pane="dgm">
        <div class="cv-wrap d-box"><div class="cv dgm"><div class="world"><svg class="wires"></svg></div></div>
          <div class="cv-ui2"><span class="mini-seg" data-curve><span class="on" data-c="0">Angular</span><span data-c="1">Curved</span></span><span class="d-chip" data-fit>Fit</span></div><div class="fl-tools" role="toolbar" aria-label="Shapes"><button type="button" data-tool="v" title="Select (V)" aria-label="Select"><svg viewBox="0 0 24 24"><path d="M6 3.5l12 7.2-5.6 1.3-2.6 5.5z"/></svg><small>V</small></button><button type="button" data-tool="rect" title="Box (R)" aria-label="Box"><svg viewBox="0 0 24 24"><rect x="4" y="6.5" width="16" height="11" rx="2"/></svg><small>R</small></button><button type="button" data-tool="round" title="Rounded (O)" aria-label="Rounded"><svg viewBox="0 0 24 24"><rect x="3" y="7.5" width="18" height="9" rx="4.5"/></svg><small>O</small></button><button type="button" data-tool="diamond" title="Decision (D)" aria-label="Decision"><svg viewBox="0 0 24 24"><path d="M12 3.5l8.5 8.5-8.5 8.5L3.5 12z"/></svg><small>D</small></button><button type="button" data-tool="db" title="Database (B)" aria-label="Database"><svg viewBox="0 0 24 24"><ellipse cx="12" cy="6.5" rx="7" ry="2.8"/><path d="M5 6.5v11c0 1.6 3.1 2.8 7 2.8s7-1.2 7-2.8v-11"/></svg><small>B</small></button></div></div>
      </section>
    </div>
  </div>
  <div class="qs"><div class="box"><input type="text" placeholder="Search notes, diagrams and tables" aria-label="Quick search"><div class="res"></div></div></div>`;
  host.append(W);
  const desk = { W, S, scale: 1 };
  // the window is drawn at 1180x740 and scaled to whatever room the host has
  const fit = () => { const s = host.clientWidth / 1180; W.style.setProperty("--s", s); host.style.height = `${740 * s}px`; desk.scale = s || 1; };
  new ResizeObserver(fit).observe(host); fit();

  const themeBtn = $(".d-theme", W);
  const paintTheme = () => { themeBtn.innerHTML = ic(isDark() ? "sun" : "moon"); };
  themeHooks.push(paintTheme); paintTheme();
  themeBtn.addEventListener("click", (e) => setTheme(!isDark(), e.clientX, e.clientY));

  /* tabs, with the melting title */
  const titles = { todo: "To-dos", notes: "Notes", erd: "ERD", dgm: "Diagrams" };
  const titleBox = $(".d-title", W);
  function tab(t) {
    if (!titles[t] || t === S.tab) return;
    S.tab = t;
    $$(".d-tab", W).forEach((b) => b.classList.toggle("on", b.dataset.tab === t));
    $$(".d-pane", W).forEach((p) => p.classList.toggle("on", p.dataset.pane === t));
    $$("span", titleBox).forEach((x, i, all) => i < all.length - 1 && x.remove());
    const old = $("span", titleBox), nu = document.createElement("span");
    nu.textContent = titles[t]; nu.className = "in"; titleBox.append(nu);
    requestAnimationFrame(() => { old.classList.add("out"); nu.classList.remove("in"); });
    setTimeout(() => old.remove(), 450);
    $(`.d-tab[data-tab="${t}"] .dot`, W).classList.remove("on");
    if (t === "erd") drawErd();
    if (t === "dgm") drawDgm();
    emit("tab", t);
  }
  $$(".d-tab", W).forEach((b) => b.addEventListener("click", () => tab(b.dataset.tab)));
  desk.tab = tab;

  /* ---------- to-dos ---------- */
  const list = $(".t-list", W), input = $(".t-add input", W);
  const rows = new Map();
  const visible = () => (S.day === 5 ? S.todos : (S.extra[S.day] ||= []));
  function renderTodos(enterId) {
    const items = visible();
    if (!items.length) { list.innerHTML = '<div class="t-empty">Nothing planned for this day yet. Type above and press Enter.</div>'; rows.clear(); updateMeta(); return; }
    $(".t-empty", list)?.remove();
    const want = [];
    let lastGroup = null;
    for (const t of items) {
      if (t.group && t.group !== lastGroup) want.push({ key: `g:${t.group}`, group: t.group });
      lastGroup = t.group || null;
      want.push({ key: `t:${t.id}`, t });
    }
    const keep = new Set(want.map((w) => w.key));
    for (const [k, el] of rows) if (!keep.has(k)) { el.remove(); rows.delete(k); }
    for (const w of want) {
      let el = rows.get(w.key);
      if (!el) {
        el = document.createElement("div");
        if (w.group) { el.className = "t-group"; el.innerHTML = `<span>${esc(w.group)}</span><span class="n"></span>`; }
        else {
          el.className = "t-row" + (w.t.group ? " child" : "");
          el.innerHTML = '<span class="ck"><svg viewBox="0 0 12 12"><path d="M2.5 6.3l2.3 2.3 4.7-4.9"/></svg></span><span class="tx"></span>';
          el.addEventListener("click", (e) => toggle(w.t.id, e));
          if (w.t.id === enterId) el.classList.add("enter");
        }
        rows.set(w.key, el);
      }
      if (w.group) { const g = items.filter((x) => x.group === w.group); $(".n", el).textContent = `${g.filter((x) => x.done).length}/${g.length}`; }
      else { $(".tx", el).textContent = w.t.text; el.classList.toggle("done", w.t.done); }
      list.append(el);
    }
    updateMeta();
  }
  function burst(el) {
    if (reduce || !el) return;
    const r = el.getBoundingClientRect(), wr = W.getBoundingClientRect(), s = desk.scale;
    const cx = (r.left + r.width / 2 - wr.left) / s, cy = (r.top + r.height / 2 - wr.top) / s;
    for (let i = 0; i < 10; i++) {
      const p = document.createElement("i"); p.className = "burst"; W.append(p);
      const a = (i / 10) * Math.PI * 2, d = 18 + Math.random() * 14;
      p.style.left = `${cx}px`; p.style.top = `${cy}px`;
      p.animate([{ transform: "translate(-50%,-50%) scale(1)", opacity: 1 }, { transform: `translate(calc(-50% + ${Math.cos(a) * d}px), calc(-50% + ${Math.sin(a) * d}px)) scale(.3)`, opacity: 0 }], { duration: 520, easing: "cubic-bezier(.2,.8,.3,1)" }).onfinish = () => p.remove();
    }
  }
  function toggle(id, e) {
    const t = visible().find((x) => x.id === id); if (!t) return;
    t.done = !t.done; renderTodos();
    if (t.done) { burst(e && $(".ck", e.currentTarget)); emit("check"); }
  }
  desk.setTodo = (id, done) => { const t = S.todos.find((x) => x.id === id); if (t && t.done !== done) { t.done = done; renderTodos(); if (done) burst(rows.get(`t:${id}`)?.querySelector(".ck")); } };
  desk.addTodo = (text, id) => { const t = { id: id || S.nid++, text, done: false }; visible().push(t); renderTodos(t.id); return t.id; };
  desk.removeTodo = (id) => { const i = S.todos.findIndex((x) => x.id === id); if (i >= 0) { S.todos.splice(i, 1); renderTodos(); } };
  desk.setTyping = (s) => { if (input.value !== s) input.value = s; };
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && input.value.trim()) { desk.addTodo(input.value.trim()); input.value = ""; emit("add"); }
    if (e.key === "Escape") input.value = "";
  });
  const planned = () => S.blocks.reduce((a, b) => a + (b.e - b.s), 0);
  const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
  function updateMeta() {
    const items = visible(), d = items.filter((x) => x.done).length;
    $(".t-bar i", W).style.width = items.length ? `${(d / items.length) * 100}%` : "0";
    $("[data-done]", W).textContent = `${d} of ${items.length} done`;
    $("[data-plan]", W).textContent = `Planned ${dur(planned())}`;
    $(".t-tt .pl", W).textContent = `Planned ${dur(planned())}`;
    $(".t-date", W).textContent = `${DAYS[(S.day - 1) % 7]}, November ${S.day}`;
    $(".t-about", W).innerHTML = `<div class="d-k" style="margin-bottom:6px">About this day</div>
      <div class="r">Done<b>${d} / ${items.length}</b></div><div class="r">Planned<b>${dur(planned())}</b></div><div class="r">Drawer<b>0</b></div>
      <div class="r">11/${S.day + 1}<b>${(S.extra[S.day + 1] || []).length} to-dos</b></div>`;
    renderCal();
  }
  /* calendar: November 2026 starts on a Sunday */
  const cal = $(".cal", W);
  function renderCal() {
    let h = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"].map((w, i) => `<span class="w${i === 0 ? " su" : i === 6 ? " sa" : ""}">${w}</span>`).join("");
    for (let d = 1; d <= 35; d++) {
      const col = (d - 1) % 7, dim = d > 30, items = d === 5 ? S.todos : S.extra[d] || [];
      const pr = items.length ? items.filter((x) => x.done).length / items.length : 0;
      h += `<button class="${col === 0 ? "su" : col === 6 ? "sa" : ""}${dim ? " dim" : ""}${!dim && d === S.day ? " sel" : ""}" data-d="${dim ? "" : d}">${dim ? d - 30 : d}${items.length && !dim ? `<span class="bar"><i style="width:${pr * 100}%"></i></span>` : ""}</button>`;
    }
    cal.innerHTML = h;
  }
  const goDay = (d) => { S.day = clamp(d, 1, 30); rows.clear(); list.innerHTML = ""; renderTodos(); };
  cal.addEventListener("click", (e) => { const b = e.target.closest("button[data-d]"); if (b && b.dataset.d) goDay(+b.dataset.d); });
  $("[data-today]", W).addEventListener("click", () => goDay(5));
  $("[data-prev]", W).addEventListener("click", () => goDay(S.day - 1));
  $("[data-next]", W).addEventListener("click", () => goDay(S.day + 1));

  /* timetable 08:00 to 20:00 in a scrolling grid: drag to create a block (15-minute snap), drag a block to move it */
  const grid = $(".grid", W), gin = $(".grid-in", W), T0 = 480, T1 = 1200, PX = 44 / 60;
  const ypx = (m) => (m - T0) * PX + 8;
  const yAt = (clientY) => (clientY - grid.getBoundingClientRect().top) / desk.scale + grid.scrollTop;
  const ymin = (y) => clamp(Math.round(((y - 8) / PX + T0) / 15) * 15, T0, T1);
  const bEls = new Map();
  let h = ""; for (let m = T0; m <= T1; m += 60) h += `<div class="hr" style="top:${ypx(m)}px"><span>${hm(m)}</span></div>`;
  gin.innerHTML = h + `<div class="d-now"></div>`; gin.style.height = `${ypx(T1) + 10}px`;
  const nowEl = $(".d-now", gin);
  desk.setNow = (m, follow) => { nowEl.style.top = `${ypx(m)}px`; if (follow) grid.scrollTop = clamp(ypx(m) - grid.clientHeight * .45, 0, gin.offsetHeight); };
  desk.setNow(680); requestAnimationFrame(() => (grid.scrollTop = ypx(530)));
  function renderGrid() {
    const keep = new Set(S.blocks.map((b) => b.id));
    for (const [id, el] of bEls) if (!keep.has(id)) { el.remove(); bEls.delete(id); }
    for (const b of S.blocks) {
      let el = bEls.get(b.id);
      if (!el) { el = document.createElement("div"); el.className = "blk"; el.dataset.id = b.id; gin.append(el); bEls.set(b.id, el); if (b.fresh) { el.classList.add("new"); b.fresh = false; } }
      el.style.top = `${ypx(b.s)}px`; el.style.height = `${Math.max(14, (b.e - b.s) * PX - 2)}px`;
      if (!el.querySelector("input")) el.innerHTML = `<b>${esc(b.title || "(No title)")}</b>${b.e - b.s >= 30 ? `<span>${hm(b.s)} – ${hm(b.e)}</span>` : ""}`;
    }
    updateMeta();
  }
  desk.setBlocks = (bs) => { S.blocks = bs; renderGrid(); };
  let drag = null;
  grid.addEventListener("pointerdown", (e) => {
    const y = yAt(e.clientY), blk = e.target.closest(".blk");
    if (blk?.querySelector("input")) return;
    grid.setPointerCapture(e.pointerId);
    if (blk) { const b = S.blocks.find((x) => x.id === +blk.dataset.id); drag = { mode: "move", b, off: ymin(y) - b.s, el: blk }; blk.classList.add("drag"); }
    else { const s = ymin(y); const ghost = document.createElement("div"); ghost.className = "blk ghost"; gin.append(ghost); drag = { mode: "new", s, el: ghost }; }
    move(e);
  });
  function move(e) {
    if (!drag) return;
    const m = ymin(yAt(e.clientY));
    if (drag.mode === "move") { const len = drag.b.e - drag.b.s, s = clamp(m - drag.off, T0, T1 - len); drag.b.s = s; drag.b.e = s + len; drag.el.style.top = `${ypx(s)}px`; const sp = $("span", drag.el); if (sp) sp.textContent = `${hm(s)} – ${hm(s + len)}`; updateMeta(); }
    else { const a = Math.min(drag.s, m), b = Math.max(drag.s + 15, m); drag.a = a; drag.b2 = b; drag.el.style.top = `${ypx(a)}px`; drag.el.style.height = `${(b - a) * PX - 2}px`; drag.el.innerHTML = `<b>New block</b><span>${hm(a)} – ${hm(b)}</span>`; }
  }
  grid.addEventListener("pointermove", move);
  grid.addEventListener("pointerup", () => {
    if (!drag) return;
    if (drag.mode === "move") { drag.el.classList.remove("drag"); emit("block"); }
    else {
      drag.el.remove();
      const b = { id: S.bid++, title: "", s: drag.a ?? drag.s, e: drag.b2 ?? drag.s + 15, fresh: true };
      S.blocks.push(b); renderGrid();
      const el = bEls.get(b.id); el.innerHTML = '<input type="text" placeholder="Title" aria-label="Block title">';
      const inp = $("input", el); inp.focus();
      inp.addEventListener("keydown", (k) => { if (k.key === "Enter") inp.blur(); k.stopPropagation(); });
      inp.addEventListener("blur", () => { b.title = inp.value.trim(); el.innerHTML = ""; renderGrid(); }, { once: true });
      emit("block");
    }
    drag = null;
  });

  /* daily report: collect sources, then stream markdown built from the day as it is right now */
  const rep = $(".t-rep", W), repBody = $(".body", rep), repIcons = $(".icons", rep);
  function reportText() {
    const done = S.todos.filter((t) => t.done), open = S.todos.filter((t) => !t.done), groups = {};
    const lines = ["## Done today"];
    for (const t of done) if (t.group) (groups[t.group] ||= []).push(t.text.toLowerCase());
    for (const [g, xs] of Object.entries(groups)) lines.push(`- **${g}**: ${xs.join(", ")}`);
    for (const t of done) if (!t.group) lines.push(`- ${t.text}`);
    if (!done.length) lines.push("- Kept the day open: nothing checked off yet");
    lines.push("", "## Next");
    for (const t of open.slice(0, 4)) lines.push(`- ${t.text}`);
    if (!open.length) lines.push("- Nothing left. Start tomorrow from an empty card");
    lines.push("", "## Notes", `- ${S.blocks.length} blocks on the timetable, ${dur(planned())} planned`, "- 7 GitHub events and 3 agent sessions read");
    return lines.join("\n");
  }
  function md(s, cursor) {
    const out = []; let ul = false;
    for (const ln of s.split("\n")) {
      if (ln.startsWith("## ")) { if (ul) { out.push("</ul>"); ul = false; } out.push(`<h4>${esc(ln.slice(3))}</h4>`); }
      else if (ln.startsWith("- ")) { if (!ul) { out.push("<ul>"); ul = true; } out.push(`<li>${esc(ln.slice(2)).replace(/\*\*(.+?)\*\*/g, "<b>$1</b>").replace(/\*\*(.*)$/, "<b>$1</b>")}</li>`); }
    }
    if (ul) out.push("</ul>");
    let h = out.join("");
    if (cursor) h = h.replace(/(<\/li><\/ul>|<\/h4>)$/, '<span class="cur"></span>$1');
    return h;
  }
  function renderReport() {
    const R = S.report;
    if (R.phase === "idle") { repIcons.innerHTML = `<button class="gen" data-gen>${ic("spark")}Generate report</button>`; repBody.innerHTML = '<p class="idle">Turns your to-dos and connected platform activity into a daily wrap-up.</p>'; return; }
    const srcs = `<div class="srcs">${R.srcs.map((s) => `<span class="src">#${s.n}${s.ok ? ` <span class="ok">${s.c}</span>` : ' <span class="sp"></span>'}</span>`).join("")}</div>`;
    repIcons.innerHTML = R.phase === "done" ? `<button data-edit aria-label="Edit">${ic("edit")}</button><button data-gen aria-label="Regenerate">${ic("sync")}</button><button data-copyr aria-label="Copy">${ic("copy")}</button><button data-del aria-label="Delete" style="color:var(--red)">${ic("trash")}</button>` : "";
    repBody.innerHTML = srcs + `<div class="md">${md(R.text.slice(0, R.shown), R.phase === "stream")}</div>`;
    repBody.scrollTop = repBody.scrollHeight;
  }
  let repTimer = 0;
  async function generate() {
    clearInterval(repTimer);
    const R = S.report; R.phase = "collect"; R.text = ""; R.shown = 0; R.srcs = [{ n: "GitHub", c: 7 }, { n: "AI Sessions", c: 3 }];
    renderReport();
    for (const s of R.srcs) { await new Promise((r) => setTimeout(r, 650)); s.ok = true; renderReport(); }
    R.phase = "stream"; R.text = reportText();
    repTimer = setInterval(() => {
      R.shown += 3;
      if (R.shown >= R.text.length) { R.shown = R.text.length; R.phase = "done"; clearInterval(repTimer); emit("report"); $('.d-tab[data-tab="todo"] .dot', W).classList.toggle("on", S.tab !== "todo"); }
      renderReport();
    }, 16);
  }
  repIcons.addEventListener("click", (e) => {
    if (e.target.closest("[data-gen]")) generate();
    if (e.target.closest("[data-del]")) { S.report.phase = "idle"; renderReport(); }
    if (e.target.closest("[data-copyr]")) navigator.clipboard?.writeText(S.report.text).catch(() => {});
  });
  desk.setReport = (phase, shown, srcsOk) => { const R = S.report; R.phase = phase; R.srcs = [{ n: "GitHub", c: 7, ok: srcsOk > 0 }, { n: "AI Sessions", c: 3, ok: srcsOk > 1 }]; R.text = reportText(); R.shown = Math.round(shown * R.text.length); renderReport(); };

  /* ---------- notes: select a passage to ask about it or rewrite it ---------- */
  const body = $(".n-body", W), doc = $(".n-doc", W);
  body.innerHTML = `
    <h3>1. Why</h3>
    <p><span class="s" data-alt="The harness records each step the TypeScript engine takes and replays it on the Rust engine.">The harness records every step of the TypeScript engine and replays it against the Rust one.</span> <span class="s" data-alt="The steps below show how.">See the steps.</span></p>
    <div class="alert"><b>Note</b><span class="s" data-alt="All fixtures are kept in parity/fixtures.">Fixtures live in <code>parity/fixtures</code>.</span></div>
    <h3>2. Steps</h3>
    <ul><li><span class="s" data-alt="Run pnpm parity:record to capture new fixtures.">Record with <code>pnpm parity:record</code></span></li><li><span class="s" data-alt="Run pnpm parity to compare both engines.">Replay with <code>pnpm parity</code></span></li></ul>
    <div class="flow"><span>TS engine</span><i></i><span>fixtures</span><i></i><span>Rust engine</span></div>
    <p><span class="s" data-alt="If a step differs, the replay stops and names the first operation that changed.">When a step differs, the replay stops at the first operation whose result or database change does not match.</span></p>`;
  const ANSWERS = [
    [/rust|typescript|engine/i, "Two implementations of the same database functions. The TypeScript one is the reference; every step it takes is recorded, then the Rust one has to reproduce the same return values and the same rows."],
    [/fixture/i, "Fixtures are the recorded steps: the call, its arguments, what it returned and what changed in SQLite. They live in the repo so a change in behavior shows up as a diff."],
    [/record/i, "Recording runs the scenarios against the TypeScript engine and writes the fixtures. You only do it when you meant to change behavior."],
    [/replay|differ|stop/i, "Replay feeds the same scenarios to the other engine and compares step by step, so the first mismatch points at the exact operation that drifted."],
    [/./, "It's the safety net for the port: anything the old engine did, the new one has to do the same way, down to the database rows."],
  ];
  const FOLLOW = ["Short version: record once, replay on every change.", "Yes. A mismatch fails the test, and the fixture diff shows what moved.", "Keep the fixtures in git and review their diff like code."];
  let fab = null, thread = null, fi = 0;
  const killFab = () => { fab?.remove(); fab = null; };
  const inWin = (rect) => { const wr = W.getBoundingClientRect(), s = desk.scale; return { x: (rect.left - wr.left) / s, y: (rect.top - wr.top) / s }; };
  body.addEventListener("mouseup", () => setTimeout(() => {
    const sel = getSelection();
    if (!sel.rangeCount || sel.isCollapsed || !body.contains(sel.anchorNode)) return;
    const range = sel.getRangeAt(0), p = inWin(range.getBoundingClientRect()), text = sel.toString().trim();
    killFab();
    fab = document.createElement("div"); fab.className = "fab";
    fab.innerHTML = `<button data-ask>${ic("msg")}Ask</button><button data-edit>${ic("cut")}Edit</button>`;
    fab.style.left = `${p.x}px`; fab.style.top = `${Math.max(8, p.y - 40)}px`;
    W.append(fab);
    $("[data-ask]", fab).addEventListener("mousedown", (e) => { e.preventDefault(); ask(range, text); });
    $("[data-edit]", fab).addEventListener("mousedown", (e) => { e.preventDefault(); edit(range); });
  }, 0));
  W.addEventListener("mousedown", (e) => { if (fab && !fab.contains(e.target)) killFab(); });
  function stream(el, txt, done) {
    let i = 0; const t = setInterval(() => { i += 2; el.textContent = txt.slice(0, i); el.parentElement.scrollTop = 1e6; if (i >= txt.length) { clearInterval(t); done && done(); } }, 18);
  }
  const answerFor = (text) => ANSWERS.find(([re]) => re.test(text))[1];
  function threadBox(text) {
    thread?.remove();
    thread = document.createElement("div"); thread.className = "thread d-box";
    thread.innerHTML = `<button class="x" aria-label="Close">✕</button><div class="q"></div><div class="msgs"></div><form><input placeholder="Ask a follow-up…" aria-label="Follow-up"><button class="d-chip" type="submit">${ic("spark")}</button></form>`;
    $(".q", thread).textContent = `“${text.length > 80 ? text.slice(0, 80) + "…" : text}”`;
    doc.append(thread);
    $(".x", thread).addEventListener("click", () => { thread.remove(); thread = null; });
    $("input", thread).addEventListener("keydown", (e) => e.stopPropagation());
    return $(".msgs", thread);
  }
  function openThread(text) {
    const msgs = threadBox(text);
    const say = (who, txt, cb) => { const b = document.createElement("div"); b.className = `bub ${who}`; msgs.append(b); if (who === "me") { b.textContent = txt; cb && cb(); } else stream(b, txt, cb); };
    say("me", "What does this mean here?");
    setTimeout(() => say("ai", answerFor(text), () => emit("ask")), 450);
    $("form", thread).addEventListener("submit", (e) => { e.preventDefault(); const inp = $("input", thread); if (!inp.value.trim()) return; say("me", inp.value.trim()); inp.value = ""; setTimeout(() => say("ai", FOLLOW[fi++ % FOLLOW.length]), 400); });
  }
  function ask(range, text) {
    killFab();
    const mark = document.createElement("mark");
    try { range.surroundContents(mark); } catch { mark.append(range.extractContents()); range.insertNode(mark); }
    getSelection().removeAllRanges();
    mark.addEventListener("click", () => { if (!thread) openThread(text); });
    openThread(text);
  }
  function edit(range) {
    killFab();
    const start = range.startContainer.nodeType === 1 ? range.startContainer : range.startContainer.parentElement;
    const sn = start.closest(".s") || $$(".s", body).find((s) => range.intersectsNode(s));
    getSelection().removeAllRanges();
    if (!sn || sn.dataset.done) return;
    const old = sn.innerHTML;
    sn.innerHTML = `<del>${old}</del> <ins>${esc(sn.dataset.alt)}</ins><span class="diffbar"><button class="ok">Apply</button><button>Discard</button></span>`;
    const [ok, no] = $$(".diffbar button", sn);
    ok.addEventListener("click", () => { sn.textContent = sn.dataset.alt; sn.dataset.done = 1; sn.animate([{ background: "color-mix(in srgb, var(--green) 25%, transparent)" }, { background: "transparent" }], { duration: 900 }); emit("edit"); });
    no.addEventListener("click", () => { sn.innerHTML = old; });
  }
  // scripted: the first sentence gets highlighted and a thread answers it, p from 0 to 1
  const s0 = $(".s", body);
  desk.scriptAsk = (p) => {
    const mark = $("mark", s0);
    if (p < 0) { if (mark) mark.replaceWith(...mark.childNodes); thread?.remove(); thread = null; return; }
    if (!mark) { const m = document.createElement("mark"); m.append(...s0.childNodes); s0.append(m); }
    const text = s0.textContent;
    if (!thread || !thread.dataset.scripted) { const msgs = threadBox(text); thread.dataset.scripted = 1; msgs.innerHTML = '<div class="bub me">What does this mean here?</div><div class="bub ai"></div>'; }
    const ai = $(".bub.ai", thread), a = answerFor(text);
    ai.textContent = a.slice(0, Math.round(clamp((p - .15) / .7, 0, 1) * a.length)) || "…";
  };

  /* ---------- ERD: drag tables, click one for its columns, a sync adds a table ---------- */
  const T = [
    { n: "users", c: "Accounts", x: 40, y: 50, cols: [["PK", "id", "bigint"], ["UK", "email", "varchar(255)"], ["", "name", "varchar(64)"]] },
    { n: "orders", c: "Customer orders", x: 320, y: 30, cols: [["PK", "id", "bigint"], ["FK", "user_id", "bigint", "users"], ["", "status", "enum"], ["", "created_at", "datetime"]] },
    { n: "order_items", c: "Lines of an order", x: 600, y: 110, cols: [["PK", "id", "bigint"], ["FK", "order_id", "bigint", "orders"], ["", "product_id", "bigint"], ["", "qty", "int"]] },
    { n: "payments", c: "One payment per order", x: 320, y: 290, cols: [["PK", "id", "bigint"], ["FK", "order_id", "bigint", "orders"], ["", "amount", "decimal(12,2)"]] },
    { n: "shipments", c: "Added in this sync", x: 600, y: 330, hidden: true, cols: [["PK", "id", "bigint"], ["FK", "order_id", "bigint", "orders"], ["", "carrier", "varchar(32)"], ["", "shipped_at", "datetime"]] },
  ];
  const erdCv = $(".cv.erd", W), erdWorld = $(".world", erdCv), erdWires = $(".wires", erdCv);
  const side = $('[data-pane="erd"] .side', W), banner = $('[data-pane="erd"] .banner', W);
  let erdReady = false, focusT = null;
  function drawErd() {
    if (!erdReady) {
      erdReady = true;
      for (const t of T) {
        const el = document.createElement("div"); el.className = "tbl"; el.dataset.n = t.n;
        el.innerHTML = `<div class="th">${t.n}<small>${t.c}</small></div>` + t.cols.map(([k, c, ty]) => `<div class="tr"><span class="k ${k.toLowerCase()}">${k}</span><span class="c">${c}</span><span class="ty">${ty}</span></div>`).join("");
        el.style.left = `${t.x}px`; el.style.top = `${t.y}px`; if (t.hidden) el.style.display = "none";
        erdWorld.append(el); t.el = el;
        dragger($(".th", el), (dx, dy) => { t.x += dx; t.y += dy; el.style.left = `${t.x}px`; el.style.top = `${t.y}px`; wires(); }, () => setFocus(focusT === t ? null : t, true));
      }
    }
    wires();
  }
  const rowY = (t, col) => t.y + 33 + 25.5 * t.cols.findIndex((c) => c[1] === col) + 12;
  function wires() {
    let h = "";
    for (const t of T) {
      if (t.hidden) continue;
      for (const [, c, , ref] of t.cols) {
        if (!ref) continue;
        const r = T.find((x) => x.n === ref), y1 = rowY(t, c), y2 = rowY(r, "id");
        const hot = focusT && (focusT === t || focusT === r), cls = hot ? "hot" : focusT ? "cold" : "";
        if (Math.abs(t.x - r.x) < 150) { const lx = Math.min(t.x, r.x) - 26; h += `<path class="${cls}" d="M${t.x} ${y1} H${lx} V${y2} H${r.x}"/>`; continue; }
        const right = t.x > r.x, x1 = right ? t.x : t.x + 196, x2 = right ? r.x + 196 : r.x, mx = (x1 + x2) / 2;
        h += `<path class="${cls}" d="M${x1} ${y1} H${mx} V${y2} H${x2}"/>`;
      }
    }
    erdWires.innerHTML = h;
  }
  function setFocus(t, user) {
    focusT = t;
    const rel = new Set(t ? [t.n, ...t.cols.filter((c) => c[3]).map((c) => c[3]), ...T.filter((x) => x.cols.some((c) => c[3] === t.n)).map((x) => x.n)] : []);
    for (const x of T) { x.el.classList.toggle("hot", t === x); x.el.classList.toggle("cold", !!t && !rel.has(x.n)); }
    wires();
    if (!t) { side.classList.remove("on"); return; }
    const refs = T.filter((x) => !x.hidden && x.cols.some((c) => c[3] === t.n));
    side.innerHTML = `<div class="d-k">Table</div><h4>${t.n}</h4><div style="color:var(--text-2);font-size:12px">${t.c}</div>
      <table><tr><th>Key</th><th>Column</th><th>Type</th><th>Null</th></tr>${t.cols.map(([k, c, ty]) => `<tr><td style="color:var(--amber);font:600 10px/1 var(--mono)">${k}</td><td>${c}</td><td class="m">${ty}</td><td class="m">${k ? "NOT NULL" : "NULL"}</td></tr>`).join("")}</table>
      <div class="d-k" style="margin-top:16px">Referenced by</div><table>${refs.map((x) => `<tr><td class="m" style="color:var(--amber)">${x.n}.order_id</td><td class="m">${x.n === "payments" ? "one-to-one" : "one-to-many"}</td></tr>`).join("") || '<tr><td class="m">nothing</td></tr>'}</table>`;
    side.classList.add("on");
    if (user) emit("table");
  }
  function showShipments(on, withBanner) {
    const sh = T.find((x) => x.n === "shipments");
    if (sh.hidden === !on) return;
    sh.hidden = !on; sh.el.style.display = on ? "" : "none"; sh.el.classList.toggle("fresh", on); wires();
    if (on && withBanner) { banner.innerHTML = "Since the last sync: <b>+1 table</b> shipments"; banner.classList.add("on"); }
    if (!on) banner.classList.remove("on");
  }
  $("[data-sync]", W).addEventListener("click", (e) => {
    const b = e.currentTarget; if (b.classList.contains("spin")) return;
    b.classList.add("spin"); $("span", b).textContent = "syncing…";
    setTimeout(() => {
      b.classList.remove("spin"); $("span", b).textContent = "synced just now";
      const sh = T.find((x) => x.n === "shipments");
      if (sh.hidden) showShipments(true, true); else { banner.innerHTML = "Nothing changed since the last sync"; banner.classList.add("on"); }
      setTimeout(() => banner.classList.remove("on"), 3200);
      emit("sync");
    }, 1300);
  });
  desk.scriptErd = (p) => {
    drawErd();
    const orders = T.find((x) => x.n === "orders"), want = p >= .2 && p < .55 ? orders : null;
    if (focusT !== want) setFocus(want);
    showShipments(p >= .6, true);
    banner.classList.toggle("on", p >= .6 && p < .95);
    $("[data-sync] span", W).textContent = p >= .6 ? "synced just now" : "synced 2m ago";
  };
  const zooms = new WeakMap();
  function dragger(handle, onMove, onClick) {
    let st = null;
    handle.addEventListener("pointerdown", (e) => { if (e.target.isContentEditable) return; e.stopPropagation(); st = { x: e.clientX, y: e.clientY, moved: 0 }; handle.setPointerCapture(e.pointerId); handle.style.cursor = "grabbing"; });
    handle.addEventListener("pointermove", (e) => { if (!st) return; const z = zooms.get(handle.closest(".cv"))?.z || 1; const dx = (e.clientX - st.x) / desk.scale / z, dy = (e.clientY - st.y) / desk.scale / z; st.moved += Math.abs(dx) + Math.abs(dy); st.x = e.clientX; st.y = e.clientY; onMove(dx, dy); });
    handle.addEventListener("pointerup", () => { if (st && st.moved < 4) onClick(); st = null; handle.style.cursor = ""; });
  }
  /* pan and zoom for both canvases */
  function panZoom(cv) {
    const world = $(".world", cv), st = { x: 0, y: 0, z: 1 }; zooms.set(cv, st);
    const apply = () => { world.style.transform = `translate(${st.x}px, ${st.y}px) scale(${st.z})`; };
    let p = null;
    cv.addEventListener("pointerdown", (e) => { if (e.target.closest(".tbl,.node")) return; p = { x: e.clientX, y: e.clientY }; cv.setPointerCapture(e.pointerId); cv.style.cursor = "grabbing"; });
    cv.addEventListener("pointermove", (e) => { if (!p) return; st.x += (e.clientX - p.x) / desk.scale; st.y += (e.clientY - p.y) / desk.scale; p = { x: e.clientX, y: e.clientY }; apply(); });
    cv.addEventListener("pointerup", () => { p = null; cv.style.cursor = ""; });
    cv.addEventListener("wheel", (e) => { e.preventDefault(); const r = cv.getBoundingClientRect(); const mx = (e.clientX - r.left) / desk.scale, my = (e.clientY - r.top) / desk.scale; const nz = clamp(st.z * Math.exp(-e.deltaY * .0015), .4, 2.4); st.x = mx - (mx - st.x) * (nz / st.z); st.y = my - (my - st.y) * (nz / st.z); st.z = nz; apply(); }, { passive: false });
    return { reset: () => { st.x = 0; st.y = 0; st.z = 1; world.style.transition = "transform .5s cubic-bezier(.2,1,.3,1)"; apply(); setTimeout(() => (world.style.transition = ""), 500); } };
  }
  panZoom(erdCv);

  /* ---------- diagrams: the flow editor. Drag a step, pull a dot to connect, double-click to rename, lines angular or curved ---------- */
  const SVGNS = "http://www.w3.org/2000/svg";
  const dgmCv = $(".cv.dgm", W), dgmWorld = $(".world", dgmCv), dgmWires = $(".wires", dgmCv), dgmPZ = panZoom(dgmCv);
  // shapes as the app draws them: rect, round (a pill), diamond (a decision), db (a cylinder)
  const N = [["cart", "Cart", 60, 200, "rect"], ["check", "Checkout", 200, 200, "rect"], ["pay", "Payment?", 370, 192, "diamond"], ["paid", "Paid", 590, 110, "round"],
    ["fail", "Failed", 590, 300, "rect"], ["ship", "Shipped", 780, 110, "round"], ["ledger", "Ledger", 780, 196, "db"], ["retry", "Retry card", 780, 300, "rect"]]
    .map(([id, label, x, y, shape]) => ({ id, label, x, y, shape }));
  const E = [["cart", "check"], ["check", "pay"], ["pay", "paid", "yes"], ["pay", "fail", "no"], ["paid", "ship"], ["paid", "ledger"], ["fail", "retry", "", 1], ["retry", "check", "", 1]]
    .map(([a, b, label, dot]) => ({ a, b, label, dot }));
  let curved = false, dgmReady = false, focusN = null, tool = "v", made = 0;
  const box = (id) => { const el = N.find((n) => n.id === id).el; return { x: el.offsetLeft, y: el.offsetTop, w: el.offsetWidth, h: el.offsetHeight }; };
  const toWorld = (e) => { const r = dgmCv.getBoundingClientRect(), st = zooms.get(dgmCv); return { x: ((e.clientX - r.left) / desk.scale - st.x) / st.z, y: ((e.clientY - r.top) / desk.scale - st.y) / st.z }; };
  function addNode(n) {
    const el = document.createElement("div"); el.className = `node ${n.shape}`; el.dataset.id = n.id;
    el.innerHTML = '<span class="lb"></span>' + ["t", "r", "b", "l"].map((s) => `<i class="dot" data-s="${s}"></i>`).join("");
    $(".lb", el).textContent = n.label; el.style.left = `${n.x}px`; el.style.top = `${n.y}px`;
    dgmWorld.append(el); n.el = el;
    dragger(el, (dx, dy) => { n.x += dx; n.y += dy; el.style.left = `${n.x}px`; el.style.top = `${n.y}px`; dgmCv.classList.add("dragging"); paintDgm(); emit("move"); },
      () => { focusN = focusN === n.id ? null : n.id; paintDgm(); emit("node"); });
    el.addEventListener("pointerup", () => dgmCv.classList.remove("dragging"));
    el.addEventListener("dblclick", (e) => { e.stopPropagation(); rename(n); });
    $$(".dot", el).forEach((d) => d.addEventListener("pointerdown", (e) => connect(e, n)));
  }
  function rename(n) {
    const lb = $(".lb", n.el); lb.contentEditable = "true"; lb.focus();
    const r = document.createRange(); r.selectNodeContents(lb); const sel = getSelection(); sel.removeAllRanges(); sel.addRange(r);
    lb.onkeydown = (e) => { e.stopPropagation(); if (e.key === "Enter" || e.key === "Escape") { e.preventDefault(); lb.blur(); } };
    lb.onblur = () => { lb.contentEditable = "false"; n.label = lb.textContent.trim() || n.label; lb.textContent = n.label; paintDgm(); };
  }
  // drag from a dot on a step's edge to another step to add an arrow
  function connect(e, n) {
    e.stopPropagation(); e.preventDefault();
    const B = box(n.id), at = { t: [B.x + B.w / 2, B.y], r: [B.x + B.w, B.y + B.h / 2], b: [B.x + B.w / 2, B.y + B.h], l: [B.x, B.y + B.h / 2] }[e.target.dataset.s];
    const ghost = document.createElementNS(SVGNS, "path"); ghost.setAttribute("class", "ghost"); dgmWires.append(ghost);
    const move = (ev) => { const p = toWorld(ev); ghost.setAttribute("d", `M${at[0]} ${at[1]} L${p.x} ${p.y}`); };
    const up = (ev) => {
      removeEventListener("pointermove", move); removeEventListener("pointerup", up); ghost.remove();
      const hit = document.elementFromPoint(ev.clientX, ev.clientY)?.closest(".node"), to = hit && N.find((x) => x.el === hit);
      if (to && to !== n && !E.some((x) => x.a === n.id && x.b === to.id)) { E.push({ a: n.id, b: to.id }); paintDgm(); emit("connect"); }
    };
    addEventListener("pointermove", move); addEventListener("pointerup", up); move(e);
  }
  function place(shape, p) {
    const n = { id: `new${++made}`, label: "New step", x: Math.round(p.x - 38), y: Math.round(p.y - 16), shape };
    N.push(n); addNode(n); paintDgm(); rename(n);
  }
  // forward goes right side to left side, a step far behind loops under both, the rest leave by the top or bottom.
  // Each kind keeps the same commands in both line styles, so the browser can morph angular into curved
  function route(A, B) {
    const acx = A.x + A.w / 2, acy = A.y + A.h / 2, bcx = B.x + B.w / 2, bcy = B.y + B.h / 2;
    if (B.x >= A.x + A.w + 12) {
      const x1 = A.x + A.w, y1 = acy, x2 = B.x, y2 = bcy, mx = (x1 + x2) / 2, ym = (y1 + y2) / 2;
      return { d: curved ? `M${x1} ${y1} C${mx} ${y1} ${mx} ${y1 + (y2 - y1) * .25} ${mx} ${ym} C${mx} ${y1 + (y2 - y1) * .75} ${mx} ${y2} ${x2} ${y2}` : `M${x1} ${y1} C${mx} ${y1} ${mx} ${y1} ${mx} ${ym} C${mx} ${y2} ${mx} ${y2} ${x2} ${y2}`, lx: mx + 6, ly: ym - 6 };
    }
    if (bcx < acx - 60 && acx - bcx > Math.abs(bcy - acy)) {
      const x1 = acx, y1 = A.y + A.h, x2 = bcx, y2 = B.y + B.h, low = Math.max(y1, y2) + 46;
      return { d: curved ? `M${x1} ${y1} C${x1} ${low + 40} ${x2} ${low + 40} ${x2} ${y2} L${x2} ${y2} L${x2} ${y2}` : `M${x1} ${y1} C${x1} ${low} ${x1} ${low} ${x1} ${low} L${x2} ${low} L${x2} ${y2}`, lx: (x1 + x2) / 2, ly: low - 6 };
    }
    const down = bcy >= acy, x1 = acx, y1 = down ? A.y + A.h : A.y, x2 = bcx, y2 = down ? B.y : B.y + B.h, my = (y1 + y2) / 2, xm = (x1 + x2) / 2;
    return { d: curved ? `M${x1} ${y1} C${x1} ${my} ${x1 + (x2 - x1) * .25} ${my} ${xm} ${my} C${x1 + (x2 - x1) * .75} ${my} ${x2} ${my} ${x2} ${y2}` : `M${x1} ${y1} C${x1} ${my} ${x1} ${my} ${xm} ${my} C${x2} ${my} ${x2} ${my} ${x2} ${y2}`, lx: xm + 6, ly: my - 6 };
  }
  function drawDgm() {
    if (!dgmReady) {
      dgmReady = true;
      dgmWires.innerHTML = '<defs><marker id="arr" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0 0L10 5L0 10z" fill="currentColor" stroke="none"/></marker></defs>';
      dgmWires.style.color = "var(--text-3)";
      N.forEach(addNode);
    }
    paintDgm();
  }
  function paintDgm() {
    if (!dgmReady || !N[0].el.offsetWidth) return;
    for (const e of E) {
      if (!e.p) {
        e.p = document.createElementNS(SVGNS, "path"); e.p.setAttribute("marker-end", "url(#arr)"); dgmWires.append(e.p);
        if (e.label) { e.t = document.createElementNS(SVGNS, "text"); dgmWires.append(e.t); }
      }
      const r = route(box(e.a), box(e.b)), hot = focusN && (e.a === focusN || e.b === focusN);
      e.p.setAttribute("d", r.d);
      e.p.setAttribute("class", `${hot ? "hot" : focusN ? "cold" : ""}${e.dot ? " dot" : ""}`.trim());
      if (e.t) { e.t.setAttribute("x", r.lx); e.t.setAttribute("y", r.ly); e.t.textContent = e.label; }
    }
    for (const n of N) {
      const rel = focusN && (n.id === focusN || E.some((e) => (e.a === focusN && e.b === n.id) || (e.b === focusN && e.a === n.id)));
      n.el.classList.toggle("hot", focusN === n.id); n.el.classList.toggle("cold", !!focusN && !rel);
    }
    $$("[data-curve] span", W).forEach((x) => x.classList.toggle("on", (x.dataset.c === "1") === curved));
    $$("[data-tool]", W).forEach((x) => x.classList.toggle("on", x.dataset.tool === tool));
    dgmCv.classList.toggle("placing", tool !== "v");
  }
  $("[data-curve]", W).addEventListener("click", (e) => { const s = e.target.closest("[data-c]"); if (!s) return; curved = s.dataset.c === "1"; paintDgm(); emit("curve"); });
  $("[data-fit]", W).addEventListener("click", () => dgmPZ.reset());
  $(".fl-tools", W).addEventListener("click", (e) => { const b = e.target.closest("[data-tool]"); if (!b) return; tool = b.dataset.tool; paintDgm(); });
  // with a shape picked, a click on the board places it; a double-click on empty board adds a box
  let downAt = null;
  dgmCv.addEventListener("pointerdown", (e) => { downAt = e.target.closest(".node") ? null : { x: e.clientX, y: e.clientY }; });
  dgmCv.addEventListener("click", (e) => {
    if (!downAt || tool === "v" || Math.hypot(e.clientX - downAt.x, e.clientY - downAt.y) > 4) return;
    const shape = tool; tool = "v"; place(shape, toWorld(e));
  });
  dgmCv.addEventListener("dblclick", (e) => { if (!e.target.closest(".node")) place("rect", toWorld(e)); });
  desk.scriptDgm = (p) => { drawDgm(); const c = p >= .5, f = p >= .2 && p < .85 ? "pay" : null; if (c !== curved || f !== focusN) { curved = c; focusN = f; paintDgm(); } };

  /* ---------- ⌘K quick search ---------- */
  const qs = $(".qs", W), qin = $("input", qs), qres = $(".res", qs);
  const HITS = [["Parity harness", "Note", "notes"], ["Release", "Note", "notes"], ["Inbox", "Note", "notes"], ["Reading", "Note", "notes"], ["Orders", "Diagram", "dgm"], ["Checkout flow", "Diagram", "dgm"], ["orders", "Table", "erd"], ["payments", "Table", "erd"], ["users", "Table", "erd"]];
  let qi = 0, qh = [];
  function qrender() { const q = qin.value.trim().toLowerCase(); qh = HITS.filter(([n]) => n.toLowerCase().includes(q)).slice(0, 7); qi = clamp(qi, 0, Math.max(0, qh.length - 1)); qres.innerHTML = qh.map(([n, k], i) => `<div class="hit${i === qi ? " on" : ""}" data-i="${i}">${ic(k === "Table" ? "erd" : k === "Diagram" ? "dgm" : "file")}${esc(n)}<small>${k}</small></div>`).join("") || '<div class="hit">No matches</div>'; }
  function qopen() { qs.classList.add("on"); qin.value = ""; qi = 0; qrender(); setTimeout(() => qin.focus(), 30); emit("search"); }
  function qgo(i) { const hit = qh[i]; if (!hit) return; qs.classList.remove("on"); tab(hit[2]); if (hit[2] === "erd") setTimeout(() => { const t = T.find((x) => x.n === hit[0]); if (t) setFocus(t, true); }, 80); }
  qin.addEventListener("input", qrender);
  qin.addEventListener("keydown", (e) => { e.stopPropagation(); if (e.key === "ArrowDown") { qi++; qrender(); e.preventDefault(); } if (e.key === "ArrowUp") { qi--; qrender(); e.preventDefault(); } if (e.key === "Enter") qgo(qi); if (e.key === "Escape") qs.classList.remove("on"); });
  qres.addEventListener("click", (e) => { const hit = e.target.closest("[data-i]"); hit && qgo(+hit.dataset.i); });
  qs.addEventListener("mousedown", (e) => { if (e.target === qs) qs.classList.remove("on"); });
  $("[data-qs]", W).addEventListener("click", qopen);
  desk.key = (e) => {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") { e.preventDefault(); qopen(); return true; }
    if ((e.metaKey || e.ctrlKey) && /^[1-4]$/.test(e.key)) { e.preventDefault(); tab(["todo", "notes", "erd", "dgm"][+e.key - 1]); return true; }
    return false;
  };

  renderTodos(); renderGrid(); renderReport();
  return desk;
}

/* ================= the day: the scroll is the clock ================= */
const B0 = 510, B1 = 1170; // 08:30 to 19:30
const MOMENTS = [
  [510, "Before the day", "An empty card and a quiet calendar."],
  [540, "Write the day down", "To-dos typed into the card. A release group is already waiting."],
  [600, "Block the morning", "Standup, then two hours of deep work dragged onto the timetable."],
  [660, "Ask the note", "Stuck on a sentence? Select it and ask. The answer stays beside the text, not in the note."],
  [750, "Lunch", "A block for that too. The planned total keeps count."],
  [810, "Read the schema", "Amber draws the database from a read-only snapshot, without AI. A sync shows what changed."],
  [900, "Sketch the flow", "Drag the steps around, pull a dot to connect them, and paste Mermaid in when you have it."],
  [960, "Ship it", "Changelog, tag, push. The release group fills up."],
  [1065, "Write it up", "One click under the card. The AI reads the day, GitHub and your agent sessions."],
  [1110, "Lamp on", "The sun is down. The desk goes dark and the report is done."],
];
const TABS = [[510, "todo"], [660, "notes"], [750, "todo"], [810, "erd"], [900, "dgm"], [960, "todo"]];
const TYPED = [{ at: 548, text: "Review the parity fixtures", id: 1 }, { at: 556, text: "Reply to the design thread", id: 5 }, { at: 564, text: "Book the meeting room", id: 6 }];
const CHECKS = [[645, 1], [770, 5], [975, 2], [995, 3], [1015, 4], [1040, 6]];
const BLOCKS = [{ id: 1, title: "Standup", s: 540, e: 555, at: 592 }, { id: 2, title: "Deep work", s: 600, e: 720, at: 604, grow: 18 }, { id: 3, title: "Lunch", s: 750, e: 810, at: 752 }, { id: 4, title: "Release", s: 960, e: 1020, at: 962 }];
const SKY = [[510, [205, 216, 234], [235, 228, 214]], [660, [232, 236, 244], [244, 244, 247]], [900, [236, 236, 240], [240, 236, 228]], [1020, [246, 214, 168], [233, 168, 104]], [1080, [190, 104, 54], [70, 36, 26]], [1110, [24, 16, 14], [6, 6, 8]], [1170, [0, 0, 0], [0, 0, 0]]];
function skyAt(t) {
  let i = 0; while (i < SKY.length - 2 && SKY[i + 1][0] < t) i++;
  const [a, ca, cb] = SKY[i], [b, da, db] = SKY[i + 1], k = clamp((t - a) / (b - a), 0, 1);
  const mix = (c, d) => c.map((v, j) => Math.round(lerp(v, d[j], k)));
  return [mix(ca, da), mix(cb, db)];
}
const scene = $("#day"), track = $("#track"), handle = $("#handle");
const dayDesk = makeDesk($("#desk-day"), { todos: [{ id: 2, group: "Release v0.24", text: "Write the changelog", done: false }, { id: 3, group: "Release v0.24", text: "Tag and push", done: false }, { id: 4, group: "Release v0.24", text: "Rebuild the app", done: false }], blocks: [] });
for (let m = 540; m <= 1140; m += 60) { const s = document.createElement("span"); s.className = "tick"; s.style.left = `${((m - B0) / (B1 - B0)) * 100}%`; s.textContent = hm(m); track.append(s); }
for (const b of BLOCKS) { const s = document.createElement("span"); s.className = "mk"; s.style.left = `${((b.s - B0) / (B1 - B0)) * 100}%`; s.style.width = `${((b.e - b.s) / (B1 - B0)) * 100}%`; track.append(s); }
$("#clock").innerHTML = [0, 1, "sep", 2, 3].map((d) => (d === "sep" ? '<span class="sep">:</span>' : `<span class="col">${Array.from({ length: 10 }, (_, i) => `<i>${i}</i>`).join("")}</span>`)).join("");
$("#say").innerHTML = MOMENTS.map(([, b, s]) => `<div class="off"><b>${esc(b)}</b><span>${esc(s)}</span></div>`).join("");
const seekTime = (t) => { const top = scene.getBoundingClientRect().top + scrollY, y = top + clamp((t - B0) / (B1 - B0), 0, 1) * (scene.offsetHeight - innerHeight); lenis ? lenis.scrollTo(y, { immediate: true }) : scrollTo(0, y); };
const seekX = (cx) => { const r = track.getBoundingClientRect(); seekTime(lerp(B0, B1, clamp((cx - r.left) / r.width, 0, 1))); };
let scrubbing = false;
track.addEventListener("pointerdown", (e) => { scrubbing = true; track.setPointerCapture(e.pointerId); seekX(e.clientX); });
track.addEventListener("pointermove", (e) => scrubbing && seekX(e.clientX));
track.addEventListener("pointerup", () => (scrubbing = false));
track.addEventListener("keydown", (e) => { const d = { ArrowRight: 15, ArrowLeft: -15, PageUp: -60, PageDown: 60 }[e.key]; if (d) { e.preventDefault(); seekTime(dayLast + d); } });

let dayLast = -1, dayDark = null;
function frameDay() {
  const r = scene.getBoundingClientRect();
  if (r.bottom < 0 || r.top > innerHeight) return;
  const p = clamp(-r.top / (scene.offsetHeight - innerHeight), 0, 1), t = Math.round(lerp(B0, B1, p));
  if (t === dayLast) return;
  dayLast = t;
  const s = hm(t).replace(":", "");
  $$("#clock .col").forEach((c, i) => $$("i", c).forEach((x) => (x.style.transform = `translateY(${-s[i] * 100}%)`)));
  let mi = 0; MOMENTS.forEach(([m], i) => { if (t >= m) mi = i; });
  $$("#say > div").forEach((d, i) => d.classList.toggle("off", i !== mi));
  handle.style.left = `${p * 100}%`; handle.dataset.t = hm(t); track.setAttribute("aria-valuenow", t); track.setAttribute("aria-valuetext", hm(t));
  // sky, sun and the ink that stays readable on it
  const [top, bot] = skyAt(t);
  $("#sky").style.background = `linear-gradient(180deg, rgb(${top}), rgb(${bot}))`;
  $("#stick").style.setProperty("--ink-day", top[0] * .3 + top[1] * .59 + top[2] * .11 > 140 ? "#1d1d1f" : "#f5f5f7");
  const sp = clamp((t - 510) / (1100 - 510), 0, 1), sun = $("#sun");
  sun.style.left = `${8 + sp * 80}%`; sun.style.top = `${70 - Math.sin(sp * Math.PI) * 58}%`;
  sun.style.background = `radial-gradient(circle, rgba(255,${Math.round(lerp(236, 150, sp))},${Math.round(lerp(180, 60, sp))},.95), transparent 68%)`;
  sun.style.opacity = t > 1105 ? 0 : 1;
  // the lamp comes on: the desk switches to dark
  const dark = t >= 1110;
  if (dark !== dayDark) { dayDark = dark; const d = $("#desk-day"); d.classList.toggle("scope-dark", dark); d.classList.toggle("scope-light", !dark); if (dark && !reduce) { const f = $("#flash"); f.style.opacity = 1; setTimeout(() => (f.style.opacity = 0), 700); } }
  // which workspace is open
  let tb = "todo"; TABS.forEach(([m, x]) => { if (t >= m) tb = x; });
  dayDesk.tab(tb);
  dayDesk.scriptAsk(t >= 670 && t < 750 ? (t - 670) / 70 : -1);
  if (tb === "erd") dayDesk.scriptErd((t - 810) / 90);
  if (tb === "dgm") dayDesk.scriptDgm((t - 900) / 60);
  // to-dos typed in, then checked
  const S = dayDesk.S;
  let typing = "";
  for (const b of TYPED) {
    const has = S.todos.some((x) => x.id === b.id);
    if (t >= b.at && !has) dayDesk.addTodo(b.text, b.id);
    if (t < b.at && has) dayDesk.removeTodo(b.id);
    if (t < b.at && t >= b.at - 8) typing = b.text.slice(0, Math.round(((t - (b.at - 8)) / 8) * b.text.length));
  }
  dayDesk.setTyping(typing);
  for (const [at, id] of CHECKS) dayDesk.setTodo(id, t >= at);
  // blocks appear; deep work grows from its start as if dragged
  dayDesk.setBlocks(BLOCKS.filter((b) => t >= b.at).map((b) => {
    const e = b.grow ? Math.min(b.e, b.s + 15 + Math.max(0, t - b.at) * ((b.e - b.s - 15) / b.grow)) : b.e;
    return { id: b.id, title: b.title, s: b.s, e: Math.max(b.s + 15, Math.round(e / 15) * 15) };
  }));
  dayDesk.setNow(clamp(t, 480, 1200), true);
  // report: collect, stream, done
  if (t < 1065) dayDesk.setReport("idle", 0, 0);
  else if (t < 1077) dayDesk.setReport("collect", 0, t < 1071 ? 0 : 1);
  else if (t < 1105) dayDesk.setReport("stream", (t - 1077) / 28, 2);
  else dayDesk.setReport("done", 1, 2);
}

/* ================= your turn ================= */
const TRY = [["check", "Check off a to-do"], ["block", "Drag a block on the timetable"], ["report", "Generate the daily report"], ["ask", "Select a sentence in Notes and ask"], ["table", "Click a table in the ERD"], ["sync", "Sync the database"], ["connect", "Connect two steps in Diagrams"], ["search", "Press ⌘K"]];
const tried = new Set(), tryList = $("#try-list");
tryList.innerHTML = TRY.map(([k, s]) => `<li data-k="${k}"><span class="ck"><svg viewBox="0 0 12 12"><path d="M2.5 6.3l2.3 2.3 4.7-4.9"/></svg></span><span>${esc(s)}</span></li>`).join("");
const tryDesk = makeDesk($("#desk-try"), { on: (ev) => {
  if (!TRY.some(([k]) => k === ev) || tried.has(ev)) return;
  tried.add(ev);
  $(`#try-list [data-k="${ev}"]`).classList.add("done");
  $("#try-n").textContent = `${tried.size} / ${TRY.length}`;
  $("#try-bar").style.width = `${(tried.size / TRY.length) * 100}%`;
  if (tried.size === TRY.length) { $("#try-all").classList.add("on"); confetti(); }
} });
// a row of the list takes you to the right workspace and pulses the spot to touch
tryList.addEventListener("click", (e) => {
  const li = e.target.closest("li"); if (!li) return;
  const k = li.dataset.k, W = tryDesk.W;
  tryDesk.tab({ check: "todo", block: "todo", report: "todo", ask: "notes", table: "erd", sync: "erd", connect: "dgm" }[k] || tryDesk.S.tab);
  const target = { check: ".t-row:not(.done) .ck", block: ".grid", report: ".t-rep .icons", ask: ".n-body .s", table: ".tbl .th", sync: "[data-sync]", connect: ".node", search: "[data-qs]" }[k];
  setTimeout(() => { const el = $(target, W); el && el.animate([{ boxShadow: "0 0 0 0 var(--amber)" }, { boxShadow: "0 0 0 8px transparent" }], { duration: 900, iterations: 2 }); }, 120);
});
let tryInView = false;
new IntersectionObserver((es) => { tryInView = es[0].isIntersecting; }, { threshold: .35 }).observe($("#desk-try"));
addEventListener("keydown", (e) => { if (tryInView) tryDesk.key(e); });
function confetti() {
  if (reduce) return;
  const cv = $("#confetti"), x = cv.getContext("2d"), dpr = devicePixelRatio || 1;
  cv.width = innerWidth * dpr; cv.height = innerHeight * dpr; x.setTransform(dpr, 0, 0, dpr, 0, 0);
  const cols = ["#e8b45a", "#34c759", "#007aff", "#ff3b30", "#d08a2a", "#af52de"];
  const ps = Array.from({ length: 160 }, () => ({ x: innerWidth / 2, y: innerHeight * .35, vx: (Math.random() - .5) * 16, vy: -Math.random() * 14 - 4, r: Math.random() * 6 + 3, c: cols[Math.floor(Math.random() * cols.length)], a: Math.random() * 6, va: (Math.random() - .5) * .3 }));
  let f = 0;
  (function tick() {
    x.clearRect(0, 0, innerWidth, innerHeight);
    for (const p of ps) { p.vy += .35; p.vx *= .99; p.x += p.vx; p.y += p.vy; p.a += p.va; x.save(); x.translate(p.x, p.y); x.rotate(p.a); x.fillStyle = p.c; x.fillRect(-p.r / 2, -p.r / 4, p.r, p.r / 2); x.restore(); }
    if (++f < 170) requestAnimationFrame(tick); else x.clearRect(0, 0, innerWidth, innerHeight);
  })();
}

/* ================= install: the commands type themselves out ================= */
const CMDS = ["xcode-select --install", "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh", "git clone https://github.com/JHZLO/amber && cd amber", "node scripts/build-app.mjs", "ditto gpui/target/release/bundle/Amber.app /Applications/Amber.app"];
const term = $("#term");
term.innerHTML = CMDS.map(() => '<div class="row"><span class="p">❯</span><code></code><button class="copy" type="button">copy</button></div>').join("") + '<div class="row done" hidden><span class="p ok">✓</span><code>/Applications/Amber.app</code></div>';
const copyText = async (btn, text, node) => {
  try { await navigator.clipboard.writeText(text); btn.textContent = "copied"; }
  catch { const r = document.createRange(); r.selectNodeContents(node); getSelection().removeAllRanges(); getSelection().addRange(r); btn.textContent = "selected"; }
  setTimeout(() => (btn.textContent = btn.id ? "Copy all" : "copy"), 1400);
};
$$(".row:not(.done)", term).forEach((row, i) => $(".copy", row).addEventListener("click", (e) => copyText(e.currentTarget, CMDS[i], $("code", row))));
$("#copyall").addEventListener("click", (e) => copyText(e.currentTarget, CMDS.join("\n"), term));
let typed = false;
new IntersectionObserver(async (es, o) => {
  if (!es[0].isIntersecting || typed) return;
  typed = true; o.disconnect();
  const rows = $$(".row:not(.done)", term);
  for (let i = 0; i < rows.length; i++) {
    const code = $("code", rows[i]);
    if (reduce) { code.textContent = CMDS[i]; continue; }
    for (let j = 1; j <= CMDS[i].length; j += 2) { code.innerHTML = esc(CMDS[i].slice(0, j)) + '<span class="caret"></span>'; await new Promise((r) => setTimeout(r, 12)); }
    code.textContent = CMDS[i];
    await new Promise((r) => setTimeout(r, 160));
  }
  $(".row.done", term).hidden = false;
}, { threshold: .4 }).observe(term);
$$(".row:not(.done) code", term).forEach((c, i) => { if (reduce) c.textContent = CMDS[i]; });

/* ================= smooth scroll and the frame loop ================= */
let lenis = null;
try { if (window.Lenis && !reduce) lenis = new window.Lenis({ lerp: .1 }); } catch {}
$$('a[href^="#"]').forEach((a) => a.addEventListener("click", (e) => { const id = a.getAttribute("href"); const el = id.length > 1 && $(id); if (!el) return; e.preventDefault(); lenis ? lenis.scrollTo(el, { offset: -64 }) : el.scrollIntoView({ behavior: reduce ? "auto" : "smooth" }); }));
function loop(ts) { lenis && lenis.raf(ts); frameDay(); requestAnimationFrame(loop); }
requestAnimationFrame(loop);
