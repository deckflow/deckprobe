# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The server version is independent of the DeckProbe engine version; the engine
range this release was built against is recorded under each entry.

## [Unreleased]

## [0.1.3] - 2026-12-21

### Changed

- Document how to restrict file access and discover the four local MCP tools.
- Check the registry response before publishing and exercise the subprocess
  deadline without depending on how fast a sample document is processed.

The server still uses `deckprobe` 2.8.0. The four tool names, arguments and result formats are unchanged.

## [0.1.2] - 2026-12-16

### Changed

- The package is now published as `@deckprobe/mcp`, replacing
  `@deckflow/deckprobe-mcp`. Run it with `npx -y @deckprobe/mcp`; the command
  (`deckprobe-mcp`), the tools and the MCP Registry name
  (`io.github.deckflow/deckprobe`) are unchanged.
- The engine dependency moves from `@deckflow/deckprobe` ^2.4.0 to `deckprobe`
  2.8.0, the engine's new npm name, pinned exactly. `@deckflow/deckprobe` is no
  longer published after 2.7.0. Tools, arguments, and results are unchanged.

### Fixed

- Through the engine update, `slide_count` with the `presentation-xml` path no
  longer counts the slide references in PowerPoint section lists, which doubled
  the count for sectioned decks
  ([deckflow/deckprobe#15](https://github.com/deckflow/deckprobe/issues/15)).

Engine: `deckprobe` 2.8.0.

## [0.1.1] - 2026-08-22

### Added

- `mcpName` in the published manifest. The MCP Registry reads it from the npm
  package to verify that whoever publishes the listing owns the package, so
  0.1.0 could be installed but not listed.

### Fixed

- Shortened the `server.json` description to the 100 characters the registry
  schema allows.

Engine: `@deckflow/deckprobe` ^2.4.0.

## [0.1.0] - 2026-08-22

First release.

### Added

- `probe` — inspect one local PDF, Microsoft Office, or Apple iWork document,
  with the CLI's full target vocabulary: presets and short or canonical names,
  probe level, minimum and per-target confidence, the compact values view, and
  budget overrides.
- `probe_batch` — inspect many documents through one persistent `--jsonl`
  engine process; results in input order, per-file failures confined to their
  own entry.
- `list_formats` and `list_targets` — discovery straight from the engine, so a
  target name never has to be guessed. `list_targets` returns a compact
  catalogue by default and the complete report with `detail: "full"`.
- `deckprobe://schema` resource carrying the report JSON Schema bundled with
  the running engine.
- Server `instructions` teaching the report contract at `initialize`, so a
  client learns it without installing the DeckProbe agent skill.
- Engine resolution across `DECKPROBE_MCP_BIN`, the bundled platform binary,
  `PATH`, and a WebAssembly fallback for platforms with no prebuilt binary.
- Guardrails: a hard per-call deadline, a concurrency cap, a batch-size cap,
  and an optional symlink-resolved read allow-list
  (`DECKPROBE_MCP_ROOTS`).

Engine: `@deckflow/deckprobe` ^2.4.0.

[Unreleased]: https://github.com/deckflow/deckprobe-mcp-server/compare/v0.1.3...HEAD
[0.1.3]: https://github.com/deckflow/deckprobe-mcp-server/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/deckflow/deckprobe-mcp-server/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/deckflow/deckprobe-mcp-server/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/deckflow/deckprobe-mcp-server/releases/tag/v0.1.0
