// ERD 탭의 웹 화면(gpui/web/erd/page.js)을 resin 뷰어, elkjs 와 함께 한 벌로 묶는다 → gpui/vendor/resin-viewer.
// resin 을 올리면 package.json 판을 바꾸고 이것을 다시 돌린다: node scripts/build-erd-web.mjs
import { build } from "vite";
import { readFileSync } from "node:fs";

const out = "gpui/vendor/resin-viewer";
await build({
  configFile: false,
  logLevel: "warn",
  publicDir: false,
  build: {
    outDir: out,
    emptyOutDir: true,
    target: "safari16",
    cssCodeSplit: false,
    lib: { entry: "gpui/web/erd/page.js", formats: ["iife"], name: "amberErd", fileName: () => "erd.js", cssFileName: "erd" },
  },
});
const v = JSON.parse(readFileSync("node_modules/@jhzlo/resin/package.json", "utf8")).version;
console.log(`resin ${v} → ${out}/erd.js, erd.css`);
