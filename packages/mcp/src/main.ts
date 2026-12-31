#!/usr/bin/env node
import { serveStdio } from "@modelcontextprotocol/server/stdio";

import {
  DEFAULT_MAX_BATCH,
  DEFAULT_MAX_CONCURRENCY,
  DEFAULT_TIMEOUT_MS,
  loadConfig,
} from "./config.js";
import { createEngine } from "./engine/index.js";
import { ConfigError } from "./errors.js";
import { buildServer } from "./server.js";
import { PACKAGE_NAME, SERVER_VERSION } from "./version.js";

const HELP = `${PACKAGE_NAME} ${SERVER_VERSION}

An MCP server that inspects PDF, Microsoft Office, and Apple iWork documents
with DeckProbe. It speaks MCP over stdio and is meant to be launched by an MCP
client, not run by hand.

Usage:
  deckprobe-mcp             Serve MCP over stdio
  deckprobe-mcp --version   Print the server version
  deckprobe-mcp --help      Print this message

Claude Code (macOS/Linux): select an approved directory before connecting.
  claude mcp add --env DECKPROBE_MCP_ROOTS="$PWD/inspection" --transport stdio deckprobe -- npx -y ${PACKAGE_NAME}

Environment:
  DECKPROBE_MCP_BIN              Engine binary to use instead of the bundled one
  DECKPROBE_MCP_ROOTS            Allowed directories, separated like PATH (default: unrestricted)
  DECKPROBE_MCP_TIMEOUT_MS       Hard per-call deadline (default: ${DEFAULT_TIMEOUT_MS})
  DECKPROBE_MCP_MAX_CONCURRENCY  Concurrent engine processes (default: ${DEFAULT_MAX_CONCURRENCY})
  DECKPROBE_MCP_MAX_BATCH        Paths per probe_batch call (default: ${DEFAULT_MAX_BATCH})

Tools: probe, probe_batch, list_formats, list_targets
Docs:  https://github.com/deckflow/deckprobe/tree/main/packages/mcp#install`;

/** stdout carries the MCP transport, so everything the operator sees goes to stderr. */
function log(message: string): void {
  process.stderr.write(`deckprobe-mcp: ${message}\n`);
}

async function main(argv: string[]): Promise<void> {
  if (argv.includes("--help") || argv.includes("-h")) {
    process.stdout.write(`${HELP}\n`);
    return;
  }
  if (argv.includes("--version") || argv.includes("-V")) {
    process.stdout.write(`${SERVER_VERSION}\n`);
    return;
  }

  const config = loadConfig();
  const engine = await createEngine(config);

  let engineVersion = "unknown version";
  try {
    engineVersion = await engine.version();
  } catch (error) {
    log(`warning: could not read the engine version: ${(error as Error).message}`);
  }

  log(`serving MCP over stdio using the ${engine.description} (${engineVersion})`);
  if (config.roots.length > 0) log(`reads restricted to: ${config.roots.join(", ")}`);

  serveStdio(() => buildServer(engine, config), {
    onerror: (error) => log(`transport error: ${error.message}`),
  });
}

main(process.argv.slice(2)).catch((error: unknown) => {
  if (error instanceof ConfigError) {
    log(`configuration error: ${error.message}`);
    process.exit(2);
  }
  log(`fatal: ${error instanceof Error ? (error.stack ?? error.message) : String(error)}`);
  process.exit(1);
});
