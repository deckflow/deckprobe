import { statSync } from "node:fs";

import { type Config, canonicalPath, isInsideRoot } from "./config.js";
import { ServerError } from "./errors.js";

/**
 * Turns a caller-supplied path into the absolute, symlink-resolved path handed
 * to the engine, rejecting anything the server should not read. Doing the
 * existence check here rather than letting the engine report `SOURCE_IO` keeps
 * the allow-list enforceable and avoids spawning a process for a typo.
 */
export function resolveInputPath(raw: string, config: Config): string {
  if (raw.trim() === "") {
    throw new ServerError("MCP_INVALID_PATH", "path must not be empty");
  }

  const path = canonicalPath(raw);

  let stats: ReturnType<typeof statSync>;
  try {
    stats = statSync(path);
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    throw new ServerError("MCP_INVALID_PATH", `cannot read ${raw}: ${reason}`);
  }

  if (stats.isDirectory()) {
    throw new ServerError(
      "MCP_INVALID_PATH",
      `${raw} is a directory; DeckProbe probes one document at a time`,
      "List the documents in the directory yourself and pass them to probe_batch.",
    );
  }
  if (!stats.isFile()) {
    throw new ServerError("MCP_INVALID_PATH", `${raw} is not a regular file`);
  }

  if (config.roots.length > 0 && !config.roots.some((root) => isInsideRoot(path, root))) {
    throw new ServerError(
      "MCP_PATH_NOT_ALLOWED",
      `${raw} is outside the directories this server is allowed to read`,
      `Allowed roots: ${config.roots.join(", ")}. They are set with DECKPROBE_MCP_ROOTS.`,
    );
  }

  return path;
}
