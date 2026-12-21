import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createRequire } from "node:module";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { tmpdir } from "node:os";
import { fileURLToPath, pathToFileURL } from "node:url";

const cli = fileURLToPath(new URL("../", import.meta.url));
const sdk = resolve(cli, "../sdk/js");
const npm = process.platform === "win32" ? "npm.cmd" : "npm";
const pdf = Buffer.from("%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n");
for (const [dir, name] of [[sdk, "@deckprobe/sdk"], [cli, "deckprobe"]]) {
  const cwd = mkdtempSync(join(tmpdir(), "deckprobe-consumer-"));
  try {
    const [packed] = JSON.parse(execFileSync(npm,
      ["pack", "--json", "--ignore-scripts", "--pack-destination", cwd], { cwd: dir }));
    assert.equal(packed.name, name);
    writeFileSync(join(cwd, "package.json"), '{"private":true}');
    execFileSync(npm, ["install", "--prefix", cwd, "--offline", "--ignore-scripts",
      "--no-fund", "--no-audit", "--omit=optional", join(cwd, packed.filename)], { cwd });
    const require = createRequire(join(cwd, "index.js"));
    const manifest = require(name + "/package.json");
    assert.equal(Boolean(manifest.bin), name === "deckprobe");
    assert.deepEqual(readFileSync(join(cwd, "node_modules", name, "README.md")), readFileSync(join(dir, "README.md")));
    assert.ok(WebAssembly.validate(readFileSync(require.resolve(name + "/wasm"))));
    const api = await import(pathToFileURL(require.resolve(name)));
    assert.equal(await api.version(), manifest.version);
    const worker = await import(pathToFileURL(resolve(cwd, "node_modules", name, manifest.exports["./worker"].import)));
    assert.equal(typeof worker.createDeckProbeWorker, "function");
    const report = await api.probe(pdf, { name: "one.pdf", targets: ["pdf.page_count"] });
    assert.equal(report.results?.["pdf.page_count"]?.value, 1, JSON.stringify(report));
    console.log(name, packed.version, "installed with matching guide, Node API, WASM and Worker");
  } finally {
    rmSync(cwd, { recursive: true, force: true });
  }
}
