# Changelog

All notable changes to DeckProbe are documented here.

## [Unreleased]

## [2.10.1] - 2027-01-02

### Fixed

- Loading a PDF now checks the timeout as it goes, and limits work and memory in proportion to the file size. In 2.10.0 some damaged or crafted PDFs could run far past the timeout or end the process, and with it the rest of a batch. Upgrading is recommended for anyone who probes untrusted files.
- Large PDFs with many plain objects load much faster, and automatic expansion covers them. PDFs that keep tens of thousands of objects in compressed streams take somewhat longer than in 2.10.0, because loading now stays on one thread.
- Office files open again when `[Content_Types].xml` or the package relationships carry harmless irregularities: the same extension in two cases (`jpg` and `JPG`), repeated entries, content type parameters, extension markup, a part name that is written in another case in one of these lists, or Windows separators. A conflict about the main document is still an error.
- Restricted PDFs that open without a password report metadata, forms and security fields, not only the page count.
- A page count is resolved for trees with a repeated page, an empty slot or an untyped root when the declared total agrees.
- Security fields no longer rule anything out when an object that the document refers to could not be read. They are unknown instead of `false`, and so are the object, signature and attachment counts.
- Scripts, actions and signatures are found when their type is written as a reference, and objects in compressed streams when the stream lacks its `/Type`.
- The same PDF always gives the same answer. In 2.10.0, files with several revisions in compressed streams could report metadata of an older one.
- `pdf.annotation_count` is unknown when the page tree cannot be verified.

### Changed

- One PDF reader replaces the two in 2.10.0. It is a patched copy of lopdf in `vendor/`. The `pdf.compatibility` path is gone from `execution.paths`.
- `pdf.xref_type` is unknown when the cross-reference table had to be rebuilt. `pdf.repaired` is `false` for short cross-reference lines, which are now read directly.

### Notes on 2.10.0

- Content that no driver recognizes returns `UNSUPPORTED_FORMAT` (exit 3). Versions before 2.10.0 returned `MALFORMED_INPUT` (exit 4) when the extension was a supported one.
- The default PowerPoint probe does not include `hidden_slide_count`. Request it by name or through `@all`.

## [2.10.0] - 2027-01-02

- Reuse ZIP indexes, share Word body scans, read Excel workbook properties in one pass and skip unrelated slide assets and legacy Office content.
- Validate PDF page references with both readers and derive cross-reference type from parsed structures. Skip unrelated object, form and page scans. Reuse verified access evidence for optional targets without starting an extra parser.
- Separate PDF encryption, password requirements and verified page access. Add `pdf.page_tree_readable` and a bounded `pdf.compatibility` path shared by native and WASM builds.
- Reserve the remaining bytes of a full PDF automatically on default metadata plans, up to 128 MiB and 900 ms with a shared budget. Explicit limits take precedence.

- Report recognized Office owner records as `OFFICE_LOCK_FILE` (exit 3) without exposing owner data. A `~$` prefix alone never blocks a valid document.
- Return unknown for incomplete PDF page trees. Recover inline xref subsections and large padding after the PDF end marker in safe repair mode.

- Identify PDF, OOXML, iWork and legacy Office documents from content before planning. Renamed and anonymous inputs produce extension diagnostics. Unknown bytes and ambiguous containers fail without guessing from the name.
- Use the package root relationship for the OOXML conformance signal. If the relationship is absent, report unknown.
- Make stdin, JSONL payload and SDK byte names optional. Add `--require-extension-match` and `requireExtensionMatch` for callers that need a filename check. Keep `--input-format` as a separate content assertion.
- Reuse the probe prefix, container metadata and parsed roots in the same budget. Mark legacy Office subtypes inferred from a name as low-confidence estimates.

