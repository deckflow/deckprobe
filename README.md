<div align="center">

# DeckProbe

**Open-source document inspection by [DeckFlow](https://deckflow.com).**

Count pages, slides or sheets and check file metadata locally. No account, license key or upload required.

[![CI](https://github.com/deckflow/deckprobe/actions/workflows/ci.yml/badge.svg)](https://github.com/deckflow/deckprobe/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-2f80ed.svg)](LICENSE)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange.svg)](https://www.rust-lang.org/)

[Quickstart](#quickstart) · [CLI reference](docs/CLI-REFERENCE.md) · [Skills](skills/README.md) · [Local MCP](#mcp-server) · [Browser demo](https://deckflow.github.io/deckprobe/) · [Releases](https://github.com/deckflow/deckprobe/releases)

</div>

DeckProbe does for documents what `ffprobe` does for audio and video. Give it a PDF, Microsoft Office or Apple iWork file and ask a specific question. The result is JSON with the value, confidence, evidence and cost of reading it. You can use DeckProbe on its own, in CI or in an agent workflow.

With Node.js 20 or later, try a PDF you can read:

```sh
npx deckprobe -t page_count report.pdf
```

The first run may download the package and its native dependency. Inspection runs on your machine. Check `results["pdf.page_count"].status` before using `value`. A missing count is unknown. The [CLI reference](docs/CLI-REFERENCE.md) explains partial results and exit codes.

## Where DeckProbe fits

[DeckFlow](https://deckflow.com) uses DeckProbe for documents and FFprobe for media. Both help decide what to do before more expensive work starts. DeckProbe runs independently of DeckFlow and FFprobe. Its open-source engine needs no paid plan or hosted service.

| Task | Start here |
| --- | --- |
| Count slides or check a file for encryption or macro indicators | [DeckProbe CLI](#quickstart) · [npm](https://www.npmjs.com/package/deckprobe) |
| Give an agent local inspection instructions | [Skills](skills/README.md) · [local stdio MCP](packages/mcp/README.md#install) |
| Inspect documents in a Node.js app or browser | [JavaScript and WebAssembly](#npm-package) · [try the demo](https://deckflow.github.io/deckprobe/) |
| Inspect audio or video streams | [FFprobe](https://ffmpeg.org/ffprobe.html) |
| Extract text or generate page images | [DeckOps](https://github.com/deckflow/deckops) for cloud processing or [DeckRender](https://github.com/deckflow/deckrender) for rendering with a supported local engine |

DeckProbe reports facts. It never submits a file to another service, renders pages or starts OCR. A macro indicator alone cannot determine whether a file is safe.

## Why DeckProbe

| Need | What DeckProbe does |
|---|---|
| Fast, focused inspection | Runs only the paths needed for targets such as page count or slide count. |
| Agent-friendly automation | Emits deterministic schema-v2 JSON for success, partial results, and errors, with stable codes and target-level evidence. |
| Predictable work | Enforces physical-read, decompression, archive-entry, and wall-clock budgets. |
| Broad PDF compatibility | Uses normal parsing first, then bounded safe xref normalization/reconstruction for common damaged-but-readable PDFs. |
| Modern and Legacy Office | Reads OOXML plus `.doc`, `.xls`, and `.ppt` metadata and core statistics through the same target vocabulary. |
| Modern Apple iWork | Validates and inspects `.key`, `.numbers`, and `.pages` ZIP/IWA packages through bounded Snappy and Protobuf paths. |
| Format safety | Identifies the document from its contents and flags missing or conflicting filename extensions. |

The native CLI needs no Python, JVM, Microsoft Office installation, or external
PDF library at runtime. The browser SDK runs the same engine locally through
WebAssembly and does not upload document bytes.

## Quickstart

Use Node.js 20 or newer to install [deckprobe](https://www.npmjs.com/package/deckprobe). The first command downloads the CLI. Inspection reads your local file without uploading it.

```sh
npm install -g deckprobe
deckprobe --version
deckprobe --help
deckprobe targets pptx
deckprobe -t slide_count ./deck.pptx
```

Replace `./deck.pptx` with your file. JSON is the default. Read `results["powerpoint.slide_count"].value` only when that target is resolved. For a missing file, check the path and the nonzero exit status. See [the task guide](skills/deckprobe-count-slides/SKILL.md) for partial results.

### Ask about a presentation

```sh
deckprobe -t author -o modified_at deck.pptx
deckprobe --slides 3 --strict --view values deck.pptx
deckprobe --slides 3 -t slide_objects -o slide_summary,slide_count deck.pptx
```

The first command shares a metadata read. The second counts pictures, charts, tables and other objects on slide 3. The third lists objects and reuses that scan for both counts. Check `status`, `complete` and `selection.unavailable` before using a count. See [slide summaries](docs/CLI-REFERENCE.md#powerpoint-slide-summaries) for scope and limits.

### Install from source

Requires [Rust 1.88 or newer](https://www.rust-lang.org/tools/install) and Git.
This builds the CLI on the user's machine and installs it in the Cargo user
directory, so it normally does not require administrator privileges:

```sh
cargo install --git https://github.com/deckflow/deckprobe --locked deckprobe
```

### Install a prebuilt release

The installers choose the matching CPU and platform archive and install into
the Cargo user directory. Installing there does not require administrator
privileges. Use an elevated shell only when deliberately installing into a
system directory.

#### macOS (Apple Silicon or Intel)

```sh
curl --proto '=https' --tlsv1.2 -LsSf \
  https://github.com/deckflow/deckprobe/releases/latest/download/deckprobe-installer.sh | sh
```

#### Linux (x86-64 or ARM64; GNU or musl)

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/deckflow/deckprobe/releases/latest/download/deckprobe-installer.sh | sh
```

#### Windows (x86-64, MSVC)

```powershell
powershell -ExecutionPolicy ByPass -c "irm https://github.com/deckflow/deckprobe/releases/latest/download/deckprobe-installer.ps1 | iex"
```

If the PowerShell installer updates the user `Path`, restart the shell before
running `deckprobe`.

Every release contains platform archives, per-archive SHA-256 files, a
consolidated checksum file, and GitHub build-provenance attestations. The shell
installer verifies its embedded checksum when `sha256sum` is available. For a
manual verification, download the matching archive and checksum from the same
GitHub Release and use `shasum -a 256` on macOS, `sha256sum` on Linux, or
`Get-FileHash -Algorithm SHA256` on Windows.

The checksum protects against accidental corruption and the provenance
attestation records how the artifact was built. They are not the same as an OS
code signature: this project does not currently publish macOS Developer ID
notarization or Windows Authenticode signatures. macOS Gatekeeper or Windows
SmartScreen may therefore ask for an explicit confirmation for a downloaded
binary. A source-built binary is also not project-signed, but a locally built
executable normally does not carry the quarantine marker attached to browser
downloads.

The one-line installer commands are a convenience for trusted environments.
For a controlled or offline installation, download the installer and archive
from the GitHub Release, inspect them locally, verify the checksum and (where
required) the build-provenance attestation, then run the installer.

At runtime DeckProbe does not need root or administrator access. It needs
execute permission on the binary and read permission on the document being
inspected; output is written to standard output. Hardened environments can
still impose additional `noexec`, SELinux/AppArmor, or enterprise execution
policies.

See the [installation guide](docs/INSTALLATION.md) for custom install locations, upgrades, and uninstallation.

Verify the installation and probe a file:

```sh
deckprobe --version
deckprobe --pretty report.pdf
```

The default `metadata` probe returns common metadata plus useful format-specific facts. For a focused query, name one or more targets:

```sh
deckprobe --pretty \
  -t format,slide_count \
  deck.pptx
```

Target options are repeatable and unambiguous short names are resolved after
format detection:

```sh
deckprobe -l m -t title -t slide_count -p deck.pptx
deckprobe -t @summary,@security --view values deck.pptx
```

Optional zero-additional-path values and per-target confidence are explicit:

```sh
deckprobe -t slide_count -o orientation,aspect_ratio \
  -C slide_count=x deck.pptx
```

Probe stdin directly. Supply an optional display name with `-n` when you want
to check a filename against the detected format.

```sh
deckprobe -t page_count - < report.pdf
deckprobe -n incoming.docx -t format_profile,extension_matches - < deck.pptx
```

Process paths or base64 payloads as JSONL. Each non-empty input line produces
a compact schema-v2 result.

```sh
printf '%s\n' \
  '{"id":"report","path":"report.pdf"}' \
  '{"id":"deck","path":"deck.pptx"}' | deckprobe --jsonl -t @summary
```

When a valid JSONL record fails, the error envelope echoes its optional `id`
and original `path` under `input`.

## Use from a coding agent

DeckProbe ships an [Agent Skill](https://agentskills.io) that teaches an agent the
target vocabulary, the report contract, and the exit-status handling, so it stops
guessing flags and stops falling back to unzipping documents by hand.

If you already have the CLI, install the skill for whichever agents this project
uses:

```sh
deckprobe install --skills                     # every agent present in this project
deckprobe install --skills --agent claude -g   # ~/.claude/skills/deckprobe/
deckprobe install --skills --dry-run --pretty  # preview first
```

Preview both [repository skills](skills/README.md) and select the one you need. The general skill covers document inspection. The second focuses on slide counts.

```sh
npx skills add deckflow/deckprobe --list
npx skills add deckflow/deckprobe --skill deckprobe
```

Claude Code users can instead take it as a plugin:

```
/plugin marketplace add deckflow/deckprobe
/plugin install deckprobe@deckflow
```

The CLI embeds the [general skill](skills/deckprobe/). The [slide-count skill](skills/deckprobe-count-slides/) is available from the repository.
The plugin and skills CLI install instructions. Provide the command on PATH or allow an npm download. See
[Installing agent assets](docs/CLI-REFERENCE.md#installing-agent-assets) for the
agent/directory table and the overwrite policy.

## MCP server

Use [`@deckprobe/mcp`](packages/mcp/README.md#install) to inspect local files
through stdio from an MCP client. It requires Node.js 20 or newer. The first
npm download needs a network connection. Documents stay on the local machine.

For clients that read `mcpServers`, replace the example directory with the
absolute path to a folder the agent may read. Without `DECKPROBE_MCP_ROOTS`,
the server can read any file accessible to its process.

```json
{
  "mcpServers": {
    "deckprobe": {
      "command": "npx",
      "args": ["-y", "@deckprobe/mcp"],
      "env": { "DECKPROBE_MCP_ROOTS": "/absolute/path/to/project" }
    }
  }
}
```

For Claude Code on macOS or Linux, create an empty folder and put only approved sample files in it before connecting. See [configuration](packages/mcp/README.md#configuration) for more options.

```sh
mkdir -p inspection
claude mcp add --env DECKPROBE_MCP_ROOTS="$PWD/inspection" --transport stdio deckprobe -- npx -y @deckprobe/mcp
```

Check `tools/list` for `probe`, `probe_batch`, `list_formats` and `list_targets`.
Call `list_targets` with `{"format":"pptx"}` before inspecting a presentation.
The server pins its own engine and ships independently of the CLI. Its MCP
Registry identifier is `io.github.deckflow/deckprobe`. Agents with shell access
can also use the [CLI skill](skills/deckprobe/SKILL.md).

## npm package

The published [`deckprobe`](https://www.npmjs.com/package/deckprobe) package provides the native CLI and backwards-compatible JavaScript imports. Existing projects can keep `deckprobe`, `deckprobe/worker` and `deckprobe/wasm`.

| Integration | Source | Package |
| --- | --- | --- |
| Native command and compatibility exports | [CLI](packages/cli/) | `deckprobe` |
| Node.js, browser, Worker and WASM | [JavaScript SDK](packages/sdk/js/) | `deckprobe` and its subpaths |
| Local MCP server | [MCP](packages/mcp/) | `@deckprobe/mcp` |

The examples below use the published compatibility entry points. The [SDK guide](packages/sdk/js/README.md) also covers local builds. Rust bindings live in [crates/deckprobe-wasm](crates/deckprobe-wasm/).

### Install from npm

```sh
npx -y deckprobe --help                      # run the command without installing
npm install -g deckprobe                     # or put it on PATH
npm install deckprobe                        # or add the SDK (and command) to a project
```

The command is the same native binary the standalone installers ship,
delivered through a per-platform optional dependency, so every flag, help page,
report, and exit code is identical:

```sh
deckprobe -t slide_count deck.pptx
```

Under Node the package also exposes `probeFile()`, which reads a file and
returns the same report the CLI writes for it. Note that it holds the whole
file in memory, while the CLI reads only the paths a probe needs — prefer the
command, or `--jsonl` for batches, on large inputs.

```ts
import { probeFile } from "deckprobe";

const report = await probeFile("deck.pptx", { targets: ["@summary"] });
```

### Migrating from `@deckflow/deckprobe`

Use `deckprobe` for new installs. The old scoped package is unavailable on public npm. Update the dependency and regenerate the affected lockfile entries.

| Before | After |
|---|---|
| `npx @deckflow/deckprobe …`, `npm install -g @deckflow/deckprobe` | `npx -y deckprobe …`, `npm install -g deckprobe` |
| `import … from "@deckflow/deckprobe"` | `import … from "deckprobe"` |
| `@deckflow/deckprobe/worker`, `@deckflow/deckprobe/wasm` | `deckprobe/worker`, `deckprobe/wasm` |

The command, the API, the report schema, and the subpath exports are
unchanged. Uninstall a global `@deckflow/deckprobe` first so only one
`deckprobe` is on `PATH`.

### Browser SDK

In the browser it accepts `File`, `Blob`, `ArrayBuffer`, and `Uint8Array`
inputs; document bytes do not leave the browser.

| Need | Import | Use it when |
|---|---|---|
| Main-thread probe and discovery | `deckprobe` | A small, interaction-adjacent probe can use the UI thread. |
| Off-main-thread probe | `deckprobe/worker` | A user-provided or deep probe must not block rendering. |
| TypeScript types | `deckprobe` | Type `ProbeResult`, `ProbeCallOptions`, or the discovery responses. |

`probe()` initializes WASM lazily. Call `initDeckProbe()` during application
startup or idle time when the first user interaction should use the warm path.

```ts
import { initDeckProbe, probe } from "deckprobe";

await initDeckProbe();

const report = await probe(file, {
  targets: ["@summary", "@security"],
  level: "metadata",
});
```

| Input | Filename handling |
|---|---|
| `File` | Uses `File.name` automatically. |
| `Blob`, `ArrayBuffer`, `Uint8Array` | Optional `name` enables a filename check. Omit it to probe anonymous bytes. |

For example, probe fetched bytes with an explicit logical filename:

```ts
const bytes = await fetch("/documents/quarterly-deck").then((response) =>
  response.arrayBuffer(),
);
const report = await probe(bytes, {
  name: "quarterly-deck.pptx",
  targets: ["powerpoint.slide_count"],
});
```

Use the Worker entry point for user-provided files, deep probes, or any flow
where parsing must not block the UI thread. Reuse one worker for a batch and
terminate it when the owning screen or job ends:

```ts
import { createDeckProbeWorker } from "deckprobe/worker";

const worker = createDeckProbeWorker();
try {
  const report = await worker.probe(file, {
    targets: ["@summary"],
    level: "deep",
  });
} finally {
  worker.terminate();
}
```

The Worker entry is a module worker resolved relative to the installed package;
verify that the application's bundler preserves module-worker URLs. Calling
`terminate()` cancels pending probes, so create a new worker for a later batch.
`formats()`, `targets(format)`, `schema()`, and `version()` are available from
the main entry point for discovery and integration tooling. See the
[package guide](packages/sdk/js/README.md) for the complete API.

### Bundler setup

The package resolves its WebAssembly binary relative to its own JavaScript
wrapper, so a bundler that relocates the wrapper without the binary breaks
initialization. **Vite's dev server does this in every version** and reports
either `HTTP status code is not ok` or `expected magic word 00 61 73 6d`,
while `vite build` works — exclude the package from dependency
pre-bundling:

```ts
// vite.config.ts
export default defineConfig({
  optimizeDeps: { exclude: ["deckprobe"] },
});
```

Main-thread-only applications can instead pass the binary URL to
`initDeckProbe()` via the `deckprobe/wasm` export. See the package
guide's [bundler notes](packages/sdk/js/README.md#bundlers) for both
fixes, the per-version error messages, and the CDN, sub-path, and CSP cases.

## Execution modes

DeckProbe deliberately exposes different execution modes instead of treating
every workload as a new process. Choose the mode that matches the lifetime of
your application:

| Mode | Best for | Lifecycle and trade-off |
|---|---|---|
| Native CLI, single-shot | Shell commands, CI steps, one-off automation | Starts a new process per input; simplest invocation and full end-to-end CLI cost. |
| Native CLI, persistent JSONL | Servers, queues, and high-volume local batches | One `deckprobe --jsonl` process stays alive and processes one JSON record per line; avoids startup cost while keeping every document probe independent. |
| Browser SDK, main thread | Short, interaction-adjacent browser checks | Lowest browser transport overhead, but a deep probe can occupy the UI thread. |
| Browser SDK, module Worker | Upload screens, large files, and deep browser inspection | Keeps the UI responsive; includes byte-copy, message, and response-transfer cost. |

The browser paths run the same planner and bounded engine work as native
execution. In practical terms: use JSONL when a native service processes a
queue; use the main-thread SDK only when the expected probe is small enough to
fit the UI budget; and use the Worker SDK as the default for user files and
deep analysis.

## Common recipes

Probe only low-cost identity targets:

```sh
deckprobe -l h -t @header suspicious.docx
```

Require an exact slide count. The planner selects `presentation.xml` instead of the cheaper saved statistic:

```sh
deckprobe -c x \
  -t slide_count \
  deck.pptx
```

List what is on chosen slides, how it animates, or where drawings sit in Word
and Excel files. These inventories are explicit-only and never part of a
preset:

```sh
deckprobe -t slide_objects -O slides=2 --view values --pretty deck.pptx
deckprobe -t slide_motion -O slides=all deck.pptx
deckprobe -t drawing_objects -O stories=all report.docx
deckprobe -t drawing_objects -O sheet=Sales book.xlsx
```

Preview the selected paths without executing non-header probes:

```sh
deckprobe -P -t @default deck.pptx
```

Bound work on an untrusted archive and fail if a requested target cannot be resolved:

```sh
deckprobe -s \
  -b 8388608 \
  -x 16777216 \
  -e 5000 \
  -T 1000 \
  -t format,has_macros \
  upload.docm
```

Discover capabilities from the CLI itself:

```sh
deckprobe --pretty formats
deckprobe --pretty targets --format pdf
deckprobe --pretty targets --format docx
deckprobe --pretty targets --format xlsx
deckprobe --pretty targets --format pptx
deckprobe --pretty targets --format key
deckprobe --pretty targets --format numbers
deckprobe --pretty targets --format pages
```

Target presets are composable:

| Preset | Meaning |
|---|---|
| `@header` | Low-cost identity targets. |
| `@default` | Driver defaults for the selected probe level. |
| `@summary` | Identity, common metadata, and primary structure. |
| `@security` | Encryption, macros, signatures, external relationships, and active content. |
| `@structure` | Format-owned counts, names, dimensions, and structure. |
| `@assets` | Images, media, previews, fonts, and embedded-object summaries. |
| `@quality` | Integrity, repair, extension, and conformance signals. |
| `@format` | Format-owned targets available at the selected level. |
| `@all` | Every target available at the selected level. |

The summary preset excludes statistics that currently require a full-file
path; request those explicitly or through `@structure`.

## Supported formats

| Driver | Profiles | Current inspection depth |
|---|---|---|
| PDF | `.pdf` | Header and Info metadata, page/object counts, xref type, signatures, links, attachments, JavaScript, forms, annotations, and XMP presence. |
| Word | `.docx`, `.docm`, `.dotx`, `.dotm` | OPC metadata, saved statistics, opt-in medium-confidence deep text estimates, exact paragraph/table structure, security signals, comments, and image assets. |
| Excel | `.xlsx`, `.xlsm`, `.xltx`, `.xltm`, `.xlsb` | OPC metadata, worksheets/names/visibility, shared strings, tables, charts, pivots, security signals, and image assets; XLSB identity only. |
| PowerPoint | `.pptx`, `.pptm`, `.ppsx`, `.ppsm`, `.potx`, `.potm` | OPC metadata, slides/hidden slides, masters/layouts/notes, slide size, security signals, charts, comments, images, and media. |
| Legacy Office | `.doc`, `.dot`, `.xls`, `.xlt`, `.ppt`, `.pps`, `.pot` | Validated CFB main streams, SummaryInformation metadata, macros, embedded-object signals, and core Word/Excel/PowerPoint statistics. |
| Keynote | `.key` | Modern IWA identity/integrity plus slide canvas, orientation, hidden/notes/build/transition slide counts, and referenced table models. |
| Numbers | `.numbers` | Modern IWA identity/integrity, exact ordered sheets, referenced table dimensions, hidden/filtered dimensions, and persisted formula definitions. |
| Pages | `.pages` | Modern IWA identity/integrity, sections, page geometry, change tracking, body-text structural counts, cached pagination, and referenced table models. |

The shared deep IWA path also exposes total archive-object counts, raw numeric
message-type counts, and stable semantic object-class counts. Apple iWork support
covers modern ZIP/IWA packages. Legacy XML packages with `index.apxl` or
`index.xml` return `UNSUPPORTED_FORMAT`.

### Can I trust the extension?

DeckProbe reads the file signature first. For shared containers it checks the
Office main part and its content type, the iWork root objects, or the root
streams of a compound file. A missing or misleading name still works.

```sh
deckprobe -t format_profile,extension,extension_matches --view values upload
deckprobe --require-extension-match -t format_profile report.pdf
```

For a PPTX named `report.docx`, `driver.profile` is `pptx` and
`document.extension_matches` is `false`. Diagnostics distinguish
`EXTENSION_MISMATCH` from `EXTENSION_MISSING`. Use `-f pptx` to require the
detected profile or `--require-extension-match` to require a compatible name.
Both checks run after identification. Unresolved conflicts between document
roots fail even when a filename suggests a winner. See the
[identification rules](docs/CLI-REFERENCE.md#input-interpretation-and-format-options).

## How probing works

```text
requested targets + confidence + budget
                  │
       signature + container evidence
                  │
       profile + filename diagnostics
                  │
       lowest-cost valid probe plan
          ┌───────┼────────┬───────────┬────────────┐
         PDF     Word     Excel    PowerPoint    Apple iWork
                   \        |        /             │
                    shared OOXML paths       ZIP/IWA/Snappy/Proto
                  │
       values + evidence + actual cost
```

Each driver owns its targets, format options, candidate paths, and parsing logic. Word, Excel, and PowerPoint share bounded ZIP/OPC/XML paths. Keynote, Numbers, and Pages share a bounded ZIP/plist/Snappy/IWA/Protobuf layer while retaining separate profile validation and targets.

### JSON contract

Schema version 2 uses one JSON envelope on standard output. Top-level `status` is `ok`, `partial`, or `error`; errors include a stable code, message, and exit code. The tracked [JSON Schema](docs/deckprobe-report.schema.json) is suitable for generated clients and Agent tool contracts. Every requested target has an explicit status such as `resolved`, `estimated`, `planned`, `unknown`, `unsupported`, `budget_exceeded`, or `failed`. Resolved evidence includes:

- `value` and its target-defined type;
- `confidence` and numeric `confidence_score`;
- the executed `path` and evidence `source`;
- deterministic physical-byte, expanded-byte, and random-read counters for the whole probe.

`confidence` records how strong the evidence for a value is — `exact` when it was read from the
authoritative structure, `high` when it came from a statistic the authoring application saved,
`medium` when it was inferred from a proxy. The paired `confidence_score` is a **fixed constant per
label** (`0.4`, `0.7`, `0.95`, `1.0`), not a calibrated probability: `0.95` does not mean the value
is right 95% of the time. Likewise `partial` only means some requested target was unresolved — the
other results are still valid, and it is not a verdict on the document's health. See
[Reading confidence and partial results](docs/CLI-REFERENCE.md#reading-confidence-and-partial-results).

Wall-clock `elapsed_ms` is omitted by default so identical inputs and options produce byte-identical JSON. Add `--telemetry` when timing is needed.

Use `--strict` when unresolved targets should make the command exit non-zero.
Use `--view values` when a compact target-to-value map is preferable to the
complete evidence envelope. `deckprobe schema` prints the exact bundled
contract, and `deckprobe completion SHELL` generates completions from the live
command model.

## CLI reference

Start with the built-in help or the complete [CLI reference](docs/CLI-REFERENCE.md):

```sh
deckprobe --help
deckprobe targets --help
```

To generate the man page from the same CLI definition:

```sh
deckprobe generate man > deckprobe.1
man ./deckprobe.1
```

## Current limitations

DeckProbe intentionally does not render files, run OCR, execute macros,
follow external links, or send documents to a remote service.

- PDF metadata currently reads the Info dictionary; XMP merging is not implemented.
- PDF metadata/deep paths use a bounded full in-memory parser after the header path; safe xref recovery does not attempt damaged encrypted PDFs.
- Legacy Office focuses on metadata and core counts rather than complete fidelity for every historical binary record variant.
- `.xlsb` deep workbook parsing is not implemented.
- Legacy XML iWork documents are recognized and rejected; only modern IWA packages are supported.
- Pages exposes persisted page geometry, body-text structure, and cached pagination; rendered text-layout reconstruction is not implemented.
- Network-backed range sources, persistent cache, and plugin loading are not implemented,
  and are **not planned** for now. Both remote reads and a persistent cache would add
  protocol, authentication, invalidation, privacy, and failure-handling surface, and no
  measured workload has yet shown that fetching or rereading remote documents is a
  material cost next to the local-file and byte-input paths. A proposal would need a
  representative corpus with sizes, repeat-probe frequency, bytes transferred, and
  latency before the work is scheduled.

## Repository layout

| Directory | What lives here |
| --- | --- |
| [crates/](crates/) | Rust engine, format readers, native command and WebAssembly bindings |
| [packages/cli/](packages/cli/) | npm command, native platform selection and compatible JavaScript exports |
| [packages/sdk/js/](packages/sdk/js/) | Node.js, browser and Web Worker source, types and tests |
| [packages/mcp/](packages/mcp/) | Local MCP server, server manifest, integration tests and configuration |
| [skills/](skills/) | Task instructions for agents |
| [demo/](demo/) | Browser example with synthetic samples |
| [docs/](docs/) | Installation and command reference |

## Development

```sh
cargo build -p deckprobe
cargo test --workspace
cargo check -p deckprobe-wasm --target wasm32-unknown-unknown
cargo build --locked --release -p deckprobe   # the npm launcher tests wrap this binary
(cd packages/sdk/js && npm ci && npm run build && npx playwright install chromium && npm run test:public)
(cd packages/cli && npm ci && npm run stage:compat && npm run test:public)
```

Every release is validated by the maintainers' quality gate—format and lint
checks, workspace tests, the Browser SDK contract tests, and a
correctness-and-performance comparison against the previous release—before it
is published to this repository.

Contributions are welcome—read [CONTRIBUTING.md](CONTRIBUTING.md). Treat every input document as untrusted and report vulnerabilities privately as described in [SECURITY.md](SECURITY.md).

## License

DeckProbe is available under the [Apache License 2.0](LICENSE).
The MCP server in `packages/mcp/` retains its [MIT license](packages/mcp/LICENSE).
See [NOTICE](NOTICE) for copyright attribution. Third-party components retain
their own licenses.
