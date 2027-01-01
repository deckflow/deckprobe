import { spawn } from "node:child_process";

import type { Config } from "../config.js";
import { ServerError } from "../errors.js";
import type { Engine, EngineOutcome, ProbeRequest } from "./types.js";
import { exitCodeOf } from "./types.js";

/** Guards against an engine that never stops writing. Reports stay far below this. */
const MAX_OUTPUT_BYTES = 16 * 1024 * 1024;

/** Grace period between the polite stop and the hard kill on a timeout. */
const KILL_GRACE_MS = 2_000;

interface ProcessResult {
  code: number;
  stdout: string;
  stderr: string;
}

class Semaphore {
  #available: number;
  readonly #waiting: Array<() => void> = [];

  constructor(permits: number) {
    this.#available = permits;
  }

  async run<T>(task: () => Promise<T>): Promise<T> {
    if (this.#available > 0) {
      this.#available -= 1;
    } else {
      await new Promise<void>((release) => this.#waiting.push(release));
    }
    try {
      return await task();
    } finally {
      const next = this.#waiting.shift();
      if (next) next();
      else this.#available += 1;
    }
  }
}

/**
 * Every option DeckProbe is given comes from here, in `--long=value` form so a
 * target or format name can never be read as a flag. The document path is
 * passed after `--` for the same reason.
 */
export function probeArgs(request: ProbeRequest): string[] {
  const args: string[] = [];
  for (const target of request.targets ?? []) args.push(`--targets=${target}`);
  if (request.slides) {
    if (!request.targets) args.push("--targets=slide_summary");
    args.push(`--format-option=powerpoint.slides=${request.slides}`);
  }
  for (const target of request.optional_targets ?? []) args.push(`--optional-targets=${target}`);
  if (request.input_format) args.push(`--input-format=${request.input_format}`);
  if (request.require_extension_match) args.push("--require-extension-match");
  if (request.level) args.push(`--probe-level=${request.level}`);
  if (request.min_confidence) args.push(`--minimum-confidence=${request.min_confidence}`);
  for (const [target, confidence] of Object.entries(request.target_confidence ?? {})) {
    args.push(`--target-confidence=${target}=${confidence}`);
  }
  if (request.view === "values") args.push("--view=values");

  const budget = request.budget;
  if (budget?.max_physical_bytes !== undefined) {
    args.push(`--probe-size=${budget.max_physical_bytes}`);
  }
  if (budget?.max_expanded_bytes !== undefined) {
    args.push(`--max-expanded-bytes=${budget.max_expanded_bytes}`);
  }
  if (budget?.max_archive_entries !== undefined) {
    args.push(`--max-archive-entries=${budget.max_archive_entries}`);
  }
  if (budget?.timeout_ms !== undefined) args.push(`--timeout-ms=${budget.timeout_ms}`);
  return args;
}

export class NativeEngine implements Engine {
  readonly kind = "native" as const;
  readonly description: string;

  readonly #binary: string;
  readonly #timeoutMs: number;
  readonly #semaphore: Semaphore;

  constructor(binary: string, config: Config) {
    this.#binary = binary;
    this.#timeoutMs = config.timeoutMs;
    this.#semaphore = new Semaphore(config.maxConcurrency);
    this.description = `native CLI at ${binary}`;
  }

  async version(): Promise<string> {
    const { stdout } = await this.#exec(["--version"]);
    return stdout.trim();
  }

  async probe(path: string, request: ProbeRequest): Promise<EngineOutcome> {
    const { code, stdout, stderr } = await this.#exec([...probeArgs(request), "--", path]);
    return { exitCode: code, json: this.#parse(stdout, stderr, code) };
  }

  async probeBatch(paths: readonly string[], request: ProbeRequest): Promise<EngineOutcome[]> {
    const records = paths.map((path) => JSON.stringify({ path })).join("\n");
    const { stdout, stderr, code } = await this.#exec(
      ["--jsonl", ...probeArgs(request)],
      `${records}\n`,
    );

    const lines = stdout.split("\n").filter((line) => line.trim() !== "");
    if (lines.length !== paths.length) {
      throw new ServerError(
        "MCP_ENGINE_FAILURE",
        `expected ${paths.length} JSONL results, received ${lines.length}` +
          `${stderr.trim() ? ` (stderr: ${truncate(stderr.trim(), 400)})` : ""}`,
      );
    }

    return lines.map((line) => {
      const json = this.#parse(line, stderr, code);
      return { exitCode: exitCodeOf(json), json };
    });
  }

