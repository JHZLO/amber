// ERD 탭의 화면 = resin 플레이그라운드 그 자체(한 장짜리 페이지) → gpui/vendor/resin-playground/index.html.
// npm 패키지(@jhzlo/resin)에는 플레이그라운드가 없어서 resin 저장소의 같은 판 태그에서 굽는다.
//   node scripts/build-erd-web.mjs [resin 저장소 경로]   (기본 ../resin, RESIN_DIR 로도 준다)
// resin 저장소는 package.json 에 고정한 @jhzlo/resin 판의 태그(vX.Y.Z)에 있어야 한다 — 다르면 멈춘다.
// Amber 쪽 연결(원문 넣기, 테마, 메모리 저장소, 전체 화면, 내려받기)은 gpui/web/erd/embed.js 가 맡는다. 플레이그라운드는 고치지 않는다.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";

const dir = resolve(process.argv[2] ?? process.env.RESIN_DIR ?? "../resin");
const want = JSON.parse(readFileSync("package.json", "utf8")).dependencies["@jhzlo/resin"].replace(/^[\^~]/, "");
const have = JSON.parse(readFileSync(`${dir}/package.json`, "utf8")).version;
if (have !== want) throw new Error(`resin at ${dir} is ${have}, package.json pins ${want}: check out v${want} there first`);
const tags = execFileSync("git", ["-C", dir, "tag", "--points-at", "HEAD"], { encoding: "utf8" }).split("\n");
if (!tags.includes(`v${want}`)) throw new Error(`resin at ${dir} is not at tag v${want}`);
execFileSync("pnpm", ["build:site"], { cwd: dir, stdio: "inherit" });
const out = "gpui/vendor/resin-playground";
mkdirSync(out, { recursive: true });
copyFileSync(`${dir}/site/playground/index.html`, `${out}/index.html`);
console.log(`resin v${want} playground → ${out}/index.html`);
