import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

import { loadConfig } from "../src/config.js";
import { createEngine, errorCodeOf, exitCodeOf } from "../src/engine/index.js";
import { probeArgs } from "../src/engine/native.js";
import { WasmEngine } from "../src/engine/wasm.js";
import { ConfigError, ServerError } from "../src/errors.js";
import { PDF_METADATA, PDF_MINIMAL, XLSX_BASIC } from "./helpers.js";

describe("probeArgs", () => {
  it("selects slide summaries and passes optional fields without extra targets", () => {
    expect(probeArgs({ slides: "2-4", optional_targets: ["slide_count"] })).toEqual([
      "--targets=slide_summary",
      "--format-option=powerpoint.slides=2-4",
      "--optional-targets=slide_count",
    ]);
    expect(probeArgs({ slides: "1", targets: ["slide_objects"] })).toEqual([
      "--targets=slide_objects",
      "--format-option=powerpoint.slides=1",
    ]);
  });
  it("keeps profile assertions independent of extension policy", () => {
    expect(probeArgs({ input_format: "xlsx", require_extension_match: true })).toEqual([
      "--input-format=xlsx",
      "--require-extension-match",
    ]);
    expect(probeArgs({ input_format: "--strict", require_extension_match: false })).toEqual([
      "--input-format=--strict",
    ]);
  });
  it("emits nothing when nothing was asked for", () => {
    expect(probeArgs({})).toEqual([]);
  });

  it("maps every option to its documented CLI flag", () => {
    expect(
      probeArgs({
        targets: ["@summary", "page_count"],
        level: "deep",
        min_confidence: "low",
        target_confidence: { slide_count: "exact" },
        view: "values",
        budget: {
          max_physical_bytes: 1024,
          max_expanded_bytes: 2048,
          max_archive_entries: 16,
          timeout_ms: 750,
        },
      }),
    ).toEqual([
      "--targets=@summary",
      "--targets=page_count",
      "--probe-level=deep",
      "--minimum-confidence=low",
      "--target-confidence=slide_count=exact",
      "--view=values",
      "--probe-size=1024",
      "--max-expanded-bytes=2048",
      "--max-archive-entries=16",
      "--timeout-ms=750",
    ]);
  });

  it("keeps the full report view implicit, matching the CLI default", () => {
    expect(probeArgs({ view: "report" })).toEqual([]);
  });

  it("uses --long=value so a target can never be read as a flag", () => {
    expect(probeArgs({ targets: ["--strict"] })).toEqual(["--targets=--strict"]);
  });
});

describe("envelope helpers", () => {
  it("reads the code and status of an error envelope", () => {
    const envelope = { status: "error", error: { code: "MALFORMED_INPUT", exit_code: 4 } };
    expect(errorCodeOf(envelope)).toBe("MALFORMED_INPUT");
    expect(exitCodeOf(envelope)).toBe(4);
  });

  it("treats a partial report as a success", () => {
    expect(exitCodeOf({ status: "partial" })).toBe(0);
    expect(errorCodeOf({ status: "partial" })).toBeUndefined();
  });

  it("falls back to an internal status for a malformed error envelope", () => {
    expect(exitCodeOf({ status: "error" })).toBe(6);
  });
});

describe("createEngine", () => {
  it("finds the binary that ships with the dependency", async () => {
    const engine = await createEngine(loadConfig({}));
    expect(engine.kind).toBe("native");
    expect(await engine.version()).toMatch(/^deckprobe \d+\.\d+\.\d+/);
  });

  it("rejects a DECKPROBE_MCP_BIN that cannot run", async () => {
    await expect(
      createEngine(loadConfig({ DECKPROBE_MCP_BIN: "/nonexistent/deckprobe" })),
    ).rejects.toBeInstanceOf(ConfigError);
  });
});