- Added PowerPoint slide summaries, selection shortcuts, typed discovery hints and MCP selection and optional targets.
- Reused object scans for summaries and counts. Shared parsed OOXML properties now include saved editing minutes.
- Auto slide counts prefer presentation order. Hidden counts follow slide relationships and leave the default preset to avoid an implicit scan of every slide.
- Added an end-to-end benchmark and CLI regressions for malformed inputs, budgets, path reuse and incomplete selections.

## [2.9.3] - 2027-01-01

### Fixed

- The bundled agent skill runs the CLI as `npx -y deckprobe` again. Without `-y`, npx waits for a confirmation in a terminal and the agent hangs.
- The bundled skill again tells agents to stop when DeckProbe is unavailable instead of parsing the document by hand.
- The bundled skill and CLI reference say what a missing title or author looks like (`unknown`, no value) and that PDF encryption needs the `metadata` level.
- The `deckprobe` README on npm covers the Vite setup again. The Worker error message points there.
- `deckprobe install --help` and the CLI reference name the skill to select (`--skill deckprobe`), now that the repository carries two.

### Changed

- Document the `--json` flag in the CLI reference.

## [2.9.2] - 2026-12-31

### Changed

- Document local inspection, the two agent skills and directory limits for the local MCP server.
- Organize the CLI, JavaScript SDK, MCP server and browser demo in one repository. Existing `deckprobe`, `deckprobe/worker` and `deckprobe/wasm` imports still work.
- Refresh npm descriptions and point package links at their current source directories.

## [2.9.1] - 2026-12-21

### Added

- The CLI accepts an explicit `--json` flag for automation. JSON remains the default output.
- The [slide count skill](skills/deckprobe-count-slides/SKILL.md) walks agents through local inspection and verification.

### Changed

- Updated npm descriptions and installation guidance for `deckprobe` and its seven native platform packages. The CLI and WebAssembly SDK still ship together.

## [2.9.0] - 2026-12-16

### Added

