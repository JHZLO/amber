// ERD 탭 — resin 플레이그라운드(gpui/vendor/resin-playground/index.html)를 고치지 않고 Amber 안에 띄우는 다리.
// erd_web.rs 가 플레이그라운드의 <head> 맨 앞에 window.__amberSeed 와 이 스크립트를 넣는다. 플레이그라운드보다 먼저 돈다.
// - 저장소는 메모리에만: localStorage 를 바꿔 끼우고 IndexedDB 를 막는다(resin 랜딩의 데모와 같은 수). 처음 문서, 테마,
//   접힌 편집기는 이 저장소에 미리 넣어 둔다
// - 새 원문(동기화)은 플레이그라운드가 원래 읽는 #erd: 공유 링크로 넣는다 — 지금 보기 설정(컬럼, 감사 표, 선)은 그대로
// - 전체 화면 단추는 Amber 의 판 전체 화면으로, 내려받기는 Amber 가 받아 ~/Downloads 에 쓴다
// Rust → 웹: amber.load(source, title), amber.theme(dark), amber.fullscreen(on), amber.reveal(table), amber.find(), amber.escape()
// 웹 → Rust(window.webkit.messageHandlers.amber): ready, focus, cursor, fullscreen, download
(function () {
  "use strict";
  var seed = window.__amberSeed || { code: "", title: "Schema", dark: false };
  var post = function (m) {
    try { window.webkit.messageHandlers.amber.postMessage(JSON.stringify(m)); } catch (e) { /* 브라우저에서 열었다 */ }
  };

  // ---- 메모리 저장소 ----
  var mem = {};
  var store = {
    getItem: function (k) { return Object.prototype.hasOwnProperty.call(mem, k) ? mem[k] : null; },
    setItem: function (k, v) { mem[k] = String(v); },
    removeItem: function (k) { delete mem[k]; },
    clear: function () { mem = {}; },
    key: function (i) { return Object.keys(mem)[i] || null; },
    get length() { return Object.keys(mem).length; },
  };
  try { Object.defineProperty(window, "localStorage", { value: store, configurable: true }); } catch (e) {}
  try { Object.defineProperty(window, "indexedDB", { value: { open: function () { throw new Error("no storage in Amber"); } }, configurable: true }); } catch (e) {}
  var initial = { code: seed.code, columns: "all", audit: "collapse", edges: "angular", layout: "down", hide: ["indexes"], related: null, base: null };
  store.setItem("resin.documents.v1", JSON.stringify({
    version: 1, active: "amber",
    documents: [{ id: "amber", title: seed.title, updated: 0, state: initial, revisions: [], views: [], imported: null }],
  }));
  store.setItem("resin.theme", seed.dark ? "dark" : "light");
  store.setItem("resin.editor", "hidden");
  // 별 개수는 묻지 않는다(단추는 숨긴다) — 한 시간 동안 새로 묻지 않게 0 을 넣어 둔다
  store.setItem("resin.stars", JSON.stringify({ n: 0, at: Date.now() }));

  // 주소는 바뀌지 않는다. 플레이그라운드가 쓰려던 공유 링크만 기억한다 — 다음 원문을 넣을 때 지금 보기 설정을 이어받는다
  var lastHash = "";
  var remember = function (url) {
    var s = String(url == null ? "" : url);
    var i = s.indexOf("#erd:");
    if (i >= 0) lastHash = s.slice(i);
  };
  history.replaceState = function (_s, _t, url) { remember(url); };
  history.pushState = function (_s, _t, url) { remember(url); };

  // ---- 공유 링크(playground/share.ts 와 같은 꼴: deflate-raw + base64url) ----
  var PREFIX = "#erd:";
  function encode(state) {
    var bytes = new TextEncoder().encode(JSON.stringify(state));
    var stream = new Blob([bytes]).stream().pipeThrough(new CompressionStream("deflate-raw"));
    return new Response(stream).arrayBuffer().then(function (buf) {
      var bin = "";
      var u = new Uint8Array(buf);
      for (var i = 0; i < u.length; i++) bin += String.fromCharCode(u[i]);
      return PREFIX + btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
    });
  }
  function decode(hash) {
    if (!hash.startsWith(PREFIX)) return Promise.resolve(null);
    try {
      var b64 = hash.slice(PREFIX.length).replace(/-/g, "+").replace(/_/g, "/");
      var bin = atob(b64 + "=".repeat((4 - (b64.length % 4)) % 4));
      var bytes = Uint8Array.from(bin, function (c) { return c.charCodeAt(0); });
      var stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream("deflate-raw"));
      return new Response(stream).text().then(JSON.parse, function () { return null; });
    } catch (e) {
      return Promise.resolve(null);
    }
  }

  // ---- 전체 화면: resin 의 단추 그대로, 덮는 것은 Amber 의 판 ----
  var full = false;
  try {
    Object.defineProperty(Document.prototype, "fullscreenElement", { get: function () { return full ? document.documentElement : null; }, configurable: true });
  } catch (e) {}
  var askFull = function () { post({ kind: "fullscreen" }); return Promise.resolve(); };
  Element.prototype.requestFullscreen = askFull;
  Document.prototype.exitFullscreen = askFull;

  // ---- 내려받기: 웹뷰는 파일을 받지 않는다 — 내용을 Amber 에 넘긴다 ----
  var fileName = function (t) { return (String(t).replace(/[^a-zA-Z0-9._-]+/g, "-").replace(/^[-.]+/, "") || "schema").replace(/\.erd$/, ""); };
  var fileTitle = fileName(seed.title);
  var click = HTMLAnchorElement.prototype.click;
  HTMLAnchorElement.prototype.click = function () {
    if (this.download && this.href.startsWith("blob:")) {
      // 동기화로 새 원문을 받으면 플레이그라운드는 문서를 "Shared schema" 로 새로 만든다 — 파일 이름은 스키마 이름으로
      var name = this.download.replace(/^Shared-schema(?=\.)/, fileTitle);
      fetch(this.href).then(function (r) { return r.arrayBuffer(); }).then(function (buf) {
        var bin = "";
        var u = new Uint8Array(buf);
        for (var i = 0; i < u.length; i += 0x8000) bin += String.fromCharCode.apply(null, u.subarray(i, i + 0x8000));
        post({ kind: "download", name: name, data: btoa(bin) });
      });
      return;
    }
    return click.call(this);
  };
  // 그 밖의 링크는 이 판을 떠나게 하지 않는다
  document.addEventListener("click", function (e) {
    var a = e.target instanceof Element ? e.target.closest("a[href]") : null;
    if (a && !a.download) e.preventDefault();
  }, true);

  // ---- Amber 안에서 뜻이 없는 것만 숨긴다: 홈 링크, 문서 고르기, 테마(Amber 를 따른다), 문서, GitHub ----
  // 이 스타일은 플레이그라운드의 <style> 보다 앞에 들어가 같은 선택자면 진다 — 덮어써야 하는 값은 !important
  // 표, 서비스 정보창: 머리의 이름은 본문 큰 제목과 겹쳐 뺀다. 단추마다 margin-left: auto 라 가운데 단추가 빈 칸 한가운데 떠
  // 있었다 — 단추는 닫기 옆에 모은다
  // 작업 공간(Import, Explore, Compare): 본문이 flex: 1(기준 0)이라 WebKit 은 높이가 정해지지 않은 대화 상자를 본문 0 으로
  // 접는다(Chromium 은 내용으로 잰다). 정보창이 쓰는 것처럼 내용 높이에서 줄어들게 한다
  var style = document.createElement("style");
  style.textContent = ".bar { padding: 8px 8px 0 !important; } .corner-left > .corner:first-child, .corner-right > .corner:first-child, #share { display: none !important; } @media (min-width: 701px) { .pane-source { top: 14px !important; } } .inspector:not(.is-sql) .ins-bar { justify-content: flex-end; position: relative; z-index: 1; margin-bottom: -16px !important; } .inspector:not(.is-sql) .ins-bar :is(.ins-label, .ins-title) { display: none !important; } .inspector:not(.is-sql) .ins-bar .btn { margin-left: 0 !important; } .workspace .workspace-body { flex: 0 1 auto; }";
  document.head.appendChild(style);

  var byId = function (id) { return document.getElementById(id); };
  function setTheme(dark) {
    var want = dark ? "dark" : "light";
    store.setItem("resin.theme", want);
    var b = byId("theme");
    for (var i = 0; b && i < 3 && b.dataset.mode !== want; i++) b.click();
  }
  var paletteOpen = function () { var p = byId("palette"); return p && !p.hidden; };
  // Esc 로 닫을 것이 열려 있나(정보창, 컬럼 카드, 찾기, 대화 상자, 하나만 보기)
  function openNow() {
    var pop = byId("pop"), ins = byId("inspector");
    return Boolean((pop && !pop.hidden) || (ins && !ins.hidden) || paletteOpen() || document.querySelector("dialog[open]") || byId("related-pill") && !byId("related-pill").hidden);
  }
  var key = function (k, meta) {
    document.dispatchEvent(new KeyboardEvent("keydown", { key: k, metaKey: Boolean(meta), bubbles: true, cancelable: true }));
  };

  var current = seed.code;
  var loading = false;
  var pendingTable = null;
  var queue = Promise.resolve();

  // 같은 이름의 표가 이전 그림에도 있을 수 있다. 원문 채택과 배치 완료를 둘 다 확인한다.
  function revealWhenReady() {
    var viewport = byId("viewport");
    if (!viewport || viewport.getAttribute("aria-busy") !== "false" || viewport.classList.contains("is-stale")) return;
    if (loading) {
      var workspace = JSON.parse(store.getItem("resin.documents.v1"));
      var doc = workspace && workspace.documents.find(function (d) { return d.id === workspace.active; });
      if (!doc || doc.state.code !== current) return;
      loading = false;
    }
    if (pendingTable === null) return;
    var table = pendingTable;
    pendingTable = null;
    var input = byId("palette-input");
    if (!input) return;
    if (!paletteOpen()) key("k", true);
    input.value = table;
    input.dispatchEvent(new Event("input"));
    var rows = document.querySelectorAll("#palette-list .pal-row");
    for (var i = 0; i < rows.length; i++) {
      var n = rows[i].querySelector(".pal-name");
      if (n && n.textContent === table) { rows[i].click(); return; }
    }
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  }

  window.amber = {
    load: function (source, title) {
      if (title) fileTitle = fileName(title);
      pendingTable = null;
      if (source === current) return;
      current = source;
      loading = true;
      queue = queue.then(function () {
        return decode(lastHash).then(function (prev) {
          var next = Object.assign({}, initial, prev || {}, { code: source, related: null, service: null, base: null, view: {}, reading: false });
          return encode(next);
        }).then(function (hash) {
          if (source !== current) return;
          lastHash = hash;
          location.hash = hash;
          revealWhenReady();
        });
      }).catch(function () {
        if (source === current) { current = null; pendingTable = null; }
      });
    },
    theme: setTheme,
    fullscreen: function (on) {
      full = Boolean(on);
      document.dispatchEvent(new Event("fullscreenchange"));
    },
    cancelReveal: function () { pendingTable = null; },
    reveal: function (table) {
      pendingTable = table;
      revealWhenReady();
    },
    find: function () { key("k", true); },
    // 맨 위의 대화 상자(Explore 등)는 합성 Esc 로 닫히지 않는다 — 직접 닫는다
    escape: function () {
      var dlg = document.querySelectorAll("dialog[open]");
      if (dlg.length) dlg[dlg.length - 1].close(); else key("Escape");
    },
  };

  // 안쪽이 다 닫힌 뒤의 Esc 는 Amber 의 전체 화면을 닫는다(진짜 전체 화면에서 Esc 가 하는 일)
  document.addEventListener("keydown", function (e) {
    if (e.key === "Escape" && full && !openNow()) post({ kind: "fullscreen" });
  }, true);
  // 커서는 GPUI 가 창 전체에 덮어쓴다 — 웹 아래의 커서를 알려 GPUI 가 같은 모양을 쓰게
  var cursorNow = "";
  document.addEventListener("mousemove", function (e) {
    var c = e.target instanceof Element ? getComputedStyle(e.target).cursor : "auto";
    if (c !== cursorNow) { cursorNow = c; post({ kind: "cursor", cursor: c }); }
  }, true);
  // 웹뷰를 눌렀다 — Amber 의 입력칸이 쥔 포커스를 놓게
  window.addEventListener("focus", function () { post({ kind: "focus" }); });
  window.addEventListener("pointerdown", function () { post({ kind: "focus" }); }, true);
  document.addEventListener("DOMContentLoaded", function () {
    setTheme(seed.dark);
    var viewport = byId("viewport");
    if (viewport) new MutationObserver(revealWhenReady).observe(viewport, {
      attributes: true, attributeFilter: ["aria-busy"],
    });
  });
  window.addEventListener("load", function () { post({ kind: "ready" }); });
})();