describe("native engine", () => {
  const engine = async (env: NodeJS.ProcessEnv = {}) => createEngine(loadConfig(env));

  it("returns the report verbatim for a successful probe", async () => {
    const { exitCode, json } = await (await engine()).probe(PDF_MINIMAL, {
      targets: ["page_count"],
    });
    expect(exitCode).toBe(0);
    expect(json).toMatchObject({
      schema_version: 2,
      status: "ok",
      driver: { id: "pdf" },
      results: { "pdf.page_count": { status: "resolved", value: 1 } },
    });
  });

  it("returns the error envelope and its exit status for a rejected target", async () => {
    const { exitCode, json } = await (await engine()).probe(PDF_MINIMAL, {
      targets: ["slide_count"],
    });
    expect(exitCode).toBe(1);
    expect(errorCodeOf(json)).toBe("UNSUPPORTED_TARGET");
  });

  it("keeps batch results aligned with the inputs and confines failures", async () => {
    const outcomes = await (await engine()).probeBatch(
      [PDF_MINIMAL, "/nonexistent/report.pdf", XLSX_BASIC],
      { targets: ["@header"], view: "values" },
    );
    expect(outcomes.map((outcome) => outcome.exitCode)).toEqual([0, 2, 0]);
    expect(outcomes[0]?.json).toMatchObject({ driver: { id: "pdf" }, view: "values" });
    expect(errorCodeOf(outcomes[1]?.json)).toBe("SOURCE_IO");
    expect(outcomes[2]?.json).toMatchObject({ driver: { id: "excel" } });
  });

  it("serves the discovery commands", async () => {
    const engineInstance = await engine();
    expect((await engineInstance.formats()).json).toMatchObject({ schema_version: 2 });
    expect((await engineInstance.targets("pdf")).json).toMatchObject({ driver: "pdf" });
    expect((await engineInstance.schema()).json).toHaveProperty("$schema");
  });

  it("stops a probe that outruns the server deadline", async () => {
    // A small XLSX can finish before a one-millisecond timer fires on CI.
    // Exercise the real subprocess deadline against a predictable slow input.
    const slow = await engine({
      DECKPROBE_MCP_BIN: process.execPath,
      DECKPROBE_MCP_TIMEOUT_MS: "200",
    });
    const fixture = fileURLToPath(new URL("./fixtures/slow-engine.cjs", import.meta.url));
    await expect(slow.probe(fixture, {})).rejects.toMatchObject({
      code: "MCP_TIMEOUT",
    });
  });

  it("reports a binary that is not DeckProbe rather than guessing", async () => {
    // node answers --version successfully, so it passes the resolution check and
    // then writes something that is not a report.
    const impostor = await engine({ DECKPROBE_MCP_BIN: process.execPath });
    const failure = await impostor.probe(PDF_MINIMAL, {}).catch((error: unknown) => error);
    expect(failure).toBeInstanceOf(ServerError);
    expect((failure as ServerError).code).toBe("MCP_ENGINE_FAILURE");
  });

  it("runs concurrent probes under a one-permit semaphore", async () => {
    const serial = await engine({ DECKPROBE_MCP_MAX_CONCURRENCY: "1" });
    const outcomes = await Promise.all([
      serial.probe(PDF_MINIMAL, { targets: ["page_count"], view: "values" }),
      serial.probe(XLSX_BASIC, { targets: ["@header"], view: "values" }),
      serial.probe(PDF_MINIMAL, { targets: ["page_count"], view: "values" }),
    ]);
    expect(outcomes.map((outcome) => outcome.exitCode)).toEqual([0, 0, 0]);
  });
});

/**
 * The fallback only runs on platforms with no prebuilt binary, so nothing else
 * in the suite would reach it. It is exercised directly here, and its output is
 * compared with the native engine's, because the compact values view is derived
 * by hand rather than produced by the CLI.
 */
describe("wasm fallback engine", () => {
  const wasm = new WasmEngine();

  it("produces the same report the native engine does", async () => {
    const native = await createEngine(loadConfig({}));
    const [fromWasm, fromNative] = await Promise.all([
      wasm.probe(PDF_METADATA, { targets: ["@summary"] }),
      native.probe(PDF_METADATA, { targets: ["@summary"] }),
    ]);
    expect(fromWasm.exitCode).toBe(0);
    expect(fromWasm.json).toEqual(fromNative.json);
  });

  it("derives a values view identical to the one the CLI writes", async () => {
    const native = await createEngine(loadConfig({}));
    const request = { targets: ["@summary"], view: "values" as const };
    const [fromWasm, fromNative] = await Promise.all([
      wasm.probe(PDF_METADATA, request),
      native.probe(PDF_METADATA, request),
    ]);
    expect(fromWasm.json).toEqual(fromNative.json);
  });

  it("checks the detected profile and never silently drops a filename gate", async () => {
    const wrong = await wasm.probe(PDF_MINIMAL, { input_format: "xlsx" });
    expect(errorCodeOf(wrong.json)).toBe("INVALID_REQUEST");
    const formats = (await wasm.formats()).json as { detection?: unknown };
    const matching = await wasm.probe(PDF_MINIMAL, { require_extension_match: true });
    if (formats.detection) {
      expect(matching.exitCode).toBe(0);
    } else {
      expect(errorCodeOf(matching.json)).toBe("INVALID_REQUEST");
    }
  });

  it("returns the error envelope for a rejected target", async () => {
    const { exitCode, json } = await wasm.probe(PDF_MINIMAL, { targets: ["slide_count"] });
    expect(exitCode).toBe(1);
    expect(errorCodeOf(json)).toBe("UNSUPPORTED_TARGET");
  });

  it("keeps batch results aligned with the inputs", async () => {
    const outcomes = await wasm.probeBatch([PDF_MINIMAL, XLSX_BASIC], { targets: ["@header"] });
    expect(outcomes.map((outcome) => outcome.exitCode)).toEqual([0, 0]);
  });

  it("serves the discovery commands", async () => {
    expect((await wasm.formats()).json).toMatchObject({ schema_version: 2 });
    expect((await wasm.targets("pdf")).json).toMatchObject({ driver: "pdf" });
    expect((await wasm.schema()).json).toHaveProperty("$schema");
  });
});
