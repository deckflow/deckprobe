import type { CallToolResult, McpServer } from "@modelcontextprotocol/server";
import * as z from "zod";

import { exitCodeOf } from "../engine/index.js";
import { ServerError } from "../errors.js";
import { resolveInputPath } from "../paths.js";
import { guard, hintFor, jsonText } from "../result.js";
import {
  batchOutputSchema,
  budgetSchema,
  inputFormatSchema,
  levelSchema,
  minConfidenceSchema,
  optionalTargetsSchema,
  requireExtensionMatchSchema,
  slidesSchema,
  targetsSchema,
  viewSchema,
} from "../schemas.js";
import type { ToolContext } from "./context.js";

const DESCRIPTION = `Probe many local documents in one call — inventory a folder, triage a batch \
of uploads, or compare a set of files. One engine process handles the whole batch, so this is \
much cheaper than calling probe once per file.

Takes literal paths; expand any glob yourself first. Returns one entry per path, in the order \
given, each carrying that file's report or its own error envelope. A file that fails does not \
affect the others.

Defaults to the compact "values" view because inventory rarely needs per-target evidence; pass \
view: "report" when it does.`;

interface BatchEntry {
  path: string;
  report: unknown;
}

export function registerProbeBatch(server: McpServer, context: ToolContext): void {
  const { maxBatch } = context.config;

  server.registerTool(
    "probe_batch",
    {
      title: "Probe several documents",
      description: DESCRIPTION,
      inputSchema: z.object({
        paths: z
          .array(z.string().min(1))
          .min(1)
          .max(maxBatch)
          .describe(`Document paths, at most ${maxBatch} per call. Literal paths only.`),
        targets: targetsSchema.optional(),
        slides: slidesSchema.optional(),
        input_format: inputFormatSchema.optional(),
        require_extension_match: requireExtensionMatchSchema.optional(),
        optional_targets: optionalTargetsSchema.optional(),
        level: levelSchema.optional(),
        min_confidence: minConfidenceSchema.optional(),
        view: viewSchema.optional(),
        budget: budgetSchema.optional(),
      }),
      outputSchema: batchOutputSchema,
      annotations: {
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: false,
      },
    },
    async (args) =>
      guard(async () => {
        const request = { ...args, view: args.view ?? ("values" as const) };

        // A path the server rejects becomes an in-place error, matching how the
        // engine's own JSONL mode treats a bad record: report it and continue.
        const resolved = args.paths.map((path) => {
          try {
            return { path, engine: resolveInputPath(path, context.config) };
          } catch (error) {
            if (error instanceof ServerError) return { path, failure: error };
            throw error;
          }
        });

        const probeable = resolved.filter(
          (entry): entry is { path: string; engine: string } => "engine" in entry,
        );
        const outcomes =
          probeable.length > 0
            ? await context.engine.probeBatch(
                probeable.map((entry) => entry.engine),
                request,
              )
            : [];

        let next = 0;
        const entries: BatchEntry[] = resolved.map((entry) => {
          if ("failure" in entry) return { path: entry.path, report: entry.failure.envelope() };
          const outcome = outcomes[next++];
          return { path: entry.path, report: outcome?.json ?? null };
        });

        return batchResult(entries);
      }),
  );
}

/**
 * The call itself succeeds whenever the batch ran; per-file failures live in
 * their own entries. A leading summary line tells the caller which files
 * failed without making it scan a long array.
 */
function batchResult(entries: BatchEntry[]): CallToolResult {
  const structured = { reports: entries };
  const failed = entries.filter((entry) => exitCodeOf(entry.report) !== 0);

  const notes: string[] = [];
  if (failed.length > 0) {
    notes.push(
      `${failed.length} of ${entries.length} file(s) failed: ${failed
        .map((entry) => entry.path)
        .join(", ")}`,
    );
    const first = failed[0];
    if (first) {
      const hint = hintFor(first.report, exitCodeOf(first.report));
      if (hint) notes.push(hint);
    }
  }

  return {
    content: [
      ...notes.map((text) => ({ type: "text" as const, text })),
      { type: "text" as const, text: jsonText(structured) },
    ],
    structuredContent: structured,
  };
}
