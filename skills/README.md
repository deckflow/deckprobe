# DeckProbe skills

| Task | Skill | Output |
| --- | --- | --- |
| Inspect a document or inventory a batch | [deckprobe](deckprobe/SKILL.md) | Format-specific JSON with confidence and evidence |
| Check a slide count before another operation | [deckprobe-count-slides](deckprobe-count-slides/SKILL.md) | A verified count or a reason the count is unresolved |

## Install and run

Install the [CLI](https://github.com/deckflow/deckprobe#quickstart) separately. With Node.js 20+ and npm, run the following in a project that permits package installation.

```sh
npm install -g deckprobe
deckprobe --version
npx skills add deckflow/deckprobe --list
npx skills add deckflow/deckprobe --skill deckprobe-count-slides
```

Use `--skill deckprobe` for the general skill, or copy the selected directory into your host's skills folder. The built-in `deckprobe install --skills` command installs the bundled general skill. Only the initial download needs network access. Probing reads local files and returns JSON on stdout.

For MCP clients, use [the local `@deckprobe/mcp` server](https://github.com/deckflow/deckprobe/tree/main/packages/mcp#install). Restrict accessible paths with `DECKPROBE_MCP_ROOTS`. Check available targets before interpreting a missing field. [Report an issue](https://github.com/deckflow/deckprobe/issues)
