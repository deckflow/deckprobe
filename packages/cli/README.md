# DeckProbe CLI

Read document counts, metadata and security indicators as JSON without uploading or rendering the file. The command uses the native engine. Use Node.js 20 or newer with optional dependencies enabled.

[Repository](https://github.com/deckflow/deckprobe) · [Task skills](https://github.com/deckflow/deckprobe/tree/main/skills) · [Browser demo](https://deckflow.github.io/deckprobe/) · [MCP server](https://github.com/deckflow/deckprobe/tree/main/packages/mcp#install) · [Issues](https://github.com/deckflow/deckprobe/issues)

## Command line

Installing the package puts `deckprobe` on `PATH`, or run it without installing:

```sh
npx -y deckprobe --help
npx -y deckprobe -t slide_count deck.pptx
```

The CLI returns JSON by default. For a resolved count, read `results["powerpoint.slide_count"].value`. Check the process exit code and each target status before continuing. Missing information is not a zero count.

This is the same native binary the standalone installers ship, so every flag,
help page, JSON report, and exit code matches the
[CLI reference](https://github.com/deckflow/deckprobe/blob/main/docs/CLI-REFERENCE.md)
exactly. The binary arrives through a per-platform optional dependency for the
targets DeckProbe releases: macOS arm64/x64, Linux arm64/x64 (glibc and musl),
and Windows x64.

If installation skipped optional dependencies, `deckprobe` reports which
platform package is missing. Install it directly, or build from source with
`cargo install --git https://github.com/deckflow/deckprobe --locked deckprobe`.

## JavaScript compatibility

Existing imports from `deckprobe`, `deckprobe/worker` and `deckprobe/wasm` continue to work. These entry points now share the [JavaScript SDK source](https://github.com/deckflow/deckprobe/tree/main/packages/sdk/js). Use the [Node API guide](https://github.com/deckflow/deckprobe/tree/main/packages/sdk/js#node-api) for examples. The public install remains `npm install deckprobe`.

```js
import { probeFile } from "deckprobe";
const report = await probeFile("deck.pptx", { targets: ["powerpoint.slide_count"] });
if (report.status === "error") throw new Error(report.error.message);
console.log(report.results["powerpoint.slide_count"].value);
```

## License

Licensed under the [Apache License 2.0](LICENSE). See [NOTICE](NOTICE) for
copyright attribution. Third-party components retain their own licenses.
