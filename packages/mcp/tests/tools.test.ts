import { copyFileSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { afterAll, beforeAll, describe, expect, it } from "vitest";

import {
  type ConnectedClient,
  connect,
  PDF_METADATA,
  PDF_MINIMAL,
  structured,
  textOf,
  XLSX_BASIC,
} from "./helpers.js";

const scratch = mkdtempSync(join(tmpdir(), "deckprobe-mcp-"));

/** A workbook wearing a .docx extension exercises the active engine’s detection policy. */
const RENAMED = join(scratch, "renamed.docx");
copyFileSync(XLSX_BASIC, RENAMED);

const TRUNCATED = join(scratch, "truncated.pdf");
writeFileSync(TRUNCATED, "%PDF-1.7\nnot really a pdf\n");

let connection: ConnectedClient;

beforeAll(async () => {
  connection = await connect({ DECKPROBE_MCP_BIN: process.env.DECKPROBE_MCP_BIN });
});
afterAll(async () => {
  await connection.close();
});

const call = (name: string, args: Record<string, unknown> = {}) =>
  connection.client.callTool({ name, arguments: args });

describe("registration", () => {
  it("exposes exactly the four documented tools, all read-only", async () => {
    const { tools } = await connection.client.listTools();
    expect(tools.map((tool) => tool.name).sort()).toEqual([
      "list_formats",
      "list_targets",
      "probe",
      "probe_batch",
    ]);
    for (const tool of tools) {
      expect(tool.annotations?.readOnlyHint).toBe(true);
      expect(tool.annotations?.openWorldHint).toBe(false);
    }
  });

  it("teaches the report vocabulary through the server instructions", () => {
    const instructions = connection.client.getInstructions() ?? "";
    expect(instructions).toContain("partial");
    expect(instructions).toContain("list_targets");
    expect(instructions).toContain("confidence_score");
  });
});

describe("probe", () => {
  it("returns the report envelope for a resolvable target", async () => {
    const result = await call("probe", { path: PDF_MINIMAL, targets: ["page_count"] });
    expect(result.isError).toBeFalsy();
    expect(structured(result)).toMatchObject({
      schema_version: 2,
      status: "ok",
      results: { "pdf.page_count": { status: "resolved", value: 1, confidence: "exact" } },
    });
  });

  it("returns the compact map for the values view", async () => {
    const result = await call("probe", {
      path: PDF_METADATA,
      targets: ["@summary"],
      view: "values",
    });
    const report = structured(result);
    expect(report.view).toBe("values");
    expect(report).not.toHaveProperty("results");
    expect(report.values).toMatchObject({ "document.format": "pdf" });
  });

  it("treats an unresolved target as a partial success, not an error", async () => {
    const result = await call("probe", { path: PDF_MINIMAL, targets: ["title", "page_count"] });
    expect(result.isError).toBeFalsy();
    const report = structured(result);
    expect(report.status).toBe("partial");
    expect(report.execution).toMatchObject({ unresolved_targets: ["document.title"] });
  });

  it("forwards a per-target confidence override", async () => {
    const result = await call("probe", {
      path: PDF_MINIMAL,
      targets: ["page_count"],
      target_confidence: { page_count: "exact" },
      view: "values",
    });
    expect(structured(result).values).toMatchObject({ "pdf.page_count": 1 });
  });

  it("reports a rejected target with advice about list_targets", async () => {
    const result = await call("probe", { path: PDF_MINIMAL, targets: ["slide_count"] });
    expect(result.isError).toBe(true);
    expect(structured(result)).toMatchObject({
      status: "error",
      error: { code: "UNSUPPORTED_TARGET", exit_code: 1 },
    });
    expect(textOf(result)).toContain("list_targets");
  });

  it("handles a renamed workbook according to the advertised detection policy", async () => {
    const formats = structured(await call("list_formats", {}));
    const result = await call("probe", { path: RENAMED, targets: ["@header"] });
    if (formats.detection) {
      expect(result.isError).toBeFalsy();
      expect(structured(result)).toMatchObject({
        driver: { profile: "xlsx" },
        diagnostics: [{ code: "EXTENSION_MISMATCH" }],
        results: { "document.extension_matches": { value: false } },
      });
    } else {
      // The pinned npm engine predates content-first detection.
      expect(result.isError).toBe(true);
      expect(structured(result)).toMatchObject({ error: { code: "MALFORMED_INPUT" } });
    }
  });

  it("asserts the format of a document without forcing a parser", async () => {
    const result = await call("probe", { path: PDF_MINIMAL, input_format: "xlsx" });
    expect(result.isError).toBe(true);
    expect(structured(result)).toMatchObject({ error: { code: "INVALID_REQUEST" } });
  });

  it("applies a name check to each file of a batch on compatible engines", async () => {
    if (!structured(await call("list_formats", {})).detection) return;
    const result = await call("probe_batch", {
      paths: [RENAMED, XLSX_BASIC],
      input_format: "xlsx",
      require_extension_match: true,
      targets: ["sheet_count"],
    });
    expect(structured(result)).toMatchObject({
      reports: [
        { report: { error: { code: "INVALID_REQUEST" } } },
        { report: { driver: { profile: "xlsx" }, values: { "excel.sheet_count": 3 } } },
      ],
    });
  });

  it("reports a damaged document", async () => {
    const result = await call("probe", { path: TRUNCATED, targets: ["page_count"] });
    expect(result.isError).toBe(true);
    expect(structured(result).status).toBe("error");
  });

  it("rejects a missing file before spawning the engine", async () => {
    const result = await call("probe", { path: join(scratch, "absent.pdf") });
    expect(result.isError).toBe(true);
    expect(structured(result)).toMatchObject({
      error: { code: "MCP_INVALID_PATH", origin: "mcp-server" },
    });
  });

  it("rejects a directory with advice about probe_batch", async () => {
    const result = await call("probe", { path: scratch });
    expect(result.isError).toBe(true);
    expect(structured(result)).toMatchObject({ error: { code: "MCP_INVALID_PATH" } });
    expect(textOf(result)).toContain("probe_batch");
  });

  it("rejects an unknown format with advice about list_formats", async () => {
    const notes = join(scratch, "notes.txt");
    writeFileSync(notes, "plain text");
    const result = await call("probe", { path: notes });
    expect(result.isError).toBe(true);
    expect(structured(result)).toMatchObject({ error: { code: "UNSUPPORTED_FORMAT" } });
    expect(textOf(result)).toContain("list_formats");
  });

  it("surfaces an exhausted budget as advice to raise it", async () => {
    const result = await call("probe", {
      path: XLSX_BASIC,
      targets: ["@all"],
      level: "deep",
      budget: { max_physical_bytes: 1024 },
    });
    expect(result.isError).toBe(true);
    expect(structured(result)).toMatchObject({ error: { code: "BUDGET_EXCEEDED" } });
    expect(textOf(result)).toContain("max_physical_bytes");
  });
});

describe("probe_batch", () => {
  it("answers in input order and confines a per-file failure", async () => {
    const missing = join(scratch, "gone.pdf");
    const result = await call("probe_batch", {
      paths: [PDF_MINIMAL, missing, XLSX_BASIC],
      targets: ["@header"],
    });

    expect(result.isError).toBeFalsy();
    const reports = structured(result).reports as Array<{ path: string; report: unknown }>;
    expect(reports.map((entry) => entry.path)).toEqual([PDF_MINIMAL, missing, XLSX_BASIC]);
    expect(reports[0]?.report).toMatchObject({ status: "ok", driver: { id: "pdf" } });
    expect(reports[1]?.report).toMatchObject({ error: { code: "MCP_INVALID_PATH" } });
    expect(reports[2]?.report).toMatchObject({ status: "ok", driver: { id: "excel" } });
    expect(textOf(result)).toContain("1 of 3 file(s) failed");
  });

  it("defaults to the values view", async () => {
    const result = await call("probe_batch", { paths: [PDF_MINIMAL], targets: ["@header"] });
    const reports = structured(result).reports as Array<{ report: { view?: string } }>;
    expect(reports[0]?.report.view).toBe("values");
  });

  it("honours an explicit report view", async () => {
    const result = await call("probe_batch", {
      paths: [PDF_MINIMAL],
      targets: ["page_count"],
      view: "report",
    });
    const reports = structured(result).reports as Array<{ report: { results?: object } }>;
    expect(reports[0]?.report.results).toHaveProperty("pdf.page_count");
  });

  it("still answers when every path is rejected", async () => {
    const result = await call("probe_batch", { paths: [join(scratch, "none.pdf")] });
    const reports = structured(result).reports as Array<{ report: { status: string } }>;
    expect(reports).toHaveLength(1);
    expect(reports[0]?.report.status).toBe("error");
  });

  it("refuses a batch larger than the configured cap", async () => {
    const capped = await connect({ DECKPROBE_MCP_MAX_BATCH: "2" });
    try {
      const result = await capped.client.callTool({
        name: "probe_batch",
        arguments: { paths: [PDF_MINIMAL, PDF_MINIMAL, PDF_MINIMAL] },
      });
      expect(result.isError).toBe(true);
      expect(textOf(result)).toContain("<=2 items");
    } finally {
      await capped.close();
    }
  });
});

describe("discovery", () => {
  it("lists the supported drivers", async () => {
    const result = await call("list_formats");
    expect(result.isError).toBeFalsy();
    expect(JSON.stringify(structured(result))).toContain("pdf");
  });

  it("returns a compact catalogue by default", async () => {
    const result = await call("list_targets", { format: "pptx" });
    const report = structured(result);
    expect(report.detail).toBe("compact");
    expect(report).not.toHaveProperty("selector_expansions");

    const targets = report.targets as Array<Record<string, unknown>>;
    const slideCount = targets.find((target) => target.id === "powerpoint.slide_count");
    expect(slideCount).toMatchObject({ aliases: ["slide_count"], min_level: "metadata" });
    expect(slideCount).not.toHaveProperty("schema");
  });

  it("returns the engine report verbatim on request", async () => {
    const result = await call("list_targets", { format: "pptx", detail: "full" });
    const report = structured(result);
    expect(report).toHaveProperty("selector_expansions");
    expect(report).not.toHaveProperty("detail");
  });

  it("passes an unknown format through as an engine error", async () => {
    const result = await call("list_targets", { format: "rtf" });
    expect(result.isError).toBe(true);
    expect(structured(result).status).toBe("error");
  });

  it("serves the bundled report schema as a resource", async () => {
    const { resources } = await connection.client.listResources();
    expect(resources.map((resource) => resource.uri)).toContain("deckprobe://schema");

    const read = await connection.client.readResource({ uri: "deckprobe://schema" });
    const body = JSON.parse(String(read.contents[0]?.text));
    expect(body).toHaveProperty("$schema");
  });
});

describe("root allow-list", () => {
  it("reads a file inside an allowed root", async () => {
    const allowed = await connect({ DECKPROBE_MCP_ROOTS: scratch });
    try {
      const inside = join(scratch, "inside.pdf");
      copyFileSync(PDF_MINIMAL, inside);
      const result = await allowed.client.callTool({
        name: "probe",
        arguments: { path: inside, targets: ["page_count"] },
      });
      expect(result.isError).toBeFalsy();
    } finally {
      await allowed.close();
    }
  });

  it("refuses a file outside every allowed root", async () => {
    const allowed = await connect({ DECKPROBE_MCP_ROOTS: scratch });
    try {
      const result = await allowed.client.callTool({
        name: "probe",
        arguments: { path: PDF_MINIMAL },
      });
      expect(result.isError).toBe(true);
      expect(structured(result)).toMatchObject({ error: { code: "MCP_PATH_NOT_ALLOWED" } });
    } finally {
      await allowed.close();
    }
  });
});
