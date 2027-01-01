import * as z from "zod";

/**
 * Field descriptions are deliberately terse: they are re-sent in every
 * `tools/list`, and the server `instructions` already carry the vocabulary and
 * the rules for reading a report.
 */
export const levelSchema = z
  .enum(["header", "metadata", "deep"])
  .describe(
    "Probe budget and eligible paths. header: identity only. metadata (default). " +
      "deep: higher-cost paths, needed only when a target's min_level says so.",
  );

export const confidenceSchema = z.enum(["low", "medium", "high", "exact"]);

export const targetsSchema = z
  .array(z.string().min(1))
  .min(1)
  .max(64)
  .describe(
    "Short names (slide_count), canonical names (powerpoint.slide_count), or presets: " +
      "@header, @summary, @security, @structure, @assets, @quality, @format, @all. " +
      "Defaults to the driver's own set. Call list_targets rather than guessing a name. " +
      "@summary omits statistics needing a full-file read, so ask for a PDF's page_count " +
      "explicitly.",
  );

export const inputFormatSchema = z
  .string()
  .min(1)
  .max(48)
  .describe("Assert a detected driver or profile, e.g. powerpoint or pptx. Cannot force a parser.");
export const requireExtensionMatchSchema = z
  .boolean()
  .describe(
    "Require a compatible filename suffix after detection. Optional on content_first engines.",
  );

export const slidesSchema = z
  .string()
  .max(32)
  .regex(/^(all|[1-9][0-9]*(-[1-9][0-9]*)?)$/)
  .describe(
    "PowerPoint slides in presentation order, e.g. 1, 2-4 or all. Defaults to slide_summary. Use slide_objects for details.",
  );
export const optionalTargetsSchema = targetsSchema.describe(
  "Return only if already covered by a required path. Never starts another scan.",
);

export const budgetSchema = z
  .object({
    max_physical_bytes: z.number().int().positive().optional(),
    max_expanded_bytes: z.number().int().positive().optional(),
    max_archive_entries: z.number().int().positive().optional(),
    timeout_ms: z.number().int().positive().optional(),
  })
  .describe("Override the level's resource limits. Raise after a BUDGET_EXCEEDED error.");

export const minConfidenceSchema = confidenceSchema.describe(
  "Weakest evidence a path may offer. Default high; lower it to accept an approximation.",
);

export const targetConfidenceSchema = z
  .record(z.string(), confidenceSchema)
  .describe('Per-target override, e.g. {"slide_count": "exact"} to force the authoritative path.');

export const viewSchema = z
  .enum(["report", "values"])
  .describe(
    "report: full evidence — value, confidence, path, and cost per target. " +
      "values: a compact target-to-value map.",
  );

/**
 * Deliberately permissive: one tool returns reports, values views, and error
 * envelopes, and the authoritative contract is the JSON Schema the engine
 * itself bundles, served as the `deckprobe://schema` resource.
 */
export const envelopeSchema = z
  .looseObject({
    schema_version: z.number().optional(),
    status: z.string().optional(),
  })
  .describe("A DeckProbe schema-v2 envelope. See the deckprobe://schema resource.");

export const batchOutputSchema = z.object({
  reports: z
    .array(z.object({ path: z.string(), report: envelopeSchema }))
    .describe("One entry per requested path, in order. A per-file failure is confined to it."),
});