  async formats(): Promise<EngineOutcome> {
    return this.#discovery(["formats"]);
  }

  async targets(format: string): Promise<EngineOutcome> {
    return this.#discovery(["targets", "--format", format]);
  }

  async schema(): Promise<EngineOutcome> {
    return this.#discovery(["schema"]);
  }

  async #discovery(args: string[]): Promise<EngineOutcome> {
    const { code, stdout, stderr } = await this.#exec(args);
    return { exitCode: code, json: this.#parse(stdout, stderr, code) };
  }

  /**
   * DeckProbe writes one JSON value to stdout for every outcome, success or
   * failure, and never uses stderr for results. Anything else means the binary
   * is not the one we think it is, so stderr is surfaced for diagnosis.
   */
  #parse(stdout: string, stderr: string, code: number): unknown {
    try {
      return JSON.parse(stdout);
    } catch {
      const detail = stderr.trim() || stdout.trim() || "(no output)";
      throw new ServerError(
        "MCP_ENGINE_FAILURE",
        `engine exited with status ${code} and did not write a JSON report: ${truncate(detail, 800)}`,
      );
    }
  }

  #exec(args: string[], stdin?: string): Promise<ProcessResult> {
    return this.#semaphore.run(
      () =>
        new Promise<ProcessResult>((settle, fail) => {
          const child = spawn(this.#binary, args, { stdio: ["pipe", "pipe", "pipe"] });

          let stdout = "";
          let stderr = "";
          let overflowed = false;
          let timedOut = false;
          let hardKill: NodeJS.Timeout | undefined;

          const deadline = setTimeout(() => {
            timedOut = true;
            child.kill("SIGTERM");
            hardKill = setTimeout(() => child.kill("SIGKILL"), KILL_GRACE_MS);
          }, this.#timeoutMs);

          const done = () => {
            clearTimeout(deadline);
            if (hardKill) clearTimeout(hardKill);
          };

          child.stdout.setEncoding("utf8");
          child.stderr.setEncoding("utf8");

          child.stdout.on("data", (chunk: string) => {
            if (stdout.length + chunk.length > MAX_OUTPUT_BYTES) {
              overflowed = true;
              child.kill("SIGKILL");
              return;
            }
            stdout += chunk;
          });
          child.stderr.on("data", (chunk: string) => {
            if (stderr.length < 64 * 1024) stderr += chunk;
          });

          child.on("error", (error) => {
            done();
            fail(
              new ServerError(
                "MCP_ENGINE_FAILURE",
                `cannot run the DeckProbe engine at ${this.#binary}: ${error.message}`,
              ),
            );
          });

          child.on("close", (code, signal) => {
            done();
            if (timedOut) {
              fail(
                new ServerError(
                  "MCP_TIMEOUT",
                  `the probe exceeded the ${this.#timeoutMs} ms server deadline and was stopped`,
                  "Raise DECKPROBE_MCP_TIMEOUT_MS, or lower the probe level or budget so the engine finishes sooner.",
                ),
              );
              return;
            }
            if (overflowed) {
              fail(
                new ServerError(
                  "MCP_ENGINE_FAILURE",
                  `the engine wrote more than ${MAX_OUTPUT_BYTES} bytes and was stopped`,
                ),
              );
              return;
            }
            if (code === null) {
              fail(
                new ServerError("MCP_ENGINE_FAILURE", `the engine was killed by signal ${signal}`),
              );
              return;
            }
            settle({ code, stdout, stderr });
          });

          if (stdin !== undefined) {
            child.stdin.on("error", () => {
              // A record-level failure can close stdin before the last write
              // lands. The exit status and stdout still carry the outcome.
            });
            child.stdin.end(stdin);
          } else {
            child.stdin.end();
          }
        }),
    );
  }
}

function truncate(text: string, limit: number): string {
  return text.length <= limit ? text : `${text.slice(0, limit)}…`;
}
