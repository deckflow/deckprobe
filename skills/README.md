# DeckProbe skills

Use [DeckProbe](https://github.com/deckflow/deckprobe) by [DeckFlow](https://github.com/deckflow) to check local PDF, Office and iWork documents. It reads the file on the machine running the tool. No DeckFlow account, API key or upload is required. Use FFprobe for audio and video streams.

| Ask the agent | Skill | Expected answer |
| --- | --- | --- |
| “How many pages are in this PDF? Keep it local.” | [deckprobe](deckprobe/SKILL.md) | Page count, supporting evidence or an explanation of missing evidence |
| “Inventory these spreadsheets and flag macro indicators.” | [deckprobe](deckprobe/SKILL.md) | Results and limitations for each file |
| “Verify the slide count before we render this presentation.” | [deckprobe-count-slides](deckprobe-count-slides/SKILL.md) | An exact PPTX count from the slide list or a reason the count is unresolved |

## Install and run

For a shell agent, install the [CLI](https://github.com/deckflow/deckprobe#quickstart) with Node.js 20+ and npm. Preview the bundled general skill installation from your project directory.

```sh
npm install -g deckprobe
deckprobe --version
deckprobe install --skills --dry-run --pretty
```

Review the destinations, then run `deckprobe install --skills` to install. To select skills directly from GitHub instead, list the available skills and choose one by name.

```sh
npx skills add deckflow/deckprobe --list
npx skills add deckflow/deckprobe --skill deckprobe-count-slides
```

Use `--skill deckprobe` for the general skill. You can also copy a skill directory to your host's skills folder. A skill contains instructions. It needs access to the CLI or to a configured [local MCP server](https://github.com/deckflow/deckprobe/tree/main/packages/mcp#install).

## Verify with one approved file

| Interface | Check |
| --- | --- |
| CLI | Run `deckprobe -t page_count "./report.pdf"` and inspect `results["pdf.page_count"]`. |
| Local MCP | Set `DECKPROBE_MCP_ROOTS` to a dedicated input folder before starting the server. Call `list_targets` for `pdf`, then `probe` with the file's absolute path, `targets: ["page_count"]` and `view: "report"`. |

Check the field's status before quoting its value. Keep paths and sensitive metadata out of public reports. A missing count is unresolved. If local inspection fails, report the limitation and keep the file local.

[CLI reference](https://github.com/deckflow/deckprobe/blob/main/docs/CLI-REFERENCE.md) · [MCP tools](https://github.com/deckflow/deckprobe/tree/main/packages/mcp#tools) · [Report an issue](https://github.com/deckflow/deckprobe/issues)
