export type ProbeLevel = "header" | "metadata" | "deep";
export type Confidence = "low" | "medium" | "high" | "exact";
export type ProbeView = "report" | "values";

export interface Budget {
  max_physical_bytes?: number | undefined;
  max_expanded_bytes?: number | undefined;
  max_archive_entries?: number | undefined;
  timeout_ms?: number | undefined;
}

/**
 * One probe request, in the same snake_case the tool inputs and the report use.
 * Every field maps to exactly one CLI option; nothing else reaches the engine.
 */
export interface ProbeRequest {
  targets?: string[] | undefined;
  slides?: string | undefined;
  input_format?: string | undefined;
  require_extension_match?: boolean | undefined;
  optional_targets?: string[] | undefined;
  level?: ProbeLevel | undefined;
  min_confidence?: Confidence | undefined;
  target_confidence?: Record<string, Confidence> | undefined;
  view?: ProbeView | undefined;
  budget?: Budget | undefined;
}

/**
 * What the engine produced for one input: the JSON value verbatim, plus the
 * status that decides whether it is a report or an error envelope.
 */
export interface EngineOutcome {
  /** DeckProbe exit status: 0 on success, 1-6 on failure. */
  exitCode: number;
  /** A schema-v2 report, a values view, a discovery report, or an error envelope. */
  json: unknown;
}

export interface Engine {
  readonly kind: "native" | "wasm";
  /** Human-readable engine location, for the startup line on stderr. */
  readonly description: string;
  version(): Promise<string>;
  probe(path: string, request: ProbeRequest): Promise<EngineOutcome>;
  probeBatch(paths: readonly string[], request: ProbeRequest): Promise<EngineOutcome[]>;
  formats(): Promise<EngineOutcome>;
  targets(format: string): Promise<EngineOutcome>;
  schema(): Promise<EngineOutcome>;
}

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** The `error.code` of an engine envelope, or undefined when the value is not one. */
export function errorCodeOf(json: unknown): string | undefined {
  if (!isRecord(json) || json.status !== "error" || !isRecord(json.error)) return undefined;
  return typeof json.error.code === "string" ? json.error.code : undefined;
}

/**
 * The exit status an envelope stands for. Used by the JSONL path, where the
 * process exits with the highest record status and per-record statuses have to
 * come from the records themselves.
 */
export function exitCodeOf(json: unknown): number {
  if (!isRecord(json) || json.status !== "error") return 0;
  const code = isRecord(json.error) ? json.error.exit_code : undefined;
  return typeof code === "number" ? code : 6;
}
