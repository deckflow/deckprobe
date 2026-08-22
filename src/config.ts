import { realpathSync } from "node:fs";
import { delimiter, isAbsolute, relative, resolve } from "node:path";

import { ConfigError } from "./errors.js";

export const DEFAULT_TIMEOUT_MS = 30_000;
export const DEFAULT_MAX_CONCURRENCY = 4;
export const DEFAULT_MAX_BATCH = 64;

export interface Config {
  /** Explicit engine binary, from `DECKPROBE_MCP_BIN`. */
  readonly binOverride: string | undefined;
  /** Allowed directory roots. Empty means unrestricted. */
  readonly roots: readonly string[];
  /** Hard per-call deadline on an engine process. */
  readonly timeoutMs: number;
  /** Maximum engine processes running at once, across every tool. */
  readonly maxConcurrency: number;
  /** Maximum paths accepted by one `probe_batch` call. */
  readonly maxBatch: number;
}

function readPositiveInt(env: NodeJS.ProcessEnv, name: string, fallback: number): number {
  const raw = env[name];
  if (raw === undefined || raw.trim() === "") return fallback;
  const parsed = Number(raw);
  if (!Number.isSafeInteger(parsed) || parsed <= 0) {
    throw new ConfigError(`${name} must be a positive integer, got ${JSON.stringify(raw)}`);
  }
  return parsed;
}

/**
 * Absolute, symlink-resolved form of a path. Roots and inputs are both put
 * through this so an allow-list cannot be stepped around with a symlink, and
 * so `/tmp` and `/private/tmp` compare equal on macOS.
 *
 * A path that does not exist yet cannot be resolved; the absolute form is
 * returned instead and the caller's own existence check reports the problem.
 */
export function canonicalPath(path: string): string {
  const absolute = resolve(path);
  try {
    return realpathSync(absolute);
  } catch {
    return absolute;
  }
}

/** True when `target` is inside `root`, by path segment rather than string prefix. */
export function isInsideRoot(target: string, root: string): boolean {
  if (target === root) return true;
  const rel = relative(root, target);
  return rel !== "" && !rel.startsWith("..") && !isAbsolute(rel);
}

export function loadConfig(env: NodeJS.ProcessEnv = process.env): Config {
  const rawRoots = env.DECKPROBE_MCP_ROOTS;
  const roots =
    rawRoots === undefined || rawRoots.trim() === ""
      ? []
      : rawRoots
          .split(delimiter)
          .map((entry) => entry.trim())
          .filter((entry) => entry !== "")
          .map(canonicalPath);

  const binOverride = env.DECKPROBE_MCP_BIN?.trim();

  return {
    binOverride: binOverride === "" ? undefined : binOverride,
    roots,
    timeoutMs: readPositiveInt(env, "DECKPROBE_MCP_TIMEOUT_MS", DEFAULT_TIMEOUT_MS),
    maxConcurrency: readPositiveInt(env, "DECKPROBE_MCP_MAX_CONCURRENCY", DEFAULT_MAX_CONCURRENCY),
    maxBatch: readPositiveInt(env, "DECKPROBE_MCP_MAX_BATCH", DEFAULT_MAX_BATCH),
  };
}
