export type ProbeLevel = "header" | "metadata" | "deep";
export type Confidence = "none" | "low" | "medium" | "high" | "exact";
/**
 * Where the probed bytes came from, as reported in `input.source_kind`.
 *
 * The built-in values are listed so they narrow in a `switch` or comparison,
 * while the trailing `(string & {})` keeps a custom {@link ProbeCallOptions.sourceKind}
 * assignable without widening the union to plain `string`.
 */
export type SourceKind =
  | "browser_bytes"
  | "node_bytes"
  | "local_file"
  | "stdin"
  | "jsonl_bytes"
  // eslint-disable-next-line @typescript-eslint/ban-types
  | (string & {});

/**
 * Compile-time guard for {@link SourceKind}.
 *
 * `node-smoke.mjs` and `browser-smoke.mjs` assert these exact strings at
 * runtime, so narrowing the union again -- as an earlier release did, declaring
 * only `"browser_bytes"` -- would republish types that reject a valid Node or
 * file report. `npm run check` fails if that happens.
 */
type AssertSourceKind<T extends SourceKind> = T;
type _RuntimeSourceKinds = AssertSourceKind<
  "browser_bytes" | "node_bytes" | "local_file"
>;

export type TargetStatus =
  | "resolved"
  | "estimated"
  | "planned"
  | "unknown"
  | "unsupported"
  | "invalid"
  | "budget_exceeded"
  | "failed";

export interface BudgetOverrides {
  maxPhysicalBytes?: number;
  maxExpandedBytes?: number;
  maxArchiveEntries?: number;
  timeoutMs?: number;
}

/**
 * Options accepted by `probe()` and `probeFile()`.
 *
 * Note there is no `view` option. `--view values` is a CLI flag; the SDK always
 * resolves the full evidence report, so a values report is never returned here.
 * See {@link ValuesReport} if you are consuming CLI output instead.
 */
export interface ProbeOptions {
  targets?: string[];
  optionalTargets?: string[];
  level?: ProbeLevel;
  minimumConfidence?: Confidence;
  targetConfidence?: Record<string, Confidence>;
  allowPiggyback?: boolean;
  formatOptions?: Record<string, string>;
  /** Assert a driver or profile after reading the bytes. */
  inputFormat?: string;
  /** Fail if the supplied display name has no compatible suffix. */
  requireExtensionMatch?: boolean;
  planOnly?: boolean;
  telemetry?: boolean;
  budget?: BudgetOverrides;
}

export interface ProbeCallOptions extends ProbeOptions {
  /** Optional display name. Defaults to File.name for File inputs and "input" for bytes. */
  name?: string;
  /**
   * Value reported as `input.source_kind`. Defaults to `browser_bytes` in the
   * browser and `node_bytes` under Node; `probeFile()` reports `local_file`.
   * Set it when bytes reached you some other way and the report should say so.
   */
  sourceKind?: SourceKind;
}

/** Node's `Buffer` is a `Uint8Array`, so it is accepted wherever bytes are. */
export type ProbeInput = File | Blob | ArrayBuffer | Uint8Array;

export interface Evidence {
  target: string;
  status: TargetStatus;
  value?: unknown;
  confidence: Confidence;
  confidence_score: number;
  path: string;
  source: string;
}

export interface CostSnapshot {
  physical_bytes_read: number;
  expanded_bytes: number;
  random_reads: number;
  elapsed_ms?: number;
}

export interface Diagnostic {
  level: string;
  code: string;
  message: string;
}

export interface ProbeReport {
  schema_version: 2;
  tool_version: string;
  status: "ok" | "partial";
  input: {
    display_name: string;
    source_kind: SourceKind;
    file_size: number;
  };
  driver: {
    id: string;
    profile: string;
  };
  results: Record<string, Evidence>;
  execution: {
    probe_level: ProbeLevel;
    paths: string[];
    estimated_cost: number;
    actual_cost: CostSnapshot;
    unresolved_targets: string[];
    piggyback_targets?: string[];
  };
  diagnostics: Diagnostic[];
}

