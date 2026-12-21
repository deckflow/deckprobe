import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { pathToFileURL } from "node:url";

import type { Config } from "../config.js";
import { ConfigError } from "../errors.js";
import { NativeEngine } from "./native.js";
import type { Engine } from "./types.js";
import { WasmEngine } from "./wasm.js";

export type {
  Budget,
  Confidence,
  Engine,
  EngineOutcome,
  ProbeLevel,
  ProbeRequest,
  ProbeView,
} from "./types.js";
export { errorCodeOf, exitCodeOf, isRecord } from "./types.js";

const require = createRequire(import.meta.url);

interface PlatformEntry {
  os: string;
  cpu: string;
  libc?: string;
  suffix: string;
}

interface PlatformModule {
  currentPlatform(): PlatformEntry | undefined;
  packageName(platform: PlatformEntry): string;
  binaryName(platform: PlatformEntry): string;
}

/**
 * Picks the engine, in the order documented in the README:
 * `DECKPROBE_MCP_BIN`, then the binary that came with the `deckprobe`
 * dependency, then `deckprobe` on PATH, then the WebAssembly fallback.
 */
export async function createEngine(config: Config): Promise<Engine> {
  if (config.binOverride) {
    if (!(await isRunnable(config.binOverride))) {
      throw new ConfigError(
        `DECKPROBE_MCP_BIN=${config.binOverride} is not a runnable DeckProbe binary`,
      );
    }
    return new NativeEngine(config.binOverride, config);
  }

  const packaged = await resolvePackagedBinary();
  if (packaged) return new NativeEngine(packaged, config);

  if (await isRunnable("deckprobe")) return new NativeEngine("deckprobe", config);

  return new WasmEngine();
}

/**
 * Resolves the per-platform optional dependency the same way the upstream npm
 * launcher does, by reusing its own platform table — including the musl/glibc
 * detection an independent copy of the table would get wrong.
 */
async function resolvePackagedBinary(): Promise<string | undefined> {
  try {
    const engineManifest = require.resolve("deckprobe/package.json");
    const packageRoot = dirname(engineManifest);
    const platformsUrl = pathToFileURL(join(packageRoot, "bin", "platforms.js"));
    const platforms = (await import(platformsUrl.href)) as PlatformModule;

    const platform = platforms.currentPlatform();
    if (!platform) return undefined;

    // Resolve from the engine package, as its own launcher does: npm may nest
    // the platform package under node_modules/deckprobe instead of hoisting it.
    const dependencyRoot = dirname(
      createRequire(engineManifest).resolve(`${platforms.packageName(platform)}/package.json`),
    );
    const binary = join(dependencyRoot, "bin", platforms.binaryName(platform));
    return existsSync(binary) ? binary : undefined;
  } catch {
    // No platform package for this OS/arch, an install that skipped optional
    // dependencies, or an upstream layout change. Fall through to PATH.
    return undefined;
  }
}

function isRunnable(binary: string): Promise<boolean> {
  return new Promise((settle) => {
    const child = spawn(binary, ["--version"], { stdio: "ignore" });
    child.on("error", () => settle(false));
    child.on("close", (code) => settle(code === 0));
  });
}
