import { existsSync } from "node:fs";
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";

import { Client } from "@modelcontextprotocol/client";
import { StdioClientTransport } from "@modelcontextprotocol/client/stdio";
import { beforeAll, describe, expect, it } from "vitest";

import { PDF_MINIMAL } from "./helpers.js";

const entry = fileURLToPath(new URL("../dist/main.js", import.meta.url));

/**
 * The path every client actually takes: the published bin, launched as a
 * subprocess, speaking MCP over its own stdio.
 */
describe("stdio transport", () => {
  beforeAll(() => {
    if (!existsSync(entry)) throw new Error(`run "npm run build" first: ${entry} is missing`);
  });

  it("serves probes within the configured directory and refuses files outside it", async () => {
    const transport = new StdioClientTransport({
      command: process.execPath,
      args: [entry],
      env: {
        DECKPROBE_MCP_ROOTS: dirname(PDF_MINIMAL),
        ...(process.env.DECKPROBE_MCP_BIN
          ? { DECKPROBE_MCP_BIN: process.env.DECKPROBE_MCP_BIN }
          : {}),
      },
    });
    const client = new Client({ name: "deckprobe-mcp-e2e", version: "0.0.0" });

    try {
      await client.connect(transport);

      expect(client.getServerVersion()).toMatchObject({ name: "deckprobe" });

      const { tools } = await client.listTools();
      expect(tools.map((tool) => tool.name)).toContain("probe");

      const result = await client.callTool({
        name: "probe",
        arguments: { path: PDF_MINIMAL, targets: ["page_count"], view: "values" },
      });
      expect(result.isError).toBeFalsy();
      expect(result.structuredContent).toMatchObject({ values: { "pdf.page_count": 1 } });

      const denied = await client.callTool({
        name: "probe",
        arguments: { path: fileURLToPath(new URL("../package.json", import.meta.url)) },
      });
      expect(denied.isError).toBe(true);
      expect(denied.structuredContent).toMatchObject({ error: { code: "MCP_PATH_NOT_ALLOWED" } });
    } finally {
      await client.close();
    }
  });
});
