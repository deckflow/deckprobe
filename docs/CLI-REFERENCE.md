# DeckProbe CLI reference

DeckProbe routes local files, raw stdin bytes, and JSONL records through the
same source-independent engine. It identifies the document from its bytes,
resolves target aliases against that profile, and runs the selected probe paths.
A filename is optional for byte inputs.

## Synopsis

```text
deckprobe [OPTIONS] <INPUT>
deckprobe --jsonl [OPTIONS]
deckprobe <COMMAND> [OPTIONS]
```

Run `deckprobe -h` for a compact option list or `deckprobe --help` for selector details, examples, and exit statuses. Every discovery command also has its own long help:

```bash
deckprobe formats --help
deckprobe targets --help
deckprobe generate --help
deckprobe schema --help
deckprobe completion --help
deckprobe install --help
```

## Quick examples

Inspect a document with the default metadata-level probe:

```bash
deckprobe report.pdf
```

Request a specific target and pretty-print the report:

```bash
deckprobe -t slide_count --pretty deck.pptx
```

Request several targets in one pass:

```bash
deckprobe \
  -t format,title,page_count \
  report.pdf
```

The target option is repeatable. Use short target names after the input format
has been detected:

```bash
deckprobe -t title -t page_count report.pdf
deckprobe -t title,page_count report.pdf
```

Inspect every target available to the deep profile:

```bash
deckprobe -l d -t @all workbook.xlsx
```

Preview the selected execution paths without executing driver probe paths:

```bash
deckprobe -P -p report.pdf
```

Treat unresolved targets as a failed command while retaining the JSON report:

```bash
deckprobe -s -t format,page_count report.pdf
```

Return a compact target-to-value envelope when evidence details are not needed:

```bash
deckprobe -t @summary --view values report.pdf
```

Probe anonymous bytes from stdin.

```bash
deckprobe -t page_count - < report.pdf
```

Probe several paths from JSONL:

```bash
printf '%s\n' '{"path":"report.pdf"}' '{"path":"deck.pptx"}' \
  | deckprobe --jsonl -t @summary
```

## Output contract

Single-input probes, discovery, and failed commands write exactly one JSON
value to standard output. JSONL mode writes one compact JSON value per non-empty
input line. Probe reports use schema version `2` and contain these top-level
fields:

```text
schema_version  tool_version  status  input  driver  results  execution  diagnostics
```

- `results` is keyed by target name. Each result includes its status, confidence, selected path, and source; resolved results also contain `value`.
- `status` is `ok` when every requested target satisfies the request, or `partial` when one or more results are unresolved or below the requested confidence.
- `execution` records the probe level, selected paths, estimated and actual cost,
  unresolved targets, and any zero-additional-path `piggyback_targets`.
- `diagnostics` contains structured warnings produced while planning or probing.
- `--pretty` changes whitespace only; it works before or after the `formats` and `targets` subcommands.
- `--json` states the default explicitly and changes nothing. `completion` and `generate` still write shell or roff source.
- Failures use `status: "error"` and an `error` object containing stable `code`, `message`, and `exit_code` fields.
- Default reports are deterministic: `actual_cost` includes byte and seek counters but omits wall-clock time. `--telemetry` opts into `elapsed_ms`.
- With `--strict`, DeckProbe still writes the complete report to standard output, then exits with status `5` if any requested target is unresolved.
- `--view values` returns `schema_version`, input/driver identity, a compact
  `values` map, unresolved targets, and diagnostics. The default `--view full`
  keeps the complete evidence report.

For scripts, check the exit status before consuming standard output unless status `5` is an expected result.

## Input modes

### Local path

The default positional input is a regular local file. The report uses
`source_kind: "local_file"` and preserves the basename as `display_name`.

### Raw stdin

Use positional `-` and optionally provide `-n`/`--stdin-name NAME` to label the
input and compare its extension. The default display name is `stdin`. The CLI
buffers the input and rejects streams over the active input size or read limit.

```bash
deckprobe -t sheet_count - < workbook.xlsx
deckprobe -n renamed.docx -t format_profile,extension_matches - < workbook.xlsx
```

The report uses `source_kind: "stdin"`.

### JSONL multi-input

`--jsonl` reads stdin one line at a time. Each non-empty line may be:

```json
"/absolute/or/relative/report.pdf"
{"path":"report.pdf"}
{"id":"record-42","path":"report.pdf"}
{"data_base64":"JVBERi0xLjcK"}
{"name":"upload.pdf","data_base64":"JVBERi0xLjcK"}
```

`name` optionally overrides a path's display name and the extension checked.
A byte record accepts `data_base64` (alias `base64`) and defaults to the name `input`.
Global target, confidence, format-option, budget, strict, plan, and view options
apply to every record. Pretty output conflicts with JSONL because each output
must remain on one line. Record errors are emitted in place and later records
continue; the process exits with the highest record exit status. When a valid
record fails, its error envelope echoes the original `path` and optional `id`
under `input`, so callers do not have to infer attribution from line order.

## Selecting targets

Pass one or more short target names to repeatable `-t`/`--targets`; values may
also be comma-separated. DeckProbe resolves short names using the detected
format, so the examples omit format prefixes. The default selector is `@default`.
Reports and discovery output retain stable canonical target keys for machine
consumers; those keys are omitted from the interactive examples below.

