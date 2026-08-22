import { delimiter, resolve } from "node:path";

import { describe, expect, it } from "vitest";

import {
  DEFAULT_MAX_BATCH,
  DEFAULT_MAX_CONCURRENCY,
  DEFAULT_TIMEOUT_MS,
  isInsideRoot,
  loadConfig,
} from "../src/config.js";
import { ConfigError } from "../src/errors.js";

describe("loadConfig", () => {
  it("falls back to the documented defaults", () => {
    const config = loadConfig({});
    expect(config).toMatchObject({
      binOverride: undefined,
      roots: [],
      timeoutMs: DEFAULT_TIMEOUT_MS,
      maxConcurrency: DEFAULT_MAX_CONCURRENCY,
      maxBatch: DEFAULT_MAX_BATCH,
    });
  });

  it("reads the numeric limits", () => {
    const config = loadConfig({
      DECKPROBE_MCP_TIMEOUT_MS: "5000",
      DECKPROBE_MCP_MAX_CONCURRENCY: "1",
      DECKPROBE_MCP_MAX_BATCH: "8",
    });
    expect(config.timeoutMs).toBe(5000);
    expect(config.maxConcurrency).toBe(1);
    expect(config.maxBatch).toBe(8);
  });

  it.each(["0", "-1", "1.5", "lots"])("rejects %s as a limit", (value) => {
    expect(() => loadConfig({ DECKPROBE_MCP_TIMEOUT_MS: value })).toThrow(ConfigError);
  });

  it("treats a blank value as unset", () => {
    expect(loadConfig({ DECKPROBE_MCP_TIMEOUT_MS: "   " }).timeoutMs).toBe(DEFAULT_TIMEOUT_MS);
    expect(loadConfig({ DECKPROBE_MCP_BIN: "  " }).binOverride).toBeUndefined();
  });

  it("splits roots on the platform delimiter and makes them absolute", () => {
    const config = loadConfig({ DECKPROBE_MCP_ROOTS: [".", "."].join(delimiter) });
    expect(config.roots).toHaveLength(2);
    for (const root of config.roots) expect(resolve(root)).toBe(root);
  });
});

describe("isInsideRoot", () => {
  const root = resolve("/srv/documents");

  it("accepts the root itself and anything below it", () => {
    expect(isInsideRoot(root, root)).toBe(true);
    expect(isInsideRoot(resolve("/srv/documents/q3/deck.pptx"), root)).toBe(true);
  });

  it("rejects a sibling that merely shares a string prefix", () => {
    expect(isInsideRoot(resolve("/srv/documents-private/deck.pptx"), root)).toBe(false);
  });

  it("rejects a path above the root", () => {
    expect(isInsideRoot(resolve("/srv/other.pdf"), root)).toBe(false);
  });
});