export interface ErrorReport {
  schema_version: 2;
  tool_version: string;
  status: "error";
  /** Present on JSONL record failures when the original record supplied these fields. */
  input?: {
    id?: unknown;
    path?: string;
  };
  error: {
    code: string;
    message: string;
    exit_code: number;
  };
}

/**
 * The compact envelope the **CLI** writes under `--view values`.
 *
 * This is deliberately not part of {@link ProbeResult}: the SDK has no `view`
 * option, so `probe()` and `probeFile()` cannot return this shape, and putting
 * it in the union would force every consumer to narrow against a variant that
 * can never occur. It is exported for programs that parse
 * `deckprobe --view values` output.
 *
 * Note the shape difference from {@link ProbeReport}: `unresolved_targets` is
 * top level here rather than nested under `execution`.
 */
export interface ValuesReport {
  schema_version: 2;
  tool_version: string;
  status: "ok" | "partial";
  view: "values";
  input: {
    display_name: string;
    source_kind: SourceKind;
    file_size: number;
  };
  driver: {
    id: string;
    profile: string;
  };
  /** Keyed by canonical target name, even when requested by a short alias. */
  values: Record<string, unknown>;
  unresolved_targets: string[];
  piggyback_targets?: string[];
  diagnostics: Diagnostic[];
}

/** What `probe()` and `probeFile()` resolve to. See {@link ValuesReport} for CLI `--view values`. */
export type ProbeResult = ProbeReport | ErrorReport;

export interface FormatsReport {
  schema_version: 2;
  tool_version: string;
  status: "ok";
  detection?: {
    policy: "content_first";
    extension_required: boolean;
    extension_diagnostics: string[];
    conflicting_roots: "reject";
  };
  formats: Array<{
    driver: string;
    profiles: string[];
    support: string;
  }>;
}

export interface TargetSpecReport {
  id: string;
  description: string;
  value_type: string;
  scope: "common" | "office" | "format";
  min_level: ProbeLevel;
  aliases: string[];
  schema: Record<string, unknown>;
  query_scope?: "document" | "content" | "object";
  explicit_only?: boolean;
  required_options?: string[];
  example_args?: string[];
  cost_class: "low" | "moderate" | "high";
  /** Whether the selected format has an execution path for this catalog target. */
  applicable: boolean;
  /** Probe levels at which the selected format can execute this target. */
  supported_levels: ProbeLevel[];
  selectors: string[];
}

export interface TargetsReport {
  schema_version: 2;
  tool_version: string;
  status: "ok";
  driver: string;
  profile: string;
  targets: TargetSpecReport[];
  selector_expansions: Record<string, Record<ProbeLevel, string[]>>;
  format_options: unknown[];
}

/**
 * Value of `powerpoint.slide_objects`, an explicit-only target: request it with
 * `targets: ["powerpoint.slide_objects"]` and
 * `formatOptions: { "powerpoint.slides": "2" | "2-4" | "all" }`.
 *
 * ```ts
 * const value = report.results["powerpoint.slide_objects"]?.value as SlideObjectsValue;
 * ```
 *
 * Objects are slide-local: placeholders inherit only their transform from the
 * layout or master, and layout or master artwork is not listed.
 */
export interface SlideObjectsValue {
  scope: "slide-local";
  units: { position: "emu"; rotation: "degrees_clockwise" };
  slide_size: { width: number; height: number } | null;
  slide_count: number;
  selection: {
    requested: string;
    indexes: number[];
    /** The part of a requested range beyond the last slide. */
    unavailable: { from: number; to: number } | null;
  };
  limits: { max_objects: number; max_depth: number; max_output_bytes: number; text_preview_chars: number };
  /** One record per index in `selection.indexes`. */
  slides: SlideObjectsSlide[];
  /** False when a selected slide, its objects, or their references could not be listed in full. */
  complete: boolean;
  issues: SlideObjectsIssue[];
}

