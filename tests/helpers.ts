import { fileURLToPath } from "node:url";

import { Client } from "@modelcontextprotocol/client";
import { InMemoryTransport } from "@modelcontextprotocol/server";

import { type Config, loadConfig } from "../src/config.js";
import { createEngine } from "../src/engine/index.js";
import { buildServer } from "../src/server.js";

export const fixture = (name: string): string =>
  fileURLToPath(new URL(`./fixtures/${name}`, import.meta.url));

export const PDF_MINIMAL = fixture("pdf-minimal.pdf");
export const PDF_METADATA = fixture("pdf-metadata.pdf");
export const XLSX_BASIC = fixture("excel-basic.xlsx");

export interface ConnectedClient {
  client: Client;
  close(): Promise<void>;
}

/**
 * A client wired straight to a server instance. No transport is involved, so
 * these tests exercise registration, schemas, and result mapping without the
 * cost of a subprocess; `stdio.e2e.test.ts` covers the real transport.
 */
export async function connect(env: NodeJS.ProcessEnv = {}): Promise<ConnectedClient> {
  const config: Config = loadConfig({ ...env });
  const engine = await createEngine(config);
  const server = buildServer(engine, config);

  const [clientTransport, serverTransport] = InMemoryTransport.createLinkedPair();
  const client = new Client({ name: "deckprobe-mcp-tests", version: "0.0.0" });
  await Promise.all([server.connect(serverTransport), client.connect(clientTransport)]);

  return {
    client,
    close: async () => {
      await client.close();
      await server.close();
    },
  };
}

/** The tool result's JSON payload, which is what every assertion here is about. */
export function structured(result: unknown): Record<string, unknown> {
  const content = (result as { structuredContent?: Record<string, unknown> }).structuredContent;
  if (!content) throw new Error("tool result carried no structuredContent");
  return content;
}

export function textOf(result: unknown): string {
  const blocks = (result as { content?: Array<{ type: string; text?: string }> }).content ?? [];
  return blocks
    .filter((block) => block.type === "text")
    .map((block) => block.text ?? "")
    .join("\n");
}
