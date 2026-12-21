import "./check-version.mjs";
import { cpSync, mkdirSync, rmSync } from "node:fs";

// Preserve the original deckprobe, deckprobe/worker and deckprobe/wasm
// exports until consumers have migrated. Keep a single TypeScript source.
for (const name of ["dist", "wasm"]) {
  const dest = new URL("../" + name + "/", import.meta.url);
  const from = new URL("../../sdk/js/" + name + "/", import.meta.url);
  rmSync(dest, { recursive: true, force: true });
  mkdirSync(dest, { recursive: true });
  cpSync(from, dest, { recursive: true });
}