/** Per-slide counts from powerpoint.slide_summary. Incomplete rows omit counts. */
export interface SlideSummaryValue extends Pick<SlideObjectsValue, "scope" | "slide_count" | "selection" | "complete" | "issues"> {
  limits: { max_objects: number; max_depth: number; max_output_bytes?: number; text_preview_chars?: number };
  slides: Array<Pick<SlideObjectsSlide, "index" | "slide_id" | "part" | "hidden"> & (
    | { complete: false }
    | { complete: true; object_count: number; image_count: number; table_count: number; chart_count: number; by_kind: Record<string, number> }
  )>;
}

export interface SlideObjectsSlide {
  /** One-based position in presentation order. */
  index: number;
  slide_id: string | null;
  part: string | null;
  hidden: boolean | null;
  layout_part: string | null;
  object_count: number;
  /** Document order: a parent precedes its children. */
  objects: SlideObject[];
  complete: boolean;
}

export type SlideObjectKind =
  | "shape"
  | "picture"
  | "media"
  | "group"
  | "connector"
  | "table"
  | "chart"
  | "diagram"
  | "ole_object"
  | "content_part"
  | "unknown";

export interface SlideObject {
  /** `<part>#<cNvPr id>`; repeats get `~2`, `~3`, and a missing ID `#~<ordinal>`. */
  key: string;
  shape_id: string | null;
  name: string | null;
  kind: SlideObjectKind;
  parent_key: string | null;
  /** Paint order among siblings, back to front, starting at 0. */
  z_order: number;
  depth: number;
  hidden: boolean;
  placeholder: { type: string; index: number | null } | null;
  has_text: boolean;
  text_preview?: string;
  text_truncated?: boolean;
  geometry: SlideObjectGeometry | null;
  /** Why `geometry` is null. */
  geometry_unresolved?: string;
  /** A group's child coordinate space (`a:chOff`, `a:chExt`). */
  child_space?: { x: number; y: number; width: number; height: number };
  /** `a:graphicData/@uri` of a graphic frame DeckProbe does not classify. */
  graphic_uri?: string;
  /** Local name of an unrecognised drawing element. */
  element?: string;
  /** At most 64; then `refs_truncated` is set. */
  refs: SlideObjectReference[];
  refs_truncated?: true;
  duplicate_id?: true;
  missing_id?: true;
}

export interface SlideObjectGeometry {
  x: number;
  y: number;
  width: number;
  height: number;
  rotation: number;
  flip: { horizontal: boolean; vertical: boolean };
  /** `slide`, or `group`: in the parent group's `child_space`. */
  space: "slide" | "group";
  /** Where the transform was authored. */
  source: "slide" | "layout" | "master";
}

export interface SlideObjectReference {
  rel_id: string;
  /** The relationship attribute, such as `embed`, `link`, or `id`. */
  attribute: string;
  /** Last segment of the relationship type, such as `image` or `chart`. */
  role: string | null;
  /** Resolved internal part; never read. */
  part: string | null;
  /** External target URI; never fetched. */
  target: string | null;
  external: boolean;
  /** The relationship or its internal part does not exist. */
  missing: boolean;
}

export interface SlideObjectsIssue {
  code:
    | "budget_exceeded"
    | "not_scanned"
    | "missing_relationship"
    | "missing_slide_part"
    | "unreadable_part"
    | "malformed_xml"
    | "node_limit"
    | "object_limit"
    | "depth_limit"
    | "missing_part"
    | "output_limit"
    | "issue_limit";
  message: string;
  slide_index?: number;
  part?: string;
}

/**
 * Value of `powerpoint.slide_motion`, an explicit-only target taking the same
 * `formatOptions: { "powerpoint.slides": ... }` as `powerpoint.slide_objects`.
 * Keys join to {@link SlideObject.key}. Values are reported as stored; no
 * timeline is evaluated.
 */
