import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { initDeckProbe, probe, version } from "deckprobe";

const html = readFileSync("dist/index.html", "utf8");
const assets = readdirSync("dist/assets");
const bundle = (pattern) => {
  const matches = assets.filter((file) => pattern.test(file));
  assert.equal(matches.length, 1, String(pattern));
  return matches[0];
};
const main = bundle(/^index-.*\.js$/);
const style = bundle(/^index-.*\.css$/);
const worker = bundle(/^worker-runtime-.*\.js$/);
const wasm = bundle(/\.wasm$/);
const url = (name) => "/deckprobe/assets/" + name;

assert.ok(html.includes(url(main)) && html.includes(url(style)), "Pages base path");
const mainCode = readFileSync("dist/assets/" + main, "utf8");
const workerCode = readFileSync("dist/assets/" + worker, "utf8");
assert.ok(mainCode.includes(url(worker)), "Worker URL");
assert.ok(mainCode.includes(url(wasm)) && workerCode.includes(url(wasm)), "WASM URLs");

// Exercise the actual binary and synthetic documents destined for Pages.
await initDeckProbe(readFileSync("dist/assets/" + wasm));
const manifest = JSON.parse(readFileSync("package.json", "utf8"));
assert.equal(await version(), manifest.dependencies.deckprobe);
for (const [ext, target, expected] of [
  ["pptx", "powerpoint.slide_count", 4],
  ["pdf", "pdf.page_count", 2],
  ["docx", "word.page_count", 2],
  ["xlsx", "excel.sheet_count", 2],
]) {
  const name = "deckprobe-sample." + ext;
  const file = new File([readFileSync("dist/samples/" + name)], name);
  const report = await probe(file, { targets: [target], level: "metadata" });
  assert.equal(report.status, "ok", name);
  assert.equal(report.results[target].value, expected, target);
  console.log(name, target, expected);
}
