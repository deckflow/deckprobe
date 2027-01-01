import { ServerError } from "../errors.js";
import type { Engine, EngineOutcome, ProbeRequest } from "./types.js";
import { exitCodeOf, isRecord } from "./types.js";

type DeckProbeSdk = typeof import("deckprobe");

/**
 * Fallback engine for platforms with no prebuilt DeckProbe binary. It runs the
 * same Rust engine compiled to WebAssembly, in this process, so `npx` works
 * anywhere Node does.
 *
 * Two differences from the native path are unavoidable and are why this is the
 * fallback rather than the default: the whole file is held in memory, and the
 * server deadline cannot interrupt a probe already inside WebAssembly — only
 * the engine's own `timeout_ms` budget bounds it.
 */
export class WasmEngine implements Engine {
  readonly kind = "wasm" as const;
  readonly description = "bundled WebAssembly engine (no prebuilt binary for this platform)";

  #sdk: Promise<DeckProbeSdk> | undefined;

  #load(): Promise<DeckProbeSdk> {
    this.#sdk ??= import("deckprobe").catch((error: unknown) => {
      this.#sdk = undefined;
      throw new ServerError(
        "MCP_ENGINE_FAILURE",
        `the WebAssembly engine could not be loaded: ${error instanceof Error ? error.message : String(error)}`,
      );
    });
    return this.#sdk;
  }

  async version(): Promise<string> {
    const sdk = await this.#load();
    return `deckprobe ${await sdk.version()}`;
  }

  async probe(path: string, request: ProbeRequest): Promise<EngineOutcome> {
    const sdk = await this.#load();
    let report: unknown;
    try {
      // Older SDKs ignore unknown options. Never silently drop a requested check.
      if (request.require_extension_match && !("detection" in (await sdk.formats()))) {
        return {
          exitCode: 1,
          json: {
            schema_version: 2,
            tool_version: await sdk.version(),
            status: "error",
            error: {
              code: "INVALID_REQUEST",
              exit_code: 1,
              message:
                "require_extension_match needs a content-first engine. Set DECKPROBE_MCP_BIN to a compatible build.",
            },
          },
        };
      }
      report = await sdk.probeFile(path, sdkOptions(request));
    } catch (error) {
      throw new ServerError(
        "MCP_ENGINE_FAILURE",
        `the WebAssembly engine failed on ${path}: ${error instanceof Error ? error.message : String(error)}`,
      );
    }
    const exitCode = exitCodeOf(report);
    const json = exitCode === 0 && request.view === "values" ? valuesView(report) : report;
    return { exitCode, json };
  }

  async probeBatch(paths: readonly string[], request: ProbeRequest): Promise<EngineOutcome[]> {
    const outcomes: EngineOutcome[] = [];
    for (const path of paths) outcomes.push(await this.probe(path, request));
    return outcomes;
  }

  async formats(): Promise<EngineOutcome> {
    const sdk = await this.#load();
    return wrap(await sdk.formats());
  }

  async targets(format: string): Promise<EngineOutcome> {
    const sdk = await this.#load();
    return wrap(await sdk.targets(format));
  }

  async schema(): Promise<EngineOutcome> {
    const sdk = await this.#load();
    return wrap(await sdk.schema());
  }
}

function wrap(json: unknown): EngineOutcome {
  return { exitCode: exitCodeOf(json), json };
}

function sdkOptions(request: ProbeRequest): Parameters<DeckProbeSdk["probeFile"]>[1] {
  const budget = request.budget;
  return {
    ...(request.slides
      ? { targets: ["slide_summary"], formatOptions: { "powerpoint.slides": request.slides } }
      : {}),
    ...(request.targets ? { targets: request.targets } : {}),
    ...(request.optional_targets ? { optionalTargets: request.optional_targets } : {}),
    ...(request.input_format ? { inputFormat: request.input_format } : {}),
    ...(request.require_extension_match ? { requireExtensionMatch: true } : {}),
    ...(request.level ? { level: request.level } : {}),
    ...(request.min_confidence ? { minimumConfidence: request.min_confidence } : {}),
    ...(request.target_confidence ? { targetConfidence: request.target_confidence } : {}),
    ...(budget
      ? {
          budget: {
            ...(budget.max_physical_bytes !== undefined
              ? { maxPhysicalBytes: budget.max_physical_bytes }
              : {}),
            ...(budget.max_expanded_bytes !== undefined
              ? { maxExpandedBytes: budget.max_expanded_bytes }
              : {}),
            ...(budget.max_archive_entries !== undefined
              ? { maxArchiveEntries: budget.max_archive_entries }
              : {}),
            ...(budget.timeout_ms !== undefined ? { timeoutMs: budget.timeout_ms } : {}),
          },
        }
      : {}),
  };
}

/**
 * The SDK always resolves the full evidence report — `--view values` is a CLI
 * flag with no SDK equivalent — so the compact envelope is derived here, field
 * for field with what the CLI writes.
 */
function valuesView(report: unknown): unknown {
  if (!isRecord(report)) return report;

  const values: Record<string, unknown> = {};
  const results = isRecord(report.results) ? report.results : {};
  for (const [target, evidence] of Object.entries(results)) {
    if (isRecord(evidence) && "value" in evidence) values[target] = evidence.value;
  }

  const execution = isRecord(report.execution) ? report.execution : {};
  return {
    schema_version: report.schema_version,
    tool_version: report.tool_version,
    status: report.status,
    input: report.input,
    driver: report.driver,
    values,
    unresolved_targets: execution.unresolved_targets ?? [],
    piggyback_targets: execution.piggyback_targets ?? [],
    diagnostics: report.diagnostics ?? [],
    view: "values",
  };
}