export interface SlideMotionValue {
  scope: "slide-local";
  slide_count: number;
  selection: SlideObjectsValue["selection"];
  limits: { max_time_nodes: number; max_depth: number; max_output_bytes: number };
  slides: SlideMotionSlide[];
  complete: boolean;
  issues: SlideObjectsIssue[];
}

export interface SlideMotionSlide {
  index: number;
  slide_id: string | null;
  part: string | null;
  hidden: boolean | null;
  transition: SlideTransition | null;
  timing: {
    nodes: TimeNode[];
    references: MotionReference[];
    /** Timing elements DeckProbe does not model, counted by name. */
    unhandled: Record<string, number>;
  } | null;
  builds: SlideBuild[];
  /** A fully read slide with no transition, timing nodes, unmodelled timing elements or builds. */
  static: boolean;
  complete: boolean;
}

/** `null` fields were omitted in the file. */
export interface SlideTransition {
  effect: string | null;
  effect_namespace: string | null;
  effect_attributes: Record<string, string> | null;
  speed: string | null;
  duration_ms: number | null;
  advance_on_click: boolean | null;
  advance_after_ms: number | null;
  sound: boolean;
}

export interface TimeCondition {
  /** Milliseconds or `indefinite`, as written. */
  delay: string | null;
  event: string | null;
  trigger: { target_kind: string; shape_id: string | null; key: string | null } | null;
  time_node: string | null;
  runtime_node: string | null;
}

export interface TimeNode {
  /** One-based position in XML order. */
  order: number;
  id: string | null;
  kind: string;
  parent: number | null;
  /** `order` of the effect (node with a preset class) this node belongs to. */
  effect: number | null;
  node_type: string | null;
  preset: { class: string; id: number | null; subtype: number | null } | null;
  group_id: string | null;
  duration: string | null;
  repeat_count: string | null;
  fill: string | null;
  start_conditions: TimeCondition[];
  end_conditions: TimeCondition[];
  previous_conditions: TimeCondition[];
  next_conditions: TimeCondition[];
  iterate: Record<string, string> | null;
  attributes: Record<string, string>;
}

export interface MotionReference {
  /** `target` is animated; `trigger` starts or ends a node. */
  role: "target" | "trigger";
  condition: "start" | "end" | "previous" | "next" | null;
  node: number;
  node_id: string | null;
  node_kind: string;
  effect: number | null;
  target_kind: "shape" | "ink" | "slide" | "sound" | "unknown";
  shape_id: string | null;
  key: string | null;
  sub:
    | { type: "paragraphs" | "characters"; start: number | null; end: number | null }
    | { type: "graphic"; element: string | null; attributes: Record<string, string> | null }
    | { type: "sub_shape"; shape_id: string | null }
    | { type: "ole_chart"; attributes: Record<string, string> }
    | { type: "text" | "background" }
    | { type: "unknown"; element: string }
    | null;
  /** No object on the slide has this ID. */
  dangling: boolean;
}

export interface SlideBuild {
  kind: string;
  shape_id: string | null;
  key: string | null;
  group_id: string | null;
  attributes: Record<string, string>;
  /** For example `bldAsOne` or `bldSub` under `bldGraphic`. */
  children: { element: string; attributes: Record<string, string> }[];
  dangling: boolean;
}

/** A relationship reference, as in {@link SlideObjectReference}. */
export type OfficeReference = SlideObjectReference;

export type DrawingKind =
  | "picture"
  | "shape"
  | "group"
  | "connector"
  | "chart"
  | "diagram"
  | "table"
  | "canvas"
  | "content_part"
  | "unknown";

