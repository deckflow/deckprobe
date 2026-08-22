import type { Config } from "../config.js";
import type { Engine } from "../engine/index.js";

export interface ToolContext {
  readonly engine: Engine;
  readonly config: Config;
}
