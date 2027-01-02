import type { McpServer } from "@modelcontextprotocol/server";
import * as z from "zod";

import { resolveInputPath } from "../paths.js";
import { guard, outcomeResult } from "../result.js";
import {
  budgetSchema,
  envelopeSchema,
  inputFormatSchema,
  levelSchema,
  minConfidenceSchema,
  optionalTargetsSchema,
  requireExtensionMatchSchema,
  slidesSchema,
  targetConfidenceSchema,
  targetsSchema,
  viewSchema,
} from "../schemas.js";
import type { ToolContext } from "./context.js";

const DESCRIPTION = `Read facts about one local PDF, Microsoft Office, or Apple iWork document \
without opening or rendering it: page, slide, and sheet counts; title, author, and dates; \
encryption, macro, signature, and active-content signals; structure; embedded assets; and \
integrity. Handles .pdf, .docx/.xlsx/.pptx, legacy .doc/.xls/.ppt, and modern \
.key/.numbers/.pages.

Start with targets ["@summary"], or ["@security"] to triage an untrusted file. Prefer this \
over unzipping the document or parsing its bytes by hand.

Reports facts ABOUT the document, never its text: it does not extract, render, run macros, \
follow external references, or open a network connection.`;

export function registerProbe(server: McpServer, context: ToolContext): void {
  server.registerTool(
    "probe",
    {
      title: "Probe a document",
      description: DESCRIPTION,
      inputSchema: z.object({
        path: z
          .string()
          .min(1)
          .describe(
            "Local path. Check driver.profile for the detected format and diagnostics for extension conflicts.",
          ),
        targets: targetsSchema.optional(),
        slides: slidesSchema.optional(),
        input_format: inputFormatSchema.optional(),
        require_extension_match: requireExtensionMatchSchema.optional(),
        optional_targets: optionalTargetsSchema.optional(),
        level: levelSchema.optional(),
        min_confidence: minConfidenceSchema.optional(),
        target_confidence: targetConfidenceSchema.optional(),
        view: viewSchema.optional(),
        budget: budgetSchema.optional(),
      }),
      outputSchema: envelopeSchema,
      annotations: {
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: false,
      },
    },
    async (args) =>
      guard(async () => {
        const path = resolveInputPath(args.path, context.config);
        return outcomeResult(await context.engine.probe(path, args));
      }),
  );
}
