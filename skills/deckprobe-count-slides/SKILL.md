---
name: deckprobe-count-slides
description: Count slides in a local PPTX and verify the result before rendering, editing or sharing. Use for a numerical slide count or an unresolved count, without extracting text or uploading the file.
compatibility: Read access to a local PPTX and either the deckprobe CLI or the local DeckProbe MCP server.
---

# Count slides locally

1. Confirm the local input is the intended presentation. Keep it read-only and do not upload or render it. A URL alone is insufficient for this local task.
2. Pick one available interface. If you have the CLI, use the following commands with the actual input path.

```sh
deckprobe targets pptx
deckprobe -t slide_count "./deck.pptx"
```

3. For the [local MCP server](https://github.com/deckflow/deckprobe/tree/main/packages/mcp#install), verify `list_targets` and `probe` in `tools/list`. Check `list_targets` with `{"format":"pptx"}` for `slide_count`. Call `probe` with the authorized absolute path, `targets: ["slide_count"]` and `view: "report"` for evidence. Stay within `DECKPROBE_MCP_ROOTS`.
4. For the full report, inspect `results["powerpoint.slide_count"]`. Report its value only when the field is resolved and the value is a nonnegative integer. Cite the source and confidence when present. A successful process can still return a partial report.
5. If the path is denied, correct the authorized path. If the format is unsupported, encrypted or incomplete, return the reported limitation. Never infer zero from an absent value, expand access automatically or switch to a cloud service.
