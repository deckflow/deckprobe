import type { McpServer } from "@modelcontextprotocol/server";
import * as z from "zod";

import type { EngineOutcome } from "../engine/index.js";
import { isRecord } from "../engine/index.js";
import { guard, outcomeResult, successResult } from "../result.js";
import type { ToolContext } from "./context.js";

/**
 * Discovery output is fixed for a given engine binary, so the first call in a
 * session pays for the subprocess and the rest are free. A failed lookup is
 * not cached, so a transient problem can be retried.
 */
function memoize<K, V>(load: (key: K) => Promise<V>): (key: K) => Promise<V> {
  const cache = new Map<K, Promise<V>>();
  return (key) => {
    const cached = cache.get(key);
    if (cached) return cached;
    const pending = load(key).catch((error: unknown) => {
      cache.delete(key);
      throw error;
    });
    cache.set(key, pending);
    return pending;
  };
}

/** Fields of a target spec worth spending an agent's context on. */
const TARGET_FIELDS = [
  "id",
  "aliases",
  "description",
  "value_type",
  "min_level",
  "cost_class",
  "query_scope",
  "explicit_only",
  "required_options",
  "selectors",
] as const;

/**
 * The full `targets` report is around 20 KB per format, most of it per-target
 * JSON Schema fragments and fully expanded selector lists that an agent
 * choosing a target does not read. The compact projection keeps everything
 * needed to name a target correctly and is roughly a third of the size.
 */
function compactTargets(json: unknown): unknown {
  if (!isRecord(json) || !Array.isArray(json.targets)) return json;

  return {
    schema_version: json.schema_version,
    tool_version: json.tool_version,
    driver: json.driver,
    profile: json.profile,
    detail: "compact",
    selectors: Object.keys(isRecord(json.selector_expansions) ? json.selector_expansions : {}),
    format_options: json.format_options,
    targets: json.targets.map((target) => {
      if (!isRecord(target)) return target;
      const compact: Record<string, unknown> = {};
      for (const field of TARGET_FIELDS) {
        if (target[field] !== undefined) compact[field] = target[field];
      }
      // Only worth stating when it is a warning; nearly every target is applicable.
      if (target.applicable === false) compact.applicable = false;
      return compact;
    }),
    omitted:
      'per-target JSON Schema fragments, supported_levels, and expanded selector member lists. Call again with detail: "full" for the complete report.',
  };
}

export function registerDiscovery(server: McpServer, context: ToolContext): void {
  const loadFormats = memoize<"formats", EngineOutcome>(() => context.engine.formats());
  const loadTargets = memoize<string, EngineOutcome>((format) => context.engine.targets(format));
  const loadSchema = memoize<"schema", EngineOutcome>(() => context.engine.schema());

  server.registerTool(
    "list_formats",
    {
      title: "List supported formats",
      description:
        "List the document formats DeckProbe can inspect: drivers, the extensions each one " +
        "handles, and where support stops. Call this when you are unsure whether a file type " +
        "is supported at all.",
      annotations: {
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: false,
      },
    },
    async () => guard(async () => outcomeResult(await loadFormats("formats"))),
  );

  server.registerTool(
    "list_targets",
    {
      title: "List targets for a format",
      description:
        "List every target a format supports, with its aliases, value type, minimum probe " +
        "level, cost class, and which @selectors include it. Call this before naming a target " +
        "you have not already seen — probe rejects an unknown one rather than guessing.",
      inputSchema: z.object({
        format: z
          .string()
          .min(1)
          .describe(
            'A format profile from list_formats, such as "pdf", "docx", "xlsx", "pptx", ' +
              '"doc", "xls", "ppt", "key", "numbers", or "pages".',
          ),
        detail: z
          .enum(["compact", "full"])
          .optional()
          .describe(
            "compact (default): target names, aliases, descriptions, levels, and selector " +
              "membership. full: the complete report, including each target's JSON Schema " +
              "fragment and every selector's expanded member list.",
          ),
      }),
      annotations: {
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: false,
      },
    },
    async ({ format, detail }) =>
      guard(async () => {
        const outcome = await loadTargets(format);
        if (outcome.exitCode !== 0 || detail === "full") return outcomeResult(outcome);
        return successResult(compactTargets(outcome.json));
      }),
  );

  server.registerResource(
    "report-schema",
    "deckprobe://schema",
    {
      title: "DeckProbe report JSON Schema",
      description:
        "The authoritative JSON Schema for the schema-v2 report envelope, as bundled with " +
        "the running engine.",
      mimeType: "application/json",
    },
    async (uri) => {
      const outcome = await loadSchema("schema");
      return {
        contents: [
          {
            uri: uri.href,
            mimeType: "application/json",
            text: JSON.stringify(outcome.json, null, 2),
          },
        ],
      };
    },
  );
}
