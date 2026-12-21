# DeckProbe browser demo

[Open the demo](https://deckflow.github.io/deckprobe/) and choose the sample
presentation. Check that the report shows four slides. To inspect your own
PDF, Office or iWork file, drop it onto the page. The [DeckProbe SDK](../packages/deckprobe-js/)
runs WebAssembly locally in the browser. Document bytes stay in the tab.

[Source and CLI](../README.md) · [npm](https://www.npmjs.com/package/deckprobe) · [Issues](https://github.com/deckflow/deckprobe/issues)

## Develop

Use Node.js 24. From the repository root run

```sh
cd demo
npm ci --ignore-scripts
npm run dev
```

Open the printed URL including `/deckprobe/`. The Vite config excludes
`deckprobe` from dependency pre-bundling so the SDK and its Worker can
locate the adjacent WebAssembly binary.

## Build and deploy

```sh
npm run build
npm test
npm run preview
```

The dev server and production build generate four synthetic documents in
`public/samples/` using [make-samples.mjs](scripts/make-samples.mjs).
The tests check the built assets and probe the generated files. Keep generated samples and
`dist/` out of Git.

The [Pages workflow](../.github/workflows/pages.yml) tests demo changes on
pull requests. On main it publishes only `demo/dist/` at the existing project
URL. You can also run it manually on main. The demo has a separate lockfile
and uses the published `deckprobe` package. Update its version and lockfile
together when adopting a newer SDK.

## What the demo exercises

| Area | Surfaced as |
|---|---|
| `probe()` | The main flow — drop a file, get schema-v2 evidence |
| Composable presets | Multi-select target chips (`@summary` + `@security` + …) |
| Individual targets | Free-text field for any target id, e.g. `powerpoint.slide_count` |
| Probe levels | `header` / `metadata` / `deep` |
| Execution paths | `createDeckProbeWorker()` vs. main-thread `probe()` |
| `planOnly` | Advanced options — preview selected paths without executing |
| `minimumConfidence` | Advanced options |
| `budget` overrides | Advanced options — physical/expanded bytes, archive entries, timeout |
| `allowPiggyback` | Advanced options |
| Evidence provenance | Every row shows `source` and `path`, not just the value |
| `diagnostics` / `unresolved_targets` | Rendered inline, so `partial` verdicts explain themselves |
| `execution.paths` | Rendered as the planner's chosen read path |
| `formats()` / `targets()` / `schema()` | "Engine capabilities" panel |

[Product requirements](docs/PRD.md) · [Design notes](docs/DESIGN.md) · [MIT license](LICENSE)