- `powerpoint.slide_objects`, an explicit-only target that lists the drawing
  objects of chosen slides (`-O slides=N`, `N-M` or `all`): stable keys, group
  tree, paint order, kind, placeholder, transform in EMU with rotation and flips
  (inherited from the layout or master when a placeholder has none), group child
  coordinate spaces, and the relationship references each object uses, with
  missing and external ones flagged. Only the presentation part and the selected
  slides are read; media stays compressed. An optional capped text preview is
  available with `-O text_preview_chars`. Presets never include it
  ([#16](https://github.com/deckflow/deckprobe/issues/16),
  [#17](https://github.com/deckflow/deckprobe/issues/17)).
- `powerpoint.slide_motion`, an explicit-only target that reports what the
  selected slides store about motion: the transition (effect, speed, duration,
  advance settings, with omitted values kept distinct from explicit `false` or
  `0`), every timing node in XML order with its preset, sequence context and
  stored delays and durations, animation targets and trigger sources as
  separate references keyed like `powerpoint.slide_objects`, paragraph and
  other sub-targets, dangling references, and the build list. A `static` flag
  marks a fully read slide without motion
  ([#18](https://github.com/deckflow/deckprobe/issues/18)).
- `word.drawing_objects` and `excel.drawing_objects`, explicit-only targets
  that list where DrawingML pictures, shapes, charts and groups are placed:
  Word drawings in the body by default and in headers and footers with
  `-O stories=...`, inline or floating with their declared position; Excel
  anchors on the sheets chosen with `-O sheet=...`, with cell markers, offsets
  and extents as stored. Placements are keyed by part and ordinal, shared
  assets appear as the same referenced part, and legacy VML is reported as a
  coverage limitation. Excel reads only the chosen sheets' relationships and
  drawing parts, never cell XML
  ([#19](https://github.com/deckflow/deckprobe/issues/19)).
- `INCOMPLETE_INVENTORY` diagnostic when a limit or the budget cuts an inventory
  short; the value says which slides and why.
- Drivers can declare explicit-only targets that presets skip.
- SDK types `SlideObjectsValue`, `SlideMotionValue`, `WordDrawingObjectsValue`
  and `ExcelDrawingObjectsValue`, and their value schemas under `$defs` in
  `deckprobe schema`.

## [2.8.0] - 2026-12-16

### Changed

- The npm package is now [`deckprobe`](https://www.npmjs.com/package/deckprobe),
  the short name, replacing `@deckflow/deckprobe`. It still ships both the
  `deckprobe` command and the Node and browser SDK; the command, exports,
  subpaths (`/worker`, `/wasm`), types, and report schema are unchanged. The
  native binaries keep their `@deckflow/deckprobe-<platform>` package names.
- `@deckflow/deckprobe` is no longer published. For clean installs, migrate old lockfile entries to `deckprobe` and import from `"deckprobe"`.

### Fixed

- `powerpoint.slide_count` from `ppt/presentation.xml` no longer counts the slide
  references in PowerPoint 2010 section lists, which doubled the count of every
  sectioned deck ([#15](https://github.com/deckflow/deckprobe/issues/15)).

## [2.7.0] - 2026-09-22

### Added

- JSONL error envelopes now echo the input record's original `path` and optional
  caller-provided `id` for reliable batch attribution.
- Word deep probes can estimate missing word and character statistics from
  `word/document.xml` when those targets explicitly accept medium confidence.

### Changed

- Keep the npm package lightweight by omitting source maps and TypeScript source
  files from published tarballs, with a packaging regression check.
- Report absent optional Word saved statistics as resolved `null` values with a
  `MISSING_OPTIONAL_STATISTIC` diagnostic; page counts remain unestimated.

## [2.6.0] - 2026-09-09

### Added

- Node `probeFile(path, options, runtime)` with a 2500 ms default host deadline,
  same-version native selection, WASM Worker fallback, cancellation, bounded input/output,
  concurrency limits and independent host metrics. Existing two-argument calls are unchanged.
- CLI `--max-input-bytes` for paths, stdin and JSONL sources.
- Exact `powerpoint.smartart_data_part_count` inventory using existing Content Types/ZIP indexes.
- Native/WASM parity, input cap, cancellation/deadline and semantic SmartArt regression checks.

## [2.5.0] - 2026-09-03

### Added

- Export a `ValuesReport` TypeScript type for consumers of CLI `--view values`
  output.

### Changed

- Change the project license from MIT to Apache-2.0. Previously published
  releases remain available under the license included with those releases.
- Include `LICENSE` and copyright `NOTICE` files in the npm packages, native
  release archives, and installable agent skill.

### Fixed

- Align TypeScript source-kind types and the report JSON Schema with the
  runtime output, including compact CLI reports.
- Verify published npm artifacts without false missing-file errors from
  shell pipeline handling.

### Security

- Update the transitive development dependency `fast-uri` from 3.1.5 to 3.1.7
  to address URI normalization advisories reported by the release audit.

## [2.4.0] - 2026-08-19

### Added

- DeckProbe ships an Agent Skill at `skills/deckprobe/`, teaching coding agents
  the target vocabulary, the report contract, and exit-status handling, with
  progressive-disclosure references for targets, recipes, output, and limits.
- New `deckprobe install` subcommand writes support files into conventional local
  directories and reports one JSON receipt. `--skills` (the default artifact set)
  installs the agent skill for `--agent`-selected agents or an explicit `--dir`;
  `--man` and `--completions` install the generated manual pages and shell
  completion source. Every artifact shares the same idempotent
  created/updated/unchanged policy, `--force` gate, and `--dry-run`.
- `.claude-plugin/` manifests publish the repository as a single-plugin Claude
  Code marketplace, so `/plugin marketplace add deckflow/deckprobe` works
  alongside `npx skills add deckflow/deckprobe`. All three install routes deliver
  identical bytes, verified by a contract test.

### Changed

- The subcommand section of `deckprobe --help` is now headed `Commands` rather
  than `Discovery commands`, because `install` is not a discovery command.

## [2.3.1] - 2026-08-11

### Fixed

- Publish a complete `@deckflow/deckprobe` tarball containing the compiled
  `dist/` JavaScript and `wasm/` runtime artifacts. The release gate now rejects
  an npm package when any required build artifact is absent.

## [2.3.0] - 2026-08-06

### Added

- Node.js is a first-class target for `@deckflow/deckprobe`: the `node` export
  condition loads WASM from disk, `probe()` initializes lazily without a custom
  fetch, and `probeFile(path)` returns reports whose `source_kind` matches the
  native CLI for the same file.
- The npm package ships the native `deckprobe` CLI on PATH via per-platform
  optional dependencies. Release CI repackages the same cargo-dist archives that
  GitHub Releases serve, so `npx @deckflow/deckprobe` and the shell installers
  hand out byte-identical binaries.

### Fixed

- Browser and native WASM paths now report identical `confidence_score` values
  for the same probe.
- The browser SDK exposes a stable WASM entry and guards initialization so
  bundlers and Workers resolve the module reliably.
- Release CI coverage for the `--artifacts` platform-package packaging path
  (archive discovery, tar/zip extraction, and generated manifests).

## [2.2.1] - 2026-08-04

### Fixed

- Include WASM artifacts in the published `@deckflow/deckprobe` package. `wasm-pack`
  emits `wasm/.gitignore` with `*`, which caused `npm pack` to drop the entire
  `wasm/` directory; the build now removes that file before packing.

## [2.2.0] - 2026-08-03

### Added

- Reproducible Chromium smoke coverage for all browser input forms, Worker
  concurrency/lifecycle, structured errors, discovery, and schema validation.
- npm package build, browser-test, dry-pack, promotion, and trusted-publishing
  release gates.
- Modern iWork producer build, language/locale, external-or-missing-data,
  Data/ byte/type inventory, preview-dimension, and full-IWA integrity targets.
- Target discovery now reports per-format applicability and supported probe
  levels; the TypeScript SDK exposes these fields through `TargetSpecReport`.

### Changed

- Worker probes now move `Blob`/`File` reads into the Worker and preserve
  JavaScript error classes across the Worker boundary.
- Invalid WASM options reject with `TypeError`, while failed WASM
  initialization can be retried.

### Fixed

- Reject probes immediately after a Worker is failed or terminated instead of
  leaving their promises pending forever.
- Accept source-independent `source_kind` values in the schema-v2 contract.
- Include the browser SDK source in the isolated release promotion allowlist.
- Preserve `BUDGET_EXCEEDED` when ZIP parsers wrap bounded-reader failures as a
  generic I/O error.
- Filter scenario selectors through each driver's executable paths so iWork
  `@summary`, `@security`, `@quality`, and `@all` do not request phantom common
  targets.
- Read iWork producer builds from `BuildVersionHistory.plist` instead of
  presenting `fileFormatVersion` as the application version.

## [2.0.0] - 2026-08-03

### Added

- Source-independent `deckprobe-engine` crate for driver dispatch, target
  expansion, planning, execution, discovery, error mapping, and schema-v2 report
  assembly.
- Re-openable `ProbeSource`/`ProbeReader`, in-memory sources, serializable
  `ProbeOptions`, budget overrides, and browser-compatible timeout accounting.
- Raw stdin probing with `--stdin-name` and JSONL multi-input processing for
  local paths or named base64 byte payloads.
- `deckprobe-wasm` browser binding accepting logical filename, `Uint8Array`, and
  JavaScript options.
- Independently publishable `@deckflow/deckprobe` TypeScript package with
  `File`, `Blob`, `ArrayBuffer`, `Uint8Array`, discovery, and transferable Web
  Worker APIs.

### Changed

- Format crates now consume only budgeted source readers and no longer open
  concrete files.
- The native CLI is a thin path/stdin/JSONL adapter over the shared engine and
  no longer depends directly on any format crate.
- The Rust workspace version moves to 2.0 because the library-facing crate
  boundaries and source API are new, while the CLI report schema remains v2.

### Compatibility

- Existing 1.1 CLI flags, selectors, stable target IDs, full/values reports,
  errors, and discovery contracts remain supported.
- Browser and native adapters return the same schema-v2 reports from the same
  engine.

## [1.1.0] - 2026-08-02

### Added

- Additive CLI aliases for probe level, confidence, driver options, pretty
  output, strict mode, and plan-only mode, including compact level/confidence
  values and repeatable target selection.
- Unambiguous short target names plus `@summary`, `@security`, `@structure`,
  `@assets`, and `@quality` selector presets.
- Compact `--view values` output, positional target discovery, machine-readable
  target schemas/aliases/cost classes/selector expansions, bundled schema
  discovery, and generated shell completions.
- Per-target confidence overrides and zero-additional-path optional target
  piggybacking with explicit report attribution.
- PDF security, form, annotation, attachment, and XMP targets; OOXML security
  inventory and Word/Excel/PowerPoint asset-part summary targets; iWork preview
  count and readable-package password signal.
- A 1.1 target-shape benchmark and deterministic iWork I/O-cost contracts.

### Changed

- Modern iWork dispatch now transfers its live validated ZIP session to the
  selected driver, avoiding a second central-directory scan.
- Target discovery retains the compatibility `value_type` while adding a JSON
  Schema fragment suitable for generated callers.

### Compatibility

- Existing long options, stable target IDs, schema-v2 full reports, and driver
  default target sets remain supported. New report fields are omitted when
  unused.

## [1.0.0-beta.1] - 2026-08-02

### Added

- Modern Apple Keynote (`.key`), Numbers (`.numbers`), and Pages (`.pages`) drivers.
- Shared bounded iWork ZIP, binary/XML plist, IWA framing, raw Snappy block, and Protobuf wire decoder.
- Keynote slide/master/table component inventory, Numbers ordered sheet names/count, and Pages table component inventory.
- Three local iWork fixtures and synthetic release-gate coverage while retaining the 100-case release contract.

### Changed

- Project lifecycle moves from MVP to the 1.0 beta series.
- Header budgets now accommodate realistic modern iWork central directories and bounded `Document.iwa` validation.
- Format discovery, CLI help, architecture documentation, and fixture policy include Apple iWork.

### Unsupported

- Legacy XML iWork packages (`index.apxl` or `index.xml`) are recognized and return `UNSUPPORTED_FORMAT`; they are not parsed or silently treated as malformed modern IWA.

## [0.2.0] - 2026-08-02

### Added

- Agent-friendly schema-v2 JSON envelopes for successful, partial, and failed commands, with stable error codes and tool versioning.
- Deterministic default reports; optional wall-clock telemetry via `--telemetry`.
- Bounded safe PDF xref normalization and reconstruction, exposed through `pdf.repair_xref` and `pdf.repaired`.
- Legacy DOC/XLS/PPT CFB validation, SummaryInformation metadata, macro inventory, and core format statistics using the same targets as OOXML.
- Tracked JSON Schema and clean-tree integration coverage for deterministic output, routing, budgets, confidence, and structured errors.

### Changed

- Filename extensions now select the driver path; container signatures and internal Office types are validated and mismatches fail explicitly.
- OOXML identity detection now runs inside physical-byte, archive-entry, expanded-byte, and timeout budgets.
- OOXML entry inventory no longer opens every ZIP member, substantially reducing random reads.
- `--minimum-confidence` is enforced against returned evidence as well as planned paths.
- Minimum supported Rust version is now 1.88.

## [0.1.0] - 2026-08-02

### Added

- Target-driven Rust CLI and JSON report schema MVP.
- Shared Source, Budget, Evidence, Path, and Planner contracts.
- PDF, Word, Excel, PowerPoint, and legacy Office format drivers.
- Shared budgeted OOXML ZIP/OPC/XML paths.
- Format-specific targets, options, and confidence-aware path selection.
- Local fixture integrity checks and CLI route regression tests.
