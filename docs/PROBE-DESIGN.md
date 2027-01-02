# Four principles for document probes

1. **Reliability within a latency budget.** Prefer authoritative structures when they fit. Keep the evidence source and confidence with the value. A missing count stays unknown. Aim for subsecond metadata probes and measure elapsed time separately from process startup.
2. **Three query scopes.** A document query can request the author or slide count. A content query can count images on one slide. An object query can list each placement. Scope describes the answer. The header, metadata and deep levels control eligible paths and limits.
3. **Reuse work.** Read the signature once, pass prepared containers into execution, and share parsed properties. An author query can return the modification date from the same core properties. Saved editing minutes live in the separate app properties. Optional targets reuse available evidence. Sharing bytes does not justify extra computation. An optional field must not cause another read path, a second parser, or an expensive traversal. For example, a PDF page count can supply page-tree readability, while an encryption flag alone should not trigger a page walk. Request a field explicitly when its computation is required.
4. **Adaptive, progressive probing.** Identify the input, select the smallest suitable plan, then compare the required work with the remaining budget. Reuse prior evidence and keep one clock and byte ledger. Respect explicit limits. If an exact answer is unavailable, use a permitted lower-confidence path or report the gap.

## How the default metadata budget grows

The PDF driver declares when a selected plan needs the entire input. For those paths, reserve the physical bytes already charged plus the uncached suffix. If the default 16 MiB is insufficient, grow the reservation to that amount, up to 128 MiB. The initial 500 ms gets 1 ms per additional 128 KiB, up to 900 ms total. An explicit physical limit disables automatic expansion. An explicit timeout always wins. Archive entry and decompression limits stay fixed. Header-only queries and plan previews skip the reservation.

A successful expansion emits `BUDGET_EXPANDED` with the reason and limits. Inspect `execution.actual_cost` for measured reads and add `--telemetry` for elapsed time. No second file pass or independent retry clock is granted. Time checks are cooperative. Use an outer process deadline for a wall-clock guarantee.

Raw stdin and base64 records must be buffered before planning. PDF candidates can use the same bounded transport ceiling. An explicit input-size cap still applies. The Node bounded runtime also has an independent input-size guard.

PowerPoint uses a different adaptation. When only a count is requested, the driver compares the remaining budget with the estimated cost of the presentation structure and saved properties. The confidence threshold and any explicit path selection constrain this choice.

## PDF access evidence

`security.encrypted` reports the trailer marker. `security.password_protected` reports whether opening requires a password. `pdf.page_tree_readable` reports whether a page traversal succeeded without supplied credentials. No field grants permissions to print, copy or modify the document.

One reader answers all of these on native and WASM builds. It tries an empty password, which opens files that only restrict permissions. A confirmed password requirement leaves the page count unknown. An inconclusive read leaves unresolved fields unknown.

A page count comes from visiting every reachable node, without recursion. Each page tree node is expanded once, and a walk takes at most 500,000 steps. A missing node, a cycle or a shared branch leaves the count unknown. A repeated page, an empty slot or an untyped root is accepted only when the declared total agrees.

The reader is a [patched copy of lopdf](../vendor/lopdf/DECKPROBE.md). While a file loads, it counts parsed values, cross-reference entries and the bytes it scans, copies and decodes, and checks the probe timeout between them. Work and memory are limited to a fixed allowance plus a share for each byte of the file. Nesting depth and the size of one decoded stream are bounded as well. A load that reaches a limit returns `BUDGET_EXCEEDED` and no partial evidence. Releasing a very large document can still take a moment after the timeout.

The document may refer to an object that cannot be read, for example because it nests too deeply or its stream is damaged. It may hide what a security scan looks for. What the scan found stays valid. Negative answers, `security.signature_count` and `pdf.attachment_count` become unknown. Another object with the same number, such as an older revision, never takes its place. If the cross-reference data had to be repaired, or its supplementary stream is lost, any reference without an object counts as unreadable. In an intact table, a missing or deleted object does not exist. `pdf.object_count` is unknown if any listed object could not be read. An annotation count requires a verified page tree.

## PDF cross-references

`pdf.xref_type` describes the active revision. A hybrid table requires a supplementary stream at the declared offset. A table that had to be rebuilt says nothing about the original, so the type stays unknown. Unverifiable structures stay unknown. Strings in page contents and older revisions do not establish the current format.

## Office query cost and reuse

Resolve exact ZIP names first and build the case-insensitive lookup only on demand. A signature count can use part names and content types. A request for active content risk still needs the relationship scan. Keep these costs separate even when the fields share a reader.

PowerPoint counts can project the presentation XML without constructing a full tree. Slide summaries can skip styling and text details. Word shares a body scan when requested statistics lack saved values. A structural scan alone cannot establish a zero word count. Excel reads the requested workbook attributes together. For binary Excel files, a verified workbook stream can establish identity. Legacy document statistics can still require parsing the document.

### Comparing release builds

Run `python3 scripts/bench_office.py BASE CANDIDATE < LOCAL_MANIFEST.json` on trusted files. The local JSON object maps each of `pptx`, `xlsx`, `docx`, `ppt`, `xls` and `doc` to a list of paths. Keep the manifest private. Set `OFFICE_BENCH_PAIRS=4` for four rounds of ABBA ordering. Each binary probes each file eight times per query.

The script rejects differences in status or result records. It reports the median, 95th percentile and sum of per-file median probe times, plus the expanded byte count from the last batch. Probe telemetry excludes CLI startup. Compare individual queries because the mix of requests determines the overall gain.
