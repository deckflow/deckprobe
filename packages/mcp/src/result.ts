import type { CallToolResult } from "@modelcontextprotocol/server";

import { errorCodeOf, isRecord } from "./engine/index.js";
import { ServerError } from "./errors.js";

/**
 * What to do about each engine failure. Keyed on `error.code` rather than the
 * exit status because status 4 covers both a damaged file and an exhausted
 * budget, which call for opposite responses.
 */
const HINTS: Record<string, string> = {
  UNSUPPORTED_TARGET:
    "This format has no path for that target. Call list_targets with the file's format to see the valid names, aliases, and minimum levels.",
  OFFICE_LOCK_FILE:
    "Skip this temporary Office owner file. Probe the original document if available. Do not delete the lock file.",
  UNSUPPORTED_FORMAT:
    "DeckProbe could not identify a supported document in the input. Call list_formats for the supported set. Legacy XML iWork packages are rejected by design; only modern .key/.numbers/.pages are supported.",
  MALFORMED_INPUT:
    "Check the document for damaged or conflicting internal structures. Older engines also reject renamed files. Use list_formats to check the detection policy.",
  BUDGET_EXCEEDED:
    "The probe hit a resource limit before it could finish. Raise budget.max_physical_bytes, max_expanded_bytes, max_archive_entries, or timeout_ms — or drop to a lower level.",
  SOURCE_IO: "The file could not be read. Check the path and its permissions.",
  INTERNAL:
    "This is an engine bug. Please report it at https://github.com/deckflow/deckprobe/issues.",
};

/** Fallback when the envelope carries a code this server has no specific advice for. */
function hintForExitCode(exitCode: number): string | undefined {
  switch (exitCode) {
    case 1:
      return "The request itself was rejected. Call list_targets for this format and check the target names.";
    case 2:
      return "The engine could not read the input. Check the path.";
    case 6:
      return "This is an engine bug. Please report it at https://github.com/deckflow/deckprobe/issues.";
    default:
      return undefined;
  }
}

export function hintFor(json: unknown, exitCode: number): string | undefined {
  const code = errorCodeOf(json);
  if (code && HINTS[code]) return HINTS[code];
  return hintForExitCode(exitCode);
}

/** Above this, indentation costs more context than the readability is worth. */
const PRETTY_LIMIT_BYTES = 8 * 1024;

/**
 * Reports are indented because they are read as much as they are parsed. A long
 * batch or a full target catalogue is emitted compactly instead: indenting one
 * roughly doubles its size for no gain, and `structuredContent` carries the
 * same value for anything consuming it programmatically.
 */
export function jsonText(json: unknown): string {
  const compact = JSON.stringify(json);
  if (compact === undefined) return "null";
  return compact.length > PRETTY_LIMIT_BYTES ? compact : JSON.stringify(json, null, 2);
}

export function successResult(json: unknown): CallToolResult {
  return {
    content: [{ type: "text", text: jsonText(json) }],
    structuredContent: isRecord(json) ? json : { result: json },
  };
}

/**
 * An engine failure. The envelope is the message; the hint goes first because
 * it is the part that says what to do next.
 */
export function engineErrorResult(json: unknown, exitCode: number): CallToolResult {
  const hint = hintFor(json, exitCode);
  return {
    isError: true,
    content: [
      ...(hint ? [{ type: "text" as const, text: hint }] : []),
      { type: "text" as const, text: jsonText(json) },
    ],
    ...(isRecord(json) ? { structuredContent: json } : {}),
  };
}

export function serverErrorResult(error: ServerError): CallToolResult {
  const envelope = error.envelope();
  return {
    isError: true,
    content: [
      ...(error.hint ? [{ type: "text" as const, text: error.hint }] : []),
      { type: "text" as const, text: jsonText(envelope) },
    ],
    structuredContent: envelope,
  };
}

/**
 * Every tool body runs through here, so a caller always gets one error grammar
 * back instead of a bare protocol error for anything unforeseen.
 */
export async function guard(run: () => Promise<CallToolResult>): Promise<CallToolResult> {
  try {
    return await run();
  } catch (error) {
    if (error instanceof ServerError) return serverErrorResult(error);
    return serverErrorResult(
      new ServerError(
        "MCP_INTERNAL",
        error instanceof Error ? error.message : String(error),
        "This is a bug in the DeckProbe MCP server. Please report it at https://github.com/deckflow/deckprobe/issues.",
      ),
    );
  }
}

/** Maps one engine outcome to a tool result. `partial` is a success, not a failure. */
export function outcomeResult(outcome: { exitCode: number; json: unknown }): CallToolResult {
  return outcome.exitCode === 0
    ? successResult(outcome.json)
    : engineErrorResult(outcome.json, outcome.exitCode);
}
