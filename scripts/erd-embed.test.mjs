import { readFileSync } from "node:fs";
import { JSDOM } from "jsdom";
import { describe, expect, it } from "vitest";

const source = readFileSync(new URL("../gpui/web/erd/embed.js", import.meta.url), "utf8");

function board() {
  const dom = new JSDOM(
    '<div id="viewport" aria-busy="false"></div><div hidden id="palette"><input id="palette-input"><div id="palette-list"><div class="pal-row"><span class="pal-name">users</span></div></div></div>',
    { runScripts: "outside-only", url: "https://example.invalid/" },
  );
  const w = dom.window;
  const doc = w.document;
  Object.assign(w, { TextEncoder, Blob, Response, CompressionStream, DecompressionStream });
  w.__amberSeed = { title: "A", code: "A" };
  w.eval(source);
  doc.dispatchEvent(new w.Event("DOMContentLoaded"));
  const viewport = doc.getElementById("viewport");
  const row = doc.querySelector(".pal-row");
  const opened = [];
  let schema = "A";
  row.addEventListener("click", () => opened.push([schema, doc.getElementById("palette-input").value]));
  const busy = (on) => viewport.setAttribute("aria-busy", String(on));
  function adopt(name) {
    schema = name;
    busy(true);
    w.localStorage.setItem(
      "resin.documents.v1",
      JSON.stringify({ active: name, documents: [{ id: name, state: { code: name } }] }),
    );
  }
  return { w, opened, busy, adopt, amber: w.amber };
}

describe("Amber가 Resin에 표 열기를 보낼 때", () => {
  it("이전 스키마의 동명 표를 건너뛰고 새 원문 배치가 끝나면 한 번만 연다", async () => {
    const { w, opened, busy, adopt, amber } = board();
    try {
      const changed = new Promise((resolve) => w.addEventListener("hashchange", resolve, { once: true }));
      amber.load("B", "B");
      amber.reveal("users");
      await changed;
      busy(false);
      await Promise.resolve();
      expect(opened).toEqual([]);
      adopt("B");
      await Promise.resolve();
      expect(opened).toEqual([]);
      busy(false);
      await Promise.resolve();
      busy(false);
      await Promise.resolve();
      expect(opened).toEqual([["B", "users"]]);
    } finally {
      w.close();
    }
  });

  it("같은 스키마의 동기화가 끝나도 배치 중이던 표 선택을 유지한다", async () => {
    const { w, opened, busy, adopt, amber } = board();
    try {
      busy(true);
      amber.reveal("users");
      const changed = new Promise((resolve) => w.addEventListener("hashchange", resolve, { once: true }));
      amber.load("A2", "A");
      await changed;
      adopt("A2");
      busy(false);
      await Promise.resolve();
      expect(opened).toEqual([["A2", "users"]]);
    } finally {
      w.close();
    }
  });

  it("새 스키마를 선택하거나 표 열기를 취소하면 지난 선택은 버린다", async () => {
    const { w, opened, busy, adopt, amber } = board();
    try {
      busy(true);
      amber.reveal("users");
      amber.cancelReveal();
      busy(false);
      await Promise.resolve();
      expect(opened).toEqual([]);
      amber.load("B", "B");
      amber.reveal("users");
      const changed = new Promise((resolve) => w.addEventListener("hashchange", resolve, { once: true }));
      amber.cancelReveal();
      amber.load("C", "C");
      amber.reveal("users");
      adopt("B");
      busy(false);
      await Promise.resolve();
      expect(opened).toEqual([]);
      await changed;
      adopt("C");
      busy(false);
      await Promise.resolve();
      expect(opened).toEqual([["C", "users"]]);
    } finally {
      w.close();
    }
  });
});
