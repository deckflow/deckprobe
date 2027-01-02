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

When the primary reader cannot answer a requested page or password question on an encrypted PDF, native and WASM builds can use the same [Hayro reader](https://docs.rs/hayro-syntax/0.6.0/hayro_syntax/struct.Pdf.html#method.new) through its ordinary open API. The `pdf.compatibility` path shares the input buffer. It runs at most once, on at most 16 MiB, subject to the object limit and a remaining time estimate of 8 ms plus 1 ms per started 128 KiB. The engine checks time again after parsing. Neither parser offers a preemptive time or memory limit.

Opening and counting are independent. A successful open can establish access even if the page tree is damaged. The fallback accepts only a positive page count matching both the root declaration and a traversal of typed, distinct nodes. A confirmed password requirement leaves the page count unknown. An inconclusive read leaves unresolved fields unknown. Compatibility evidence does not populate unrelated metadata or security scans.

## PDF cross-references

`pdf.xref_type` describes the active revision. A hybrid table requires a supplementary stream at the declared offset. If the primary parser consumed that link while following earlier revisions, inspect the current trailer within the last 64 KiB of the cached section. Unverifiable structures stay unknown. Strings in page contents and older revisions do not establish the current format.