export interface DrawingIssue {
  code:
    | "budget_exceeded"
    | "not_scanned"
    | "missing_relationship"
    | "missing_part"
    | "unreadable_part"
    | "malformed_xml"
    | "node_limit"
    | "placement_limit"
    | "unsupported_representation"
    | "unexpected_part"
    | "output_limit"
    | "issue_limit";
  message: string;
  part?: string;
}

interface DrawingPlacementBase {
  /** `<part>#<ordinal>`: stable for an unchanged file; native IDs may repeat. */
  key: string;
  ordinal: number;
  native_id: string | null;
  name: string | null;
  hidden: boolean;
  kind: DrawingKind;
  graphic_uri?: string;
  element?: string | null;
  refs: OfficeReference[];
  refs_truncated?: true;
}

export interface WordDrawingAxis {
  relative_from: string | null;
  /** EMU, when the file gives an offset. */
  offset: number | null;
  align: string | null;
}

export interface WordDrawingPlacement extends DrawingPlacementBase {
  /** The drawing this one sits in, such as a text box holding a picture. */
  container_key: string | null;
  story: "body" | "header" | "footer";
  part: string;
  has_description: boolean;
  placement: "inline" | "floating" | "unknown";
  extent: { width: number; height: number } | null;
  /** Declared position only; no page or layout is inferred. `null` fields were omitted. */
  floating: {
    horizontal: WordDrawingAxis | null;
    vertical: WordDrawingAxis | null;
    simple_position: { x: number; y: number } | null;
    behind_text: boolean | null;
    layer_order: number | null;
    allow_overlap: boolean | null;
    layout_in_cell: boolean | null;
    locked: boolean | null;
    wrap: "square" | "tight" | "through" | "top_and_bottom" | "none" | "unknown" | null;
  } | null;
}

/**
 * Value of `word.drawing_objects`, an explicit-only target. The body is read
 * by default; `formatOptions: { "word.stories": "body,headers,footers" | "all" }`
 * adds headers and footers.
 */
export interface WordDrawingObjectsValue {
  scope: "drawing-placements";
  units: { extent: "emu"; offset: "emu" };
  stories: {
    requested: string;
    parts: { story: "body" | "header" | "footer"; part: string; placement_count: number; vml_count: number; complete: boolean }[];
  };
  limits: { max_placements: number; max_output_bytes: number };
  placements: WordDrawingPlacement[];
  complete: boolean;
  issues: DrawingIssue[];
}

/** As stored: integers, or the text of a value such as a universal measure (`"1in"`). */
export interface ExcelCellMarker {
  /** Zero-based. */
  column: number | string | null;
  /** EMU. */
  column_offset: number | string | null;
  row: number | string | null;
  row_offset: number | string | null;
}

export interface ExcelDrawingPlacement extends DrawingPlacementBase {
  sheet: { index: number; name: string | null; part: string };
  drawing_part: string;
  anchor: {
    type: "two_cell" | "one_cell" | "absolute";
    edit_as: string | null;
    from: ExcelCellMarker | null;
    to: ExcelCellMarker | null;
    position: { x: number; y: number } | null;
    extent: { width: number; height: number } | null;
  };
}

/**
 * Value of `excel.drawing_objects`, an explicit-only target requiring
 * `formatOptions: { "excel.sheet": "2" | "Sales" | "name:2024" | "all" }`.
 */
export interface ExcelDrawingObjectsValue {
  scope: "drawing-placements";
  units: { offset: "emu"; extent: "emu"; cell_index: "zero_based" };
  /** `null` when the workbook part could not be read. */
  sheet_count: number | null;
  selection: {
    requested: string;
    sheets: {
      index: number;
      name: string | null;
      state: string | null;
      part: string | null;
      drawing_parts: string[];
      legacy_drawing_parts: string[];
      placement_count: number;
      complete: boolean;
    }[];
    unavailable: { index?: number; name?: string } | null;
  };
  limits: { max_placements: number; max_output_bytes: number };
  placements: ExcelDrawingPlacement[];
  complete: boolean;
  issues: DrawingIssue[];
}
