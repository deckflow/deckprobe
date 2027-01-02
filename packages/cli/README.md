# DeckProbe CLI

DeckProbe is [DeckFlow](https://deckflow.com)'s open-source document inspector. It does for PDF, Microsoft Office and Apple iWork files what FFprobe does for media. Ask for a page count, slide count, title or encryption flag and get JSON without uploading the file.

No account, service or license key is required. Use Node.js 20 or later with optional dependencies enabled.

[Repository](https://github.com/deckflow/deckprobe) · [Task skills](https://github.com/deckflow/deckprobe/tree/main/skills) · [Browser demo](https://deckflow.github.io/deckprobe/) · [MCP server](https://github.com/deckflow/deckprobe/tree/main/packages/mcp#install) · [Issues](https://github.com/deckflow/deckprobe/issues)

## Command line

Try a PDF or presentation in your current directory. The first run may download the command and its platform binary. Document inspection runs locally.

```sh
npx deckprobe -t page_count report.pdf
npx deckprobe -t slide_count deck.pptx
```

For repeated use, install once and discover the supported targets:

```sh
npm install -g deckprobe
deckprobe targets pptx
deckprobe -t slide_count deck.pptx
```

DeckProbe selects the driver from the contents. Probe anonymous bytes with
`deckprobe -t page_count - < report.pdf`. For renamed files, check `driver.profile`
and `diagnostics`. Use `-f pptx` to require a profile or `--require-extension-match`
to require a compatible filename.

Read `results["powerpoint.slide_count"].value` when the target status is `resolved`. Check the exit code and target status for partial results. A missing value is unknown.

This is the same native binary the standalone installers ship, so every flag,
help page, JSON report, and exit code matches the
[CLI reference](https://github.com/deckflow/deckprobe/blob/main/docs/CLI-REFERENCE.md)
exactly. The binary arrives through a per-platform optional dependency for the
targets DeckProbe releases: macOS arm64/x64, Linux arm64/x64 (glibc and musl),
and Windows x64.

If installation skipped optional dependencies, `deckprobe` reports which
platform package is missing. Install it directly, or build from source with
`cargo install --git https://github.com/deckflow/deckprobe --locked deckprobe`.

## Local agents

To teach an agent the CLI workflow, [choose a skill](https://github.com/deckflow/deckprobe/tree/main/skills) or preview the bundled skill with `deckprobe install --skills --dry-run --pretty`. For an MCP client, use the [stdio server](https://www.npmjs.com/package/@deckprobe/mcp) and set `DECKPROBE_MCP_ROOTS` to an approved directory **before** connecting. The server can otherwise read any file accessible to its process.

## JavaScript compatibility

Existing imports from `deckprobe`, `deckprobe/worker` and `deckprobe/wasm` continue to work. These entry points now share the [JavaScript SDK source](https://github.com/deckflow/deckprobe/tree/main/packages/sdk/js). Use the [Node API guide](https://github.com/deckflow/deckprobe/tree/main/packages/sdk/js#node-api) for examples. The public install remains `npm install deckprobe`.

```js
import { probeFile } from "deckprobe";
const report = await probeFile("deck.pptx", { targets: ["powerpoint.slide_count"] });
if (report.status === "error") throw new Error(report.error.message);
const slides = report.results["powerpoint.slide_count"];
if (slides?.status === "resolved") console.log(slides.value);
else console.error("Slide count unavailable", slides?.status);
```

### Vite

The Vite dev server needs `deckprobe` left out of dependency pre-bundling. Otherwise it cannot find the WebAssembly file and the Worker fails to load. Production builds are not affected.

```ts
// vite.config.ts
import { defineConfig } from "vite";

export default defineConfig({
  optimizeDeps: { exclude: ["deckprobe"] },
});
```

See the [bundler notes](https://github.com/deckflow/deckprobe/tree/main/packages/sdk/js#bundlers) for error messages, other bundlers, CDN and CSP setups.

## License

Licensed under the [Apache License 2.0](https://github.com/deckflow/deckprobe/blob/main/LICENSE). See [NOTICE](https://github.com/deckflow/deckprobe/blob/main/NOTICE) for
copyright attribution. Third-party components retain their own licenses.
