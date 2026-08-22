import { McpServer } from "@modelcontextprotocol/server";

import type { Config } from "./config.js";
import type { Engine } from "./engine/index.js";
import { registerDiscovery } from "./tools/discovery.js";
import { registerProbe } from "./tools/probe.js";
import { registerProbeBatch } from "./tools/probe-batch.js";
import { SERVER_NAME, SERVER_VERSION } from "./version.js";

/**
 * Sent with `initialize`, so a client learns the vocabulary without installing
 * the DeckProbe agent skill. Everything here is about reading the report
 * correctly — the parts agents get wrong when left to infer them.
 */
const INSTRUCTIONS = `DeckProbe answers questions ABOUT a document — how many slides, is it \
encrypted, does it have macros, is it damaged, is this really a .pptx — for PDF, Microsoft \
Office, and modern Apple iWork files. It is safe on untrusted input: nothing is rendered, no \
macro runs, no external reference is followed, and no network connection is opened.

Getting started:
- probe with targets ["@summary"] when you do not yet know what a file holds.
- ["@security"] to triage an untrusted file; ["@structure"] for counts and dimensions.
- probe_batch to inventory many files in one call.
- Never guess a target name. list_targets returns the valid names for a format, and probe \
rejects an unknown one rather than approximating.

Reading a report:
- status "partial" is not a failure. It means at least one requested target was not resolved \
at the requested confidence; it is listed in execution.unresolved_targets and every other \
result still stands.
- Only results with status "resolved" or "estimated" carry a value. "unknown" is common and \
usually means the document does not record that fact — it is not an error.
- results is keyed by canonical target name even when you asked with a short alias.
- confidence_score is a fixed constant per label (0.4 / 0.7 / 0.95 / 1.0), not a calibrated \
probability. 0.95 does not mean the value is right 95% of the time.

Limits worth knowing: there is no text extraction, no OCR, and no rendering. Routing is by \
filename extension and then verified against the container, so a renamed file returns \
MALFORMED_INPUT. Legacy XML iWork packages are rejected by design; .xlsb is identity-only.`;

export function buildServer(engine: Engine, config: Config): McpServer {
  const server = new McpServer(
    { name: SERVER_NAME, title: "DeckProbe", version: SERVER_VERSION },
    {
      instructions: INSTRUCTIONS,
      capabilities: { tools: {}, resources: {} },
    },
  );

  const context = { engine, config };
  registerProbe(server, context);
  registerProbeBatch(server, context);
  registerDiscovery(server, context);

  return server;
}