| Selector | Expands to |
| --- | --- |
| `@header` | Header-level identity targets |
| `@default` | The driver's defaults for the active `--probe-level` |
| `@summary` | Identity, common metadata, and primary format structure |
| `@security` | Encryption, macro, signature, external, and active-content signals |
| `@structure` | Format-owned counts, names, dimensions, and structure |
| `@assets` | Asset, preview, image, media, font, and embedded-object targets |
| `@quality` | Integrity, repair, extension, and conformance targets |
| `@format` | Format-specific targets available at the active level |
| `@all` | Every target available at the active level |

Presets skip explicit-only targets including [`powerpoint.slide_summary`](#powerpoint-slide-summaries),
[`powerpoint.slide_objects`](#powerpoint-slide-objects),
[`powerpoint.slide_motion`](#powerpoint-slide-motion), or the
[Word and Excel drawing placements](#word-and-excel-drawing-placements), whose
cost depends on a selection you supply; name it with `-t`.

`@summary` deliberately omits a format statistic when the current driver can
only obtain it through a full-file path. For example, request PDF page count
through `@structure` or `page_count` until a range-aware page-tree path is
available.

Target names and presets may be mixed:

```bash
deckprobe -t @header,title,page_count report.pdf
deckprobe -t @summary -t @security report.pdf
```

Optional targets are returned only when a path already selected for a required
target produces them at the requested confidence. They never add another path
and do not make the report partial when absent:

```bash
deckprobe -t page_count -o object_count report.pdf
deckprobe -t page_count -o object_count -N report.pdf
```

Discover the exact targets, minimum levels, value types, and format options for a profile with `targets`:

```bash
deckprobe targets --format pdf --pretty
deckprobe targets pdf --pretty
deckprobe targets --format docx --pretty
deckprobe targets --format xlsx --pretty
deckprobe targets --format pptx --pretty
deckprobe targets --format key --pretty
deckprobe targets --format numbers --pretty
deckprobe targets --format pages --pretty
```

Accepted format names include `pdf`, `word`/`docx`/`docm`, `excel`/`xlsx`/`xlsm`, `powerpoint`/`pptx`/`pptm`, `keynote`/`key`, `numbers`, `pages`, and `legacy`/`doc`/`xls`/`ppt`.

## Probe level and confidence

`--probe-level`/`--level` (`-l`) controls both the resource budget profile and
which probe paths are eligible:

| Level | Intended use |
| --- | --- |
| `header` | Container identity and header-level properties |
| `metadata` | Bounded document metadata and common structural counts; this is the default |
| `deep` | Higher-cost paths needed by deep targets |

Levels also accept `h/m/d`, `l0/l1/l2`, and `0/1/2`.

`--minimum-confidence`/`--confidence` (`-c`) filters eligible paths. Its values,
in increasing order, are `low`, `medium`, `high`, and `exact`; `l/m/h/x` are
accepted shorthands and the default is `high`.

Use repeatable `-C`/`--target-confidence TARGET=LEVEL` for individual overrides. A
short target alias is accepted when it is unambiguous:

```bash
deckprobe -t slide_count,orientation \
  -C slide_count=x \
  deck.pptx
```

An explicitly named target can be valid for the detected format but unavailable at the chosen level or confidence. If some other requested target can be planned, the report records the unavailable target under `execution.unresolved_targets`. If no requested target has an eligible path, DeckProbe exits with status `1` as an unsupported-target request.

## Reading confidence and partial results

### What the confidence labels mean

`confidence` describes how strong the evidence for one value is, as judged by the path that
produced it. It is not a measured accuracy rate.

| Label | Score | What normally backs it |
| --- | --- | --- |
| `exact` | `1.0` | Read directly from the authoritative structure in the container |
| `high` | `0.95` | A statistic the authoring application saved, such as the slide count in `docProps/app.xml`. Authoritative unless that application left it stale |
| `medium` | `0.7` | Inferred from a proxy, such as counting `xl/worksheets/sheet*.xml` parts instead of reading the workbook's declared sheets |
| `low` | `0.4` | Weak or indirect evidence |
| `none` | `0.0` | Accompanies a result that carries no value |

**`confidence_score` is a fixed constant per label, not a calibrated probability.** `0.95` does not
mean the value is correct 95% of the time on real-world files; no corpus measurement backs these
numbers. Use them to order or threshold results, never to report an accuracy figure to a user.

### Report status versus target status

The report's own `status` is `ok` or `partial`. A result's `status` is one of eight values, and the
two answer different questions.

`partial` means at least one requested target could not be resolved at the requested confidence. It
says nothing about whether the document is damaged or unsafe — the remaining results are still
valid.

```bash
deckprobe -t slide_count,author --pretty deck.pptx
```

```jsonc
{
  "status": "partial",                       // because author could not be resolved
  "results": {
    "powerpoint.slide_count": {
      "status": "resolved", "value": 31,
      "confidence": "high", "path": "powerpoint.app_statistics",
      "source": "docProps/app.xml saved statistic"
    },
    "document.author": {
      "status": "unknown",                   // the path ran; the file records no author
      "confidence": "none"
    }
  },
  "execution": { "unresolved_targets": ["document.author"] }
}
```

The slide count here is perfectly good. Treating `partial` as a failure would discard it.

Contrast that with a structural target the format cannot answer at all:

```bash
deckprobe -l d -t corrupted report.pdf     # exits 1
```

`corrupted` and `missing_assets` are declared for every modern format, but only the iWork drivers
implement a path for them. Naming one on a PDF or OOXML file is an unsupported-target request, so
DeckProbe exits `1` rather than returning a report. Use the `@quality` selector to get whatever the
active driver actually supports.

| Result `status` | Carries `value` | Meaning |
| --- | --- | --- |
| `resolved` | yes | Obtained at or above the requested confidence |
| `estimated` | yes | Obtained, but an estimate |
| `unknown` | no | The path ran; the document does not record this fact. A normal answer, not an error |
| `unsupported` | no | This format has no path for the target |
| `invalid` | no | The document records something that fails validation |
| `budget_exceeded` | no | A limit stopped this target specifically |
| `failed` | no | The path errored |
| `planned` | no | `--plan-only` only |

A title or author the document does not record is `unknown` with no `value`. A `resolved` result
with `"value": null` is also an answer; Word reports missing saved statistics this way. Only
`budget_exceeded` and `failed` mean the probe could not answer.

Use `--strict` when an unresolved target must fail the command; it exits `5` and still writes the
full report.

For Word files, missing saved statistics are returned as resolved `null` values
with a `MISSING_OPTIONAL_STATISTIC` diagnostic. This is different from a damaged
package. `word.page_count` is never inferred from XML because exact pagination
requires a Word-compatible layout engine. At `deep` level, callers that accept
medium confidence can opt into a bounded `word/document.xml` fallback for word
and non-whitespace character counts:

```bash
deckprobe -l deep -t word_count,character_count,paragraph_count,table_count \
  -C word_count=medium -C character_count=medium report.docx
```

## Input interpretation and format options

DeckProbe adapts the evidence-based selection used by
[FFmpeg's format probe](https://ffmpeg.org/doxygen/trunk/format_8c_source.html#l00154)
to structured documents. It uses deterministic checks for the supported
profiles. The extension never wins a tie or triggers a parser on its own.

1. Read up to eight bytes for a PDF version header, ZIP signature, or OLE/CFB signature.
2. For ZIP, check the canonical Office main part against `[Content_Types].xml`
   and use a unique internal `officeDocument` relationship in `_rels/.rels` when
   present. A modern iWork package uses its own root messages and components.
   For CFB, inspect root streams only. `EncryptionInfo` with `EncryptedPackage`
   establishes `encrypted-ooxml`, leaving the inner document family unknown.
3. Resolve the actual driver and profile before selecting fields, paths or options.
   Check the normalized filename extension against the detected profile.
   This tests compatibility. Multiple extensions can share a legacy profile.
4. Reuse the signature and prepared container session in execution. Detection
   consumes the same resource budgets as the rest of the probe, including in
   `--plan-only` and `@header`. Identification alone does not validate every page
   or stream.

```bash
deckprobe -t format_profile,extension,extension_matches --view values upload
deckprobe --input-format powerpoint -t slide_count renamed.docx
deckprobe --require-extension-match -t format_profile deck.pptx
deckprobe formats
```

| Condition | Result |
|---|---|
| PPTX named `renamed.docx` or `file.bin` | `driver.profile` is `pptx`, `document.extension_matches` is false and diagnostics include `EXTENSION_MISMATCH` |
| No suffix | Empty `document.extension`, false `document.extension_matches`, and `EXTENSION_MISSING` |
| `--require-extension-match` and an absent or incompatible suffix | `INVALID_REQUEST` (exit 1) |
| `-f` / `--input-format` disagrees with the detected family or profile | `INVALID_REQUEST` (exit 1) |
| Recognized Office owner record (often named `~$…`) | `OFFICE_LOCK_FILE` (exit 3). Skip this record and continue with the next input. Its presence does not prove that the document is currently open. |
| Unknown bytes, generic ZIP, or unsupported profile | `UNSUPPORTED_FORMAT` (exit 3) |
| Damaged recognized container, missing required part, or ambiguous document roots | `MALFORMED_INPUT` (exit 4) |
| Insufficient detection budget | `BUDGET_EXCEEDED` (exit 4) |

Extension notices alone leave the probe successful. `--strict` controls unresolved
required targets. For legacy Office, template and show hints derived solely from
a compatible extension require low confidence (for example,
`-t presentation_kind -c low`) and carry `estimated` status. Query
`deckprobe formats` for the machine-readable `detection` policy.

For `.key`, `.numbers`, and `.pages`, validation requires `Index/Document.iwa`, `Metadata/Properties.plist`, and the expected IWA root-object family. At `deep`, the bounded Snappy/Protobuf path scans every IWA entry and exposes archive/message-type inventories plus stable Keynote slide state, Numbers table models, and Pages page/text structure. Legacy XML iWork packages remain outside the support boundary and return `UNSUPPORTED_FORMAT` with a message that modern IWA is required.

Pass driver settings with repeatable namespaced `KEY=VALUE` arguments. Query `deckprobe targets --format FORMAT` for the live option list, allowed values, and defaults:

```bash
deckprobe \
  -O repair_xref=safe \
  -O max_objects=50000 \
  report.pdf
```

`-O`/`--option` is an alias for `--format-option`. After driver detection, an
unambiguous local key can omit its namespace:

```bash
deckprobe -O repair_xref=safe -O max_objects=50000 report.pdf
```

When the same option is repeated, the last value wins. Unknown options and values are rejected by the selected driver.

## PowerPoint slide summaries

```sh
deckprobe targets pptx
deckprobe --slides 3 deck.pptx
deckprobe --slides 2-4 -t slide_summary -o slide_count --strict deck.pptx
deckprobe --slides all -t slide_objects,slide_summary --plan deck.pptx
```

Discovery includes `query_scope` (document, content or object), `explicit_only`, and selection examples for PowerPoint. These scopes describe what you get. The independent `--level` controls resource limits. All examples above work at metadata level, with a 500 ms probe budget. Time checks are cooperative and exclude process startup.

`--slides` selects one-based presentation order. With the default target set it requests `powerpoint.slide_summary`. Use `-O slides=3` with an explicit target for the equivalent driver option. The SDK accepts `targets: ["slide_summary"]` and `formatOptions: {"powerpoint.slides":"3"}`.

Read `results["powerpoint.slide_summary"].value.slides`. Each complete row includes `index`, `hidden`, `object_count`, `image_count`, `table_count`, `chart_count` and `by_kind`. Groups and their children each count once. Pictures count placements, including repeated uses of the same image. Media, backgrounds and inherited artwork do not count as pictures. Only kinds present appear in `by_kind`. An incomplete row omits counts. A truncated scan or unavailable range makes a required summary partial (exit 5 with `--strict`). Check `selection.unavailable`, `complete` and `issues` even when requesting an optional summary.

The summary scan skips slide relationships, layouts and media. When combined with objects it uses the inventory's results and limits. `-o` adds fields only from selected paths. For example, `-t author -o modified_at` shares core properties. `-t application -o editing_minutes` shares extended properties. Editing minutes are the total saved by the application.

A standalone `slide_count` prefers the presentation list. If estimated remaining time, physical bytes or expanded bytes are insufficient, auto mode may substitute a saved statistic at High confidence. Estimates use ZIP entry sizes and a heuristic parsing allowance. `--plan` shows the initial plan, and a completed probe reports actual paths. Use `-C slide_count=exact` to forbid substitution, or `-O slide_count_path=app-properties` to pin the saved source. `hidden_slide_count` checks all slide roots, so request it explicitly or through a broad selector such as `@all`. The default probe no longer scans for it.

Run `python3 scripts/bench_slides.py` after a release build to measure 30 warm runs per case on a synthetic 100-slide package. The timer includes process startup and JSON decoding.

## PowerPoint slide objects

`powerpoint.slide_objects` lists the drawing objects of chosen slides — their
identity, group tree, paint order, placement, and the parts they reference —
without rendering anything. It is explicit-only: presets skip it, and it needs
a selection.

```bash
deckprobe -t slide_objects -O slides=2 --view values --pretty deck.pptx
deckprobe -t slide_objects -O slides=2-4 deck.pptx
deckprobe -t slide_objects -O slides=all -O text_preview_chars=80 deck.pptx
```

| Option | Values | Default |
| --- | --- | --- |
| `powerpoint.slides` (`slides`) | `N` or `N-M`, one-based in presentation order, or `all` | none; required |
| `powerpoint.text_preview_chars` (`text_preview_chars`) | `0`–`200` characters of text per object | `0`, no document text |

The SDK takes the same settings: `targets: ["powerpoint.slide_objects"]` with
`formatOptions: { "powerpoint.slides": "2" }`. Its `SlideObjectsValue` type and
the `powerpointSlideObjects` definition in `deckprobe schema` describe the value.

**What it reads.** `ppt/presentation.xml`, its relationships, and each selected
slide with its relationships. A slide layout and master are read only to resolve
a placeholder's inherited transform. Images, media, charts, and every other
referenced part are named but never decompressed, and external targets are never
fetched. Probing one slide of a deck with large embedded videos expands only a
few kilobytes; `execution.actual_cost` reports the I/O.

**Scope.** The inventory is slide-local (`"scope": "slide-local"`). Layout and
master artwork is not listed, so an empty object list does not mean the
rendered slide is blank.

**Slides.** `slides` has one record per index in `selection.indexes`:
`index`, `slide_id` (from `p:sldId`), `part`, `hidden` (`show="0"` on the
slide), `layout_part`, `objects`, and `complete`. A range that runs past the
last slide is reported in `selection.unavailable` rather than rejected.

**Objects** are listed in document order, so a group precedes its children.

| Field | Meaning |
| --- | --- |
| `key` | `<part>#<cNvPr id>`, with the part as stored in the package; stable for an unchanged file. A repeated ID becomes `#5~2`, `#5~3` with `duplicate_id: true`; an object without one gets `#~<ordinal>` and `missing_id: true`. `%`, `#` and `~` inside an ID are percent-encoded |
| `shape_id`, `name` | `cNvPr/@id` and `@name` as written |
| `kind` | `shape`, `picture`, `media` (a picture that plays audio or video), `group`, `connector`, `table`, `chart`, `diagram`, `ole_object`, `content_part`, or `unknown` with `graphic_uri` or `element` |
| `parent_key`, `depth`, `z_order` | The containing group, nesting depth, and paint order among siblings (`0` is backmost) |
| `hidden` | `cNvPr/@hidden` |
| `placeholder` | `{ "type", "index" }` from `p:ph`; `type` defaults to `obj` as in PresentationML |
| `has_text` | The object (not its group's children) contains non-whitespace text |
| `text_preview`, `text_truncated` | Only with `text_preview_chars`; paragraphs are joined with `\n` |
| `geometry` | The transform; `null` with a `geometry_unresolved` reason when none exists |
| `child_space` | A group's child coordinate space (`a:chOff`, `a:chExt`); the group's own box when the file omits them |
| `refs` | Relationship attributes used by the object, in document order; at most 64, then `refs_truncated: true` |

`geometry` has `x`, `y`, `width`, `height` in EMU, `rotation` in degrees
clockwise, and `flip: { "horizontal", "vertical" }`. `space` is `slide`, or
`group` when the numbers are in the parent group's `child_space`; map such a
point into the parent with `parent.x + (x − child_space.x) × parent.width /
child_space.width`, the same for `y`, then apply the parent's own rotation and
flips. `source` is `slide`, or `layout`/`master` when a placeholder inherits its
transform: a slide placeholder matches the layout by `index`, then by `type`, and
the master by type family. A missing transform is `null`, never a zero origin.

Each `refs` entry has `rel_id`, the `attribute` that holds it (`embed`, `link`,
`id`, ...), the relationship `role` (`image`, `chart`, `video`, `hyperlink`,
...), the resolved internal `part`, or `target` and `external: true` for an
external URI. `missing: true` marks a relationship ID the slide does not define
or an internal part absent from the package; an empty ID, as on action buttons,
is not a reference. Two placements of one image are two objects whose refs
name the same `part`.

**Limits and partial results.** An inventory stops at 5,000 objects, at groups
nested 32 deep, and after 4 MiB of serialized output. Every part it parses is
limited to 200,000 XML elements, 256 levels of nesting, 512 attributes per
element and 128 namespace declarations in scope; names and other strings are
cut at 256 characters, and at most 100 issues are listed (then one
`issue_limit`). The scan shares the probe's byte and time budget and charges it
per element and per attribute while it parses. When a limit or the budget ends the scan, the slides
already read are returned, every remaining selected slide gets a record with
`complete: false` and a `not_scanned` issue, and top-level `complete` becomes
`false`. `issues` gives a `code` (`budget_exceeded`, `not_scanned`,
`object_limit`, `output_limit`, `depth_limit`, `node_limit`,
`missing_relationship`, `missing_part`, `missing_slide_part`, `unreadable_part`,
`malformed_xml`, `issue_limit`) with the affected slide or part, and the report
adds an `INCOMPLETE_INVENTORY` warning. Problems in the document itself, even a
missing or malformed `ppt/presentation.xml`, are reported this way; only an
invalid request fails the probe, so other requested targets are kept.
`complete` is `false` only when something selected — a slide, its objects, or
their references — could not be listed; a layout or master that cannot be read
only leaves the placeholders that needed it with `geometry_unresolved`. The
target itself stays `resolved` and the report `ok`, as with other
partial-but-valid answers, so check `complete` before treating a short list as
the whole slide.

## PowerPoint slide motion

`powerpoint.slide_motion` reports what a slide's XML stores about motion: the
slide transition, the animation timing tree with its targets and triggers, and
the build list. It is explicit-only and takes the same selection as
`powerpoint.slide_objects`. Nothing is evaluated: no timeline is computed and no
start time is invented.

```bash
deckprobe -t slide_motion -O slides=3 --view values --pretty deck.pptx
deckprobe -t slide_motion,slide_objects -O slides=all deck.pptx
```

It reads `ppt/presentation.xml`, its relationships, and the selected slides,
nothing else. Keys are the same `<part>#<cNvPr id>` keys as
`powerpoint.slide_objects`, so the two join directly; with duplicate shape IDs a
key names the first object with that ID.

Each record in `slides` has `index`, `slide_id`, `part`, `hidden`,
`transition`, `timing`, `builds`, `complete`, and `static`, which is `true` only
for a fully read slide with no transition, no timing nodes, no unmodelled
timing elements and no builds; a slide whose timing DeckProbe cannot fully
model is never called static.

**`transition`** is `null` when the slide has none. Otherwise: `effect`, the
effect element's local name (`fade`, `push`, `vortex`, ...) with
`effect_namespace` and `effect_attributes`; `speed` as written (`slow`, `med`,
`fast`); `duration_ms` from `p14:dur`; `advance_on_click` and
`advance_after_ms` (`advClick`, `advTm`); and `sound`. An attribute the file
omits is `null`, so an omitted value is never confused with an explicit
`false` or `0`. A markup-compatibility block contributes its first `mc:Choice`.

**`timing`** is `null` when the slide has no `p:timing`. `nodes` lists every
time node (`par`, `seq`, `excl`, `set`, `anim`, `animEffect`, `animMotion`,
`animRot`, `animScale`, `animClr`, `cmd`, `audio`, `video`) in XML order with:

| Field | Meaning |
| --- | --- |
| `order` | One-based position in XML order; `parent` and `effect` refer to it |
| `id` | `p:cTn/@id` as written |
| `kind`, `parent` | The element and its enclosing time node |
| `effect` | The nearest node with a preset class (the effect this node belongs to), itself included |
| `node_type`, `preset`, `group_id` | `nodeType` (`clickEffect`, `afterEffect`, `mainSeq`, `interactiveSeq`, ...), `{ class, id, subtype }` from `presetClass` (`entr`, `exit`, `emph`, `path`, ...), and `grpId` |
| `duration`, `repeat_count`, `fill` | As written: `dur` in milliseconds or `indefinite`, `repeatCount` in thousandths of a repetition or `indefinite`, and the `fill` keyword |
| `start_conditions`, `end_conditions` | Each `p:cond`: `delay` and `event` as written, the `trigger` it names, and `time_node`/`runtime_node` references |
| `previous_conditions`, `next_conditions` | A sequence's navigation conditions |
| `iterate`, `attributes` | `p:iterate` (by letter or word) and the node element's own attributes |

`references` lists every shape a node touches. `role` is `target` for an
animated element and `trigger` for the shape whose event starts or ends a node
(`condition` says which list: `start`, `end`, `previous` or `next`), so a click
on shape A that animates shape B gives a trigger on A and a target on B. Each
reference names its `node`, `node_kind`, and `effect`, the `target_kind`
(`shape`, `ink`, `slide`, `sound`), `shape_id` and `key`, `sub` for explicit
sub-targeting (`paragraphs` or `characters` with `start` and `end`, `graphic`,
`sub_shape`, `ole_chart`, `background`), and `dangling: true` when no object on
the slide has that ID. One shape with a click entrance and a later exit gives
two target references with the same key and different `effect`s.

`unhandled` counts timing elements DeckProbe does not model, by name; their
contents are not listed. `builds` lists `p:bldLst` entries (`bldP`,
`bldGraphic`, `bldOleChart`, `bldDgm`) with `shape_id`, `key`, `group_id`, the
remaining `attributes` (for example `build: "p"` for a paragraph build), its
`children` (for example `bldAsOne` or `bldSub` under `bldGraphic`), and
`dangling`; a build pairs with the effects whose targets share its shape and
group ID.

A timing tree stops at 10,000 nodes or 64 levels, a condition list keeps 64
entries, and the inventory shares the 4 MiB output limit across slides; the
slide then has `complete: false` and a `node_limit`, `depth_limit` or
`output_limit` issue, with the same partial-result rules as
`powerpoint.slide_objects`.


## Word and Excel drawing placements

`word.drawing_objects` and `excel.drawing_objects` answer "where is this
drawing used?" for modern Word and Excel files: each placement of a DrawingML
picture, shape, chart, group or canvas, with its locator and the parts it
references. Both are explicit-only. Text, cell values, chart data, image bytes
and pagination are out of scope: no page number or screen position is
inferred.

```bash
deckprobe -t drawing_objects report.docx                      # main body
deckprobe -t drawing_objects -O stories=all report.docx       # body, headers and footers
deckprobe -t drawing_objects -O sheet=2 book.xlsx             # one sheet by position
deckprobe -t drawing_objects -O sheet=Sales book.xlsx         # by name; name:2024 for a numeric name
deckprobe -t drawing_objects -O sheet=all book.xlsx
```

| Option | Values | Default |
| --- | --- | --- |
| `word.stories` (`stories`) | `body`, `headers`, `footers`, comma-separated, or `all` | `body` |
| `excel.sheet` (`sheet`) | `N` (one-based workbook order), a sheet name (matched without regard to case), `name:NAME`, or `all` | none; required |

**Keys.** A placement's `key` is `<part>#<ordinal>`: the story part (Word) or
drawing part (Excel), and the placement's one-based position in that part in
document order. Keys are stable for repeated probes of an unchanged file.
`native_id` (`wp:docPr/@id` or `cNvPr/@id`) is reported as written and is not
assumed unique: two sheets commonly reuse ID 2. Relationship IDs are resolved
per source part.

**Shared fields.** `kind` is `picture`, `shape`, `group`, `canvas`, `chart`,
`diagram`, `table`, `connector`, `content_part`, or `unknown` with
`graphic_uri`; `name` and `hidden` come from the drawing's properties; `refs`
has the same form as in [PowerPoint slide objects](#powerpoint-slide-objects),
so two placements of one image name the same `part`, and missing or external
targets are flagged, never fetched.

**Word.** The main part comes from the package relationships, and headers and
footers from its relationships, each listed once by part. Each `w:drawing` is
a placement with `story` (`body`, `header`, `footer`), `part`, `placement`
(`inline` or `floating`), `extent` in EMU, `has_description` (alt text present;
the text itself is not returned) and, for a floating drawing, `floating`:
`horizontal` and `vertical` (`relative_from`, and an EMU `offset` or an `align`
keyword), `simple_position`, `behind_text`, `layer_order` (`relativeHeight`),
`allow_overlap`, `layout_in_cell`, `locked`, and `wrap`. An attribute the file
omits is `null`. A drawing inside another, such as a picture in a text box, is
its own placement with `container_key` naming the drawing that holds it; each
lists only its own references. Drawings inside an `mc:Fallback` duplicate
their `mc:Choice` and are not listed. Legacy VML (`w:pict`, `w:object`),
including VML inside a drawing, is counted per story in `vml_count` and
reported as an `unsupported_representation` issue.

**Excel.** `xl/workbook.xml` (via the package relationships) names the sheets.
For each chosen sheet only its relationships are read, which name its drawing
part; the sheet's cell XML is never read, and neither is any other sheet's.
Each anchor in the drawing part is a placement with `sheet` (`index`, `name`,
`part`), `drawing_part`, and `anchor`: `type` (`two_cell`, `one_cell`,
`absolute`), `edit_as`, `from` and `to` markers (`column` and `row` are
zero-based indexes, `column_offset` and `row_offset` are EMU; integers as
stored, or the stored text of a value such as a universal measure like `1in`),
`position` and `extent` in EMU. `selection.sheets` lists each chosen sheet with
its `state`, `drawing_parts` and `legacy_drawing_parts`; a legacy VML drawing
(comment notes, form controls) is reported as `unsupported_representation`, and
a drawing relationship that points at anything but a SpreadsheetDrawing part as
`unexpected_part`. A sheet that does not exist is reported in
`selection.unavailable`. When `xl/workbook.xml` is missing or malformed the
value says so in `issues`, `sheet_count` is `null`, and no sheet is called
unavailable. A drawing part shared by two sheets is listed under each; keys
after the first add `~sheet<N>`.

**Partial results** follow the [slide objects](#powerpoint-slide-objects)
rules: 5,000 placements, 64 references each, 4 MiB of output, the same XML
limits, a shared byte and time budget, `complete: false` with `issues`
(`budget_exceeded`, `not_scanned`, `missing_relationship`, `missing_part`,
`unreadable_part`, `malformed_xml`, `node_limit`, `placement_limit`,
`output_limit`, `unsupported_representation`, `unexpected_part`,
`issue_limit`) and an `INCOMPLETE_INVENTORY` warning. An empty `placements`
list with `complete: true` means the selection has no DrawingML placements. A
Word body is streamed and only its drawings are kept in memory; together they
share the 200,000-element limit, and reaching it, or the budget, returns the
drawings found before that point.

## Resource limits

The level profile supplies defaults, and these options override individual limits:

| Option | Limit |
| --- | --- |
| `-b` / `--probe-size BYTES` | Physical bytes read by probe paths; `--probesize` is an alias |
| `-x` / `--max-expanded-bytes BYTES` | Cumulative decompressed bytes |
| `-e` / `--max-archive-entries COUNT` | ZIP/OPC entry count |
| `-T` / `--timeout-ms MILLISECONDS` | Wall-clock probe budget |

A budget violation exits with status `4`. The successfully consumed cost is reported under `execution.actual_cost` when a report can be produced.

Metadata starts at 16 MiB and 500 ms. A plan requiring a full PDF can grow to the required size up to 128 MiB and 900 ms total. Explicit limits take precedence. See [progressive probing](PROBE-DESIGN.md) for the reservation rule and `BUDGET_EXPANDED` diagnostic. Header uses 500 ms and deep allows 5 seconds. Header allows up to 4 MiB of physical and expanded data and 4,096 archive entries so realistic iWork central directories and `Document.iwa` can be validated. These are cooperative hard bounds on DeckProbe I/O and parsing checkpoints; callers that need a process-level deadline should still enforce one around the CLI.

## Discovery commands

List the supported drivers, profiles, and support boundaries:

```bash
deckprobe formats --pretty
```

List the target and format-option schemas for one profile:

```bash
deckprobe targets --format pdf --pretty
deckprobe targets pdf --pretty
```

Discovery includes each target's compatibility `value_type`, JSON Schema
fragment, aliases, selector membership, minimum level, cost class, and complete
selector expansions for `header`, `metadata`, and `deep`.

Print the exact report schema bundled into the running binary or generate shell
completion source:

```bash
deckprobe schema --pretty
deckprobe completion bash > deckprobe.bash
deckprobe completion zsh > _deckprobe
```

`--pretty` is a global output flag, so both placements are valid:

```bash
deckprobe --pretty formats
deckprobe formats --pretty
```

## Installing agent assets

`deckprobe install` writes support files into a local directory. Where `generate man` and
`completion` emit to standard output, `install` resolves a conventional destination and applies one
policy to everything it writes: an idempotent created/updated/unchanged comparison, a `--force` gate,
`--dry-run`, and a single JSON receipt.

```bash
deckprobe install                                     # the default artifact set: the agent skill
deckprobe install --skills --dry-run --pretty         # preview, writing nothing
deckprobe install --skills --agent claude --global    # ~/.claude/skills/deckprobe/
deckprobe install --skills --dir ./.claude/skills     # explicit skills container
deckprobe install --man --global
deckprobe install --completions zsh --dir ~/.zfunc
```

Selectors combine, and each resolves its own destination, so `--skills --man` installs both in one
run. With no selector at all, the default set is installed, which today is `--skills`.

| Selector | Default destination | With `--dir D` |
| --- | --- | --- |
| `--skills` | the skills directory for each resolved `--agent` | `D` is the skills container; the skill lands in `D/deckprobe/` |
| `--man` | `./man`, or `$XDG_DATA_HOME/man/man1` (else `~/.local/share/man/man1`) with `--global` | files land directly in `D` |
| `--completions SHELL` | none — `--dir` is required, because user completion directories are not standardized | files land directly in `D` |

### Agents

`--agent` is repeatable and comma-separated. `--dir` bypasses it entirely and conflicts with both
`--agent` and `--global`.

| Agent | Project | User (`--global`) |
| --- | --- | --- |
| `claude` (alias `claude-code`) | `.claude/skills` | `~/.claude/skills` |
| `codex` (alias `codex-cli`) | `.agents/skills` | `~/.codex/skills` |
| `cursor` | `.agents/skills` | `~/.cursor/skills` |
| `opencode` | `.agents/skills` | `~/.config/opencode/skills` |
| `gemini` (alias `gemini-cli`) | `.agents/skills` | `~/.gemini/skills` |
| `copilot` (alias `github-copilot`) | `.agents/skills` | `~/.copilot/skills` |
| `windsurf` | `.windsurf/skills` | `~/.codeium/windsurf/skills` |
| `cline`, `zed`, `agents` (alias `universal`) | `.agents/skills` | `~/.agents/skills` |

`auto` is the default: it selects every agent whose directory already exists at the chosen scope and
falls back to the vendor-neutral `agents` layout when none does. `all` selects every row. Several
agents share `.agents/skills`, so destinations are deduplicated and the receipt lists every agent
served by each one.

DeckProbe deliberately does not track the full ecosystem of agent directories. For anything outside
this table, use `--dir`, or install through the skills CLI, which maintains a much larger table:

```bash
npx skills add deckflow/deckprobe --skill deckprobe -a <agent>
```

### Receipt and overwrite policy

```json
{
  "schema_version": 2,
  "tool_version": "2.3.1",
  "status": "ok",
  "install": {
    "artifacts": ["skills"],
    "scope": "project",
    "dry_run": false,
    "force": false,
    "targets": [
      {
        "artifact": "skills",
        "name": "deckprobe",
        "agents": ["claude"],
        "directory": "./.claude/skills/deckprobe",
        "files": [{ "path": "SKILL.md", "bytes": 9069, "action": "created" }],
        "orphaned": []
      }
    ]
  }
}
```

- A file whose contents already match is reported `unchanged` and is not rewritten, so re-running
  `install` is a safe no-op.
- A skill directory DeckProbe previously wrote is recognized by a marker in its `SKILL.md` and is
  refreshed in place, so upgrading needs no `--force`.
- A `SKILL.md` without that marker belongs to somebody else. The command fails with exit `1` and
  writes nothing at all — including for other agents in the same run — until `--force` is given.
- `orphaned` lists files in the destination that this version no longer ships. They are reported,
  never deleted.
- `--dry-run` performs the same validation and produces the same receipt without writing.

Every destination is resolved and validated before anything is written, so a rejected run leaves no
half-installed tree behind -- across artifacts as well as across agents.

Exit statuses follow the table below: `1` for a refused overwrite, a missing `--dir` for
`--completions`, or an unresolvable home directory; `2` for a contradictory flag combination or a
write failure.

The skill this installs is the same content published at `github.com/deckflow/deckprobe`, so
`npx skills add deckflow/deckprobe --skill deckprobe` delivers identical bytes. The Claude Code
plugin carries the same copy plus the repository's `deckprobe-count-slides` skill, which this
command does not install.

## Exit status

| Status | Meaning |
| ---: | --- |
| `0` | Success. Unresolved targets are allowed unless `--strict` is used. |
| `1` | Invalid request or unsupported target. This includes a missing input argument. |
| `2` | Command-line syntax error or source I/O error. |
| `3` | Unsupported or unrecognized input format. |
| `4` | Malformed input or probe budget exceeded. |
| `5` | At least one requested target is unresolved and `--strict` was used. A JSON report is still written. |
| `6` | Internal parser or report-serialization failure. |

Syntax and runtime failures use the same stable, script-friendly JSON shape on standard output:

```json
{
  "schema_version": 2,
  "tool_version": "2.2.0",
  "status": "error",
  "error": {
    "code": "MALFORMED_INPUT",
    "message": "malformed input: .docx package is missing required main part word/document.xml",
    "exit_code": 4
  }
}
```

Human help and version output remain normal text for `--help` and `--version`.

## Man pages

Generate the main roff manual page from the same command model as `--help`:

```bash
deckprobe generate man > deckprobe.1
man ./deckprobe.1
```

For packaging or a local `MANPATH`, generate the main page and one page for each subcommand:

```bash
deckprobe generate man -d ./man
man -M ./man deckprobe
man -M ./man deckprobe-targets
```

The generator creates its output directory when needed and writes
`deckprobe.1`, `deckprobe-formats.1`, `deckprobe-targets.1`,
`deckprobe-generate.1`, `deckprobe-schema.1`, `deckprobe-completion.1`, and
`deckprobe-install.1`.

`deckprobe install --man` writes the same set into a conventional location and reports the result as
JSON. See [Installing agent assets](#installing-agent-assets).

### PDF access

Use `deckprobe -t encrypted,password_protected,page_tree_readable,page_count input.pdf` to distinguish encryption from a password requirement. Inspect `execution.paths` for [PDF compatibility reads](PROBE-DESIGN.md#pdf-access-evidence). Preserve missing values as unknown.
