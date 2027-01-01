---
name: deckprobe-count-slides
description: Verify the exact slide count of a local PowerPoint PPTX before rendering, editing or sharing. Read the slide list even if the saved count is stale. Return the count or the reason it could not be verified. No upload, rendering or text extraction.
compatibility: Read access to a local PPTX and either the deckprobe CLI or the local DeckProbe MCP server.
---

# Count slides locally

Use the authorized local presentation, keep it read-only and use one of the interfaces below. If given only a URL, request a local copy. Count all slides in presentation order, including hidden ones.

## CLI

```sh
deckprobe targets pptx
deckprobe -t slide_count -C slide_count=exact "./deck.pptx"
```

If `deckprobe` is not installed and package downloads are permitted, run `npx -y deckprobe` instead. If neither works, say so and stop.

The default confidence can accept a saved statistic. Requesting `exact` reads the slide list in `ppt/presentation.xml`. Keep the full report to verify the source.

## Local MCP

Use the [local server](https://github.com/deckflow/deckprobe/tree/main/packages/mcp#install) with `DECKPROBE_MCP_ROOTS` restricted to the approved directory. Check `list_targets` with `{"format":"pptx"}` for `slide_count`. Call `probe` with the approved absolute path.

```json
{
  "path": "/absolute/path/to/inspection/deck.pptx",
  "targets": ["slide_count"],
  "target_confidence": { "slide_count": "exact" },
  "view": "report"
}
```

## Verify and answer

Read `results["powerpoint.slide_count"]` from the CLI JSON or MCP `structuredContent`. Quote the count only when the field is `resolved`, confidence is `exact` and the value is a nonnegative integer. Mention the source. For example, “The presentation has 12 slides, including hidden slides. I checked the slide list in ppt/presentation.xml.”

A partial report can contain a valid count. For a missing or unresolved field, give the reported reason and avoid guessing zero. On an access error, stop and identify the approved folder requirement. Never widen access, use an alternate path around a restriction or upload the presentation.
