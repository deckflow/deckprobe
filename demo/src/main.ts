import {
  formats,
  probe,
  schema,
  targets as targetsForFormat,
  version,
} from "deckprobe";
import {
  createDeckProbeWorker,
  type DeckProbeWorker,
} from "deckprobe/worker";
import type {
  BudgetOverrides,
  Confidence,
  Evidence,
  FormatsReport,
  ProbeCallOptions,
  ProbeLevel,
  ProbeReport,
  ProbeResult,
  TargetsReport,
  TargetSpecReport,
} from "deckprobe";
import "./styles.css";

/* --------------------------------------------------------- constants ---- */

interface Preset {
  id: string;
  title: string;
  selectors: string[];
  level: ProbeLevel;
  desc: string;
}

const PRESETS: Preset[] = [
  {
    id: "summary",
    title: "Document summary",
    selectors: ["@summary"],
    level: "metadata",
    desc: "Identity, metadata, primary structure",
  },
  {
    id: "header",
    title: "Fast identity",
    selectors: ["@header"],
    level: "header",
    desc: "Lowest-cost identity targets only",
  },
  {
    id: "security",
    title: "Security review",
    selectors: ["@security"],
    level: "metadata",
    desc: "Encryption, macros, signatures, links",
  },
  {
    id: "deep",
    title: "Deep inspection",
    selectors: ["@all"],
    level: "deep",
    desc: "Every target at the deep level",
  },
];

const SELECTORS = [
  "@summary",
  "@default",
  "@security",
  "@structure",
  "@assets",
  "@quality",
  "@format",
  "@header",
  "@all",
];

const LEVELS: ProbeLevel[] = ["header", "metadata", "deep"];
const CONFIDENCES: Confidence[] = ["none", "low", "medium", "high", "exact"];

const THREADS = [
  { id: "worker", label: "Module Worker" },
  { id: "main", label: "Main thread" },
];

const MODE_NOTE: Record<string, string> = {
  worker:
    "Default for user files and deep probes. Adds byte-copy and message cost, keeps the UI thread free.",
  main: "Lowest transport overhead. Only for probes small enough to fit the interaction budget.",
};

const TABS = [
  { id: "evidence", label: "Evidence" },
  { id: "plan", label: "Plan" },
  { id: "catalog", label: "Catalog" },
  { id: "json", label: "JSON" },
];

/** Synthetic documents from public/samples — see scripts/make-samples.mjs. */
const SAMPLES = [
  { file: "deckprobe-sample.pptx", ext: "pptx", meta: "4 slides · 16:9 · synthetic" },
  { file: "deckprobe-sample.docx", ext: "docx", meta: "2 pages · 1 table · synthetic" },
  { file: "deckprobe-sample.xlsx", ext: "xlsx", meta: "2 sheets · synthetic" },
  { file: "deckprobe-sample.pdf", ext: "pdf", meta: "2 pages · PDF 1.7 · synthetic" },
];

/** Probes routinely finish in well under 100ms; hold the run state long enough
 *  that the phase readout is legible rather than a flash. */
const RUN_MIN_MS = 620;

const state = {
  file: undefined as File | undefined,
  sampleFile: undefined as string | undefined,
  selectors: new Set<string>(["@summary"]),
  customTargets: [] as string[],
  level: "metadata" as ProbeLevel,
  thread: "worker" as "worker" | "main",
  minimumConfidence: "none" as Confidence,
  telemetry: true,
  allowPiggyback: true,
  tab: "evidence",
  filter: "all" as "all" | "unresolved",
  busy: false,
  report: undefined as ProbeReport | undefined,
  result: undefined as ProbeResult | undefined,
};

let worker: DeckProbeWorker | undefined;

/* ------------------------------------------------------------ helpers --- */

function el<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (!node) throw new Error(`missing element #${id}`);
  return node as T;
}

const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
const delay = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

const fileInput = el<HTMLInputElement>("file-input");
const platen = el<HTMLLabelElement>("platen");
const probeButton = el<HTMLButtonElement>("probe-button");
const planButton = el<HTMLButtonElement>("plan-button");
const statusLine = el<HTMLParagraphElement>("status");
const customInput = el<HTMLInputElement>("custom-target-input");
const customList = el<HTMLUListElement>("custom-target-list");

function setStatus(text: string): void {
  statusLine.textContent = text;
}

function formatBytes(bytes: number): [string, string] {
  if (bytes < 1024) return [String(bytes), "B"];
  if (bytes < 1024 * 1024) return [(bytes / 1024).toFixed(1), "KB"];
  return [(bytes / (1024 * 1024)).toFixed(2), "MB"];
}

function bytesLabel(bytes: number): string {
  const [value, unit] = formatBytes(bytes);
  return `${value} ${unit}`;
}

/** Telemetry reports sub-millisecond floats; never surface the binary tail. */
function roundMs(ms: number): number {
  return Math.round(ms * 10) / 10;
}

function extensionOf(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot === -1 ? "?" : name.slice(dot + 1).toLowerCase();
}

/* -------------------------------------------------------- chip groups --- */

interface ChipOption {
  id: string;
  label: string;
}

/**
 * Builds a group once and thereafter only mutates attributes. Rebuilding the
 * row on activation would move focus to <body> and strand keyboard users.
 */
function chipGroup(
  rowId: string,
  options: ReadonlyArray<ChipOption>,
  mode: "single" | "multi",
  className: string,
  isSelected: (id: string) => boolean,
  onActivate: (id: string) => void,
  decorate?: (button: HTMLButtonElement, id: string) => void,
): () => void {
  const row = el<HTMLDivElement>(rowId);
  const chips = options.map((option) => {
    const chip = document.createElement("button");
    chip.type = "button";
    chip.className = className;
    chip.dataset.id = option.id;
    if (mode === "single") chip.setAttribute("role", "radio");
    if (decorate) decorate(chip, option.id);
    else chip.textContent = option.label;
    chip.addEventListener("click", () => {
      onActivate(option.id);
      sync();
    });
    return chip;
  });
  row.replaceChildren(...chips);

  function sync(): void {
    for (const chip of chips) {
      const on = isSelected(chip.dataset.id as string);
      if (mode === "single") {
        chip.setAttribute("aria-checked", String(on));
        // Roving tabindex: the group is one tab stop, arrows move within it.
        chip.tabIndex = on ? 0 : -1;
      } else {
        chip.setAttribute("aria-pressed", String(on));
      }
    }
    if (mode === "single" && !chips.some((chip) => chip.tabIndex === 0)) {
      chips[0].tabIndex = 0;
    }
  }

  if (mode === "single") {
    row.addEventListener("keydown", (event: KeyboardEvent) => {
      const index = chips.indexOf(document.activeElement as HTMLButtonElement);
      if (index === -1) return;
      let next: number;
      switch (event.key) {
        case "ArrowRight":
        case "ArrowDown":
          next = (index + 1) % chips.length;
          break;
        case "ArrowLeft":
        case "ArrowUp":
          next = (index - 1 + chips.length) % chips.length;
          break;
        case "Home":
          next = 0;
          break;
        case "End":
          next = chips.length - 1;
          break;
        default:
          return;
      }
      event.preventDefault();
      onActivate(chips[next].dataset.id as string);
      sync();
      chips[next].focus();
    });
  }

  sync();
  return sync;
}

/* ------------------------------------------------------ request state --- */

function effectiveTargets(): string[] {
  return [...state.selectors, ...state.customTargets];
}

/** The preset cards are a shortcut into (selectors + level); if the advanced
 *  controls drift away from every preset, none of the cards stays lit. */
function activePresetId(): string | undefined {
  return PRESETS.find(
    (preset) =>
      preset.level === state.level &&
      preset.selectors.length === state.selectors.size &&
      preset.selectors.every((selector) => state.selectors.has(selector)) &&
      state.customTargets.length === 0,
  )?.id;
}

function readBudget(): BudgetOverrides | undefined {
  const fields: Array<[keyof BudgetOverrides, string]> = [
    ["maxPhysicalBytes", "budget-physical"],
    ["maxExpandedBytes", "budget-expanded"],
    ["maxArchiveEntries", "budget-entries"],
    ["timeoutMs", "budget-timeout"],
  ];
  const budget: BudgetOverrides = {};
  let provided = false;
  for (const [key, id] of fields) {
    const raw = el<HTMLInputElement>(id).value.trim();
    if (!raw) continue;
    const value = Number(raw);
    if (!Number.isFinite(value) || value < 0) continue;
    budget[key] = value;
    provided = true;
  }
  return provided ? budget : undefined;
}

function buildOptions(planOnly = false): ProbeCallOptions {
  const options: ProbeCallOptions = {
    targets: effectiveTargets(),
    level: state.level,
  };
  if (state.telemetry) options.telemetry = true;
  if (!state.allowPiggyback) options.allowPiggyback = false;
  if (state.minimumConfidence !== "none") {
    options.minimumConfidence = state.minimumConfidence;
  }
  const budget = readBudget();
  if (budget) options.budget = budget;
  if (planOnly) options.planOnly = true;
  return options;
}

function renderSnippet(): void {
  const options = buildOptions();
  const isWorker = state.thread === "worker";
  el<HTMLSpanElement>("snippet-import").textContent = isWorker
    ? '"deckprobe/worker"'
    : '"deckprobe"';
  const call = isWorker ? "worker.probe" : "probe";
  el<HTMLPreElement>("snippet-body").textContent =
    `const report = await ${call}(file, ${JSON.stringify(options, null, 2)});`;
}

function refreshActions(): void {
  const ready = !state.busy && !!state.file && effectiveTargets().length > 0;
  probeButton.disabled = !ready;
  planButton.disabled = !ready;
  probeButton.textContent = state.busy ? "Probing…" : "Run probe";
}

function refreshSteps(): void {
  const step1 = el<HTMLDivElement>("step-1");
  const step2 = el<HTMLDivElement>("step-2");
  const step3 = el<HTMLDivElement>("step-3");

  step1.className = `step ${state.file ? "is-done" : "is-active"}`;
  el<HTMLSpanElement>("step-1-note").textContent = state.file
    ? state.file.name
    : "no document";

  const targets = effectiveTargets();
  step2.className = `step ${state.file ? (state.result ? "is-done" : "is-active") : ""}`;
  el<HTMLSpanElement>("step-2-note").textContent =
    `${targets.length === 1 ? targets[0] : `${targets.length} selectors`} · ${state.level}`;

  step3.className = `step ${state.result ? "is-active" : ""}`;
  el<HTMLSpanElement>("step-3-note").textContent = state.busy
    ? "running"
    : state.result
      ? state.result.status
      : "idle";
}

function refreshRequest(): void {
  renderSnippet();
  refreshActions();
  refreshSteps();
  syncPresets();
  syncSelectors();
  syncLevels();
}

/* ------------------------------------------------------------- input ---- */

function acceptFile(file: File | undefined, sampleFile?: string): void {
  if (!file) return;
  if (file.size === 0) {
    setStatus(`${file.name} is empty — there are no bytes to probe.`);
    return;
  }
  state.file = file;
  state.sampleFile = sampleFile;

  const selection = el<HTMLDivElement>("selection");
  selection.classList.add("has-file");
  el<HTMLSpanElement>("sel-badge").textContent = extensionOf(file.name);
  el<HTMLElement>("sel-name").textContent = file.name;
  el<HTMLElement>("sel-meta").textContent =
    `${bytesLabel(file.size)} · ready to probe`;

  syncSamples();
  refreshRequest();
  setStatus("Ready to probe.");
}

function renderSamples(): void {
  syncSamples = chipGroup(
    "samples-row",
    SAMPLES.map((sample) => ({ id: sample.file, label: sample.file })),
    "multi",
    "filerow",
    (id) => state.sampleFile === id,
    (id) => {
      const sample = SAMPLES.find((entry) => entry.file === id);
      if (sample) void loadSample(sample);
    },
    (button, id) => {
      const sample = SAMPLES.find((entry) => entry.file === id) as (typeof SAMPLES)[number];
      const ext = document.createElement("span");
      ext.className = "filerow-ext";
      ext.textContent = sample.ext;
      const copy = document.createElement("span");
      copy.className = "filerow-copy";
      const name = document.createElement("strong");
      name.textContent = sample.file;
      const meta = document.createElement("small");
      meta.textContent = sample.meta;
      copy.append(name, meta);
      const tick = document.createElement("span");
      tick.className = "filerow-tick";
      tick.textContent = "●";
      button.append(ext, copy, tick);
    },
  );
}

async function loadSample(sample: (typeof SAMPLES)[number]): Promise<void> {
  if (state.busy) return;
  setStatus(`Loading ${sample.file}…`);
  try {
    // Same-origin static asset; it becomes a File and takes the identical path
    // a user-picked document takes.
    const response = await fetch(`${import.meta.env.BASE_URL}samples/${sample.file}`);
    if (!response.ok) throw new Error(`sample fetch failed (${response.status})`);
    const blob = await response.blob();
    fileInput.value = "";
    acceptFile(new File([blob], sample.file, { type: blob.type }), sample.file);
    await runProbe(false);
  } catch (error) {
    setStatus(error instanceof Error ? error.message : String(error));
  }
}

function addCustomTarget(raw: string): void {
  const value = raw.trim();
  if (!value) return;
  if (state.selectors.has(value) || state.customTargets.includes(value)) {
    setStatus(`${value} is already requested.`);
    return;
  }
  state.customTargets.push(value);
  customInput.value = "";
  renderCustomTargets();
  refreshRequest();
}

function renderCustomTargets(): void {
  customList.replaceChildren(
    ...state.customTargets.map((target) => {
      const item = document.createElement("li");
      const name = document.createElement("span");
      name.textContent = target;
      const remove = document.createElement("button");
      remove.type = "button";
      remove.className = "tag-remove";
      remove.textContent = "×";
      remove.setAttribute("aria-label", `Remove target ${target}`);
      remove.addEventListener("click", () => {
        state.customTargets = state.customTargets.filter((t) => t !== target);
        renderCustomTargets();
        refreshRequest();
        customInput.focus();
      });
      item.append(name, remove);
      return item;
    }),
  );
}

/* ------------------------------------------------------------ result ---- */

function showOnly(section: "empty" | "running" | "report" | "error"): void {
  el<HTMLDivElement>("empty").hidden = section !== "empty";
  el<HTMLDivElement>("running").hidden = section !== "running";
  el<HTMLDivElement>("report").hidden = section !== "report";
  el<HTMLDivElement>("errorbox").hidden = section !== "error";
}

function formatValue(value: unknown): string {
  if (value === undefined) return "—";
  return typeof value === "string" ? value : JSON.stringify(value);
}

function evidenceRow(evidence: Evidence): HTMLDivElement {
  const row = document.createElement("div");
  row.className = "trow";
  const resolved =
    evidence.status === "resolved" || evidence.status === "estimated";
  if (!resolved) row.classList.add("is-unresolved");

  const target = document.createElement("code");
  target.textContent = evidence.target;
  target.title = evidence.target;

  const value = document.createElement("span");
  value.className = "tvalue";
  value.textContent = resolved ? formatValue(evidence.value) : "—";
  value.title = resolved ? formatValue(evidence.value) : "";

  const status = document.createElement("span");
  status.className = `tstatus is-${
    evidence.status === "resolved"
      ? "resolved"
      : evidence.status === "estimated"
        ? "estimated"
        : evidence.status === "failed" || evidence.status === "invalid"
          ? "failed"
          : "unknown"
  }`;
  status.textContent = evidence.status;

  const confidence = document.createElement("span");
  confidence.className = `tconf ${
    evidence.confidence === "exact"
      ? "is-exact"
      : evidence.confidence === "medium"
        ? "is-medium"
        : ""
  }`;
  confidence.textContent = evidence.confidence;

  const path = document.createElement("span");
  path.className = "tpath";
  path.textContent = evidence.source || evidence.path || "—";
  path.title = `${evidence.source} · ${evidence.path}`;

  row.append(target, value, status, confidence, path);
  return row;
}

function renderEvidence(): void {
  const rows = el<HTMLDivElement>("evidence-rows");
  const empty = el<HTMLDivElement>("evidence-empty");
  const report = state.report;

  if (!report) {
    rows.replaceChildren();
    empty.hidden = false;
    empty.textContent = "No rows.";
    el<HTMLParagraphElement>("evidence-summary").textContent =
      "Evidence appears after a probe.";
    el<HTMLDivElement>("diagnostics").replaceChildren();
    return;
  }

  const all = Object.values(report.results);
  const visible =
    state.filter === "all"
      ? all
      : all.filter(
          (evidence) =>
            evidence.status !== "resolved" && evidence.status !== "estimated",
        );

  rows.replaceChildren(...visible.map(evidenceRow));
  empty.hidden = visible.length > 0;
  empty.textContent =
    state.filter === "unresolved"
      ? "Every requested target resolved."
      : "No rows.";

  const resolved = all.filter(
    (evidence) =>
      evidence.status === "resolved" || evidence.status === "estimated",
  ).length;
  el<HTMLParagraphElement>("evidence-summary").textContent =
    `${resolved} of ${all.length} targets resolved · ${report.execution.probe_level} level`;

  const diagnostics = report.diagnostics ?? [];
  const host = el<HTMLDivElement>("diagnostics");
  if (diagnostics.length === 0) {
    host.replaceChildren();
  } else {
    const list = document.createElement("ul");
    list.append(
      ...diagnostics.map((diagnostic) => {
        const item = document.createElement("li");
        if (diagnostic.level === "error") item.classList.add("is-error");
        const level = document.createElement("span");
        level.className = "diag-level";
        level.textContent = diagnostic.level;
        const code = document.createElement("span");
        code.className = "diag-code";
        code.textContent = diagnostic.code;
        const message = document.createElement("span");
        message.className = "diag-message";
        message.textContent = diagnostic.message;
        item.append(level, code, message);
        return item;
      }),
    );
    host.replaceChildren(list);
  }
}

function renderPlan(): void {
  const host = el<HTMLDivElement>("plan-cards");
  const summary = el<HTMLParagraphElement>("plan-summary");
  const report = state.report;

  if (!report) {
    host.replaceChildren();
    summary.textContent = "Run a probe to see the paths the planner selected.";
    return;
  }

  const paths = report.execution.paths ?? [];
  const byPath = new Map<string, Evidence[]>();
  for (const evidence of Object.values(report.results)) {
    if (!evidence.path) continue;
    const bucket = byPath.get(evidence.path);
    if (bucket) bucket.push(evidence);
    else byPath.set(evidence.path, [evidence]);
  }

  const cost = report.execution.actual_cost;
  summary.textContent =
    `The planner selected ${paths.length} read ${paths.length === 1 ? "path" : "paths"} ` +
    `for this request, at an estimated cost of ${report.execution.estimated_cost} ` +
    `and a measured ${bytesLabel(cost.physical_bytes_read)} physically read ` +
    `across ${cost.random_reads} random ${cost.random_reads === 1 ? "read" : "reads"}.`;

  host.replaceChildren(
    ...paths.map((path) => {
      const card = document.createElement("div");
      card.className = "plancard";

      const head = document.createElement("div");
      head.className = "plancard-head";
      const name = document.createElement("code");
      name.textContent = path;
      const cost = document.createElement("span");
      cost.className = "plancard-cost";
      const produced = byPath.get(path) ?? [];
      cost.textContent = `${produced.length} target${produced.length === 1 ? "" : "s"}`;
      head.append(name, cost);

      const sources = [...new Set(produced.map((e) => e.source).filter(Boolean))];
      const reason = document.createElement("p");
      reason.style.margin = "0";
      reason.style.fontSize = "12.5px";
      reason.style.lineHeight = "1.5";
      reason.style.color = "var(--muted-3)";
      reason.textContent = sources.length
        ? `Reads ${sources.join(", ")}.`
        : "Selected by the planner for this request.";

      const targets = document.createElement("div");
      targets.className = "plancard-targets";
      targets.append(
        ...produced.map((evidence) => {
          const tag = document.createElement("span");
          tag.textContent = evidence.target;
          return tag;
        }),
      );

      card.append(head, reason, targets);
      return card;
    }),
  );

  const unresolved = report.execution.unresolved_targets ?? [];
  if (unresolved.length > 0) {
    const card = document.createElement("div");
    card.className = "plancard";
    const head = document.createElement("div");
    head.className = "plancard-head";
    const name = document.createElement("code");
    name.textContent = "unresolved";
    const cost = document.createElement("span");
    cost.className = "plancard-cost";
    cost.textContent = `${unresolved.length}`;
    head.append(name, cost);
    const targets = document.createElement("div");
    targets.className = "plancard-targets";
    targets.append(
      ...unresolved.map((target) => {
        const tag = document.createElement("span");
        tag.textContent = target;
        return tag;
      }),
    );
    card.append(head, targets);
    host.append(card);
  }
}

function renderReport(result: ProbeResult, file: File): void {
  state.result = result;
  el<HTMLPreElement>("raw-json").textContent = JSON.stringify(result, null, 2);
  el<HTMLHeadingElement>("result-title").textContent = file.name;

  if (result.status === "error") {
    state.report = undefined;
    showOnly("error");
    el<HTMLSpanElement>("result-sub").textContent = "error";
    el<HTMLSpanElement>("error-code").textContent = result.error.code;
    el<HTMLElement>("error-title").textContent = "The probe could not complete.";
    el<HTMLSpanElement>("error-detail").textContent = result.error.message;
    renderEvidence();
    renderPlan();
    refreshTabCounts();
    return;
  }

  const report = result as ProbeReport;
  state.report = report;
  showOnly("report");

  const all = Object.values(report.results);
  const resolved = all.filter(
    (evidence) =>
      evidence.status === "resolved" || evidence.status === "estimated",
  ).length;
  const cost = report.execution.actual_cost;

  el<HTMLSpanElement>("result-sub").textContent =
    `${report.status} · ${state.thread === "worker" ? "module worker" : "main thread"}`;

  el<HTMLSpanElement>("sel-badge").textContent = report.driver.profile;
  el<HTMLElement>("sel-meta").textContent =
    `${bytesLabel(file.size)} · detected ${report.driver.profile}`;
  el<HTMLElement>("format-label").textContent = report.driver.profile;
  el<HTMLSpanElement>("profile-label").textContent = `driver ${report.driver.id}`;
  el<HTMLParagraphElement>("driver-title").textContent =
    `${report.input.display_name} · ${bytesLabel(report.input.file_size)}`;
  el<HTMLSpanElement>("route-line").textContent =
    `${report.execution.paths.length} read paths · ${report.execution.probe_level} level`;
  el<HTMLSpanElement>("verify-line").textContent =
    `schema v${report.schema_version} · engine ${report.tool_version}`;

  el<HTMLElement>("stat-resolved").textContent = String(resolved);
  el<HTMLSpanElement>("stat-total").textContent = `/${all.length}`;
  el<HTMLParagraphElement>("stat-status").textContent =
    report.status === "ok"
      ? "every requested target resolved"
      : `${(report.execution.unresolved_targets ?? []).length} unresolved`;

  const elapsed = cost.elapsed_ms;
  el<HTMLElement>("stat-elapsed").textContent =
    elapsed === undefined ? "—" : String(roundMs(elapsed));
  el<HTMLParagraphElement>("stat-elapsed-note").textContent =
    elapsed === undefined
      ? "enable telemetry for timings"
      : `engine time, ${state.thread === "worker" ? "worker thread" : "main thread"}`;

  const [value, unit] = formatBytes(cost.physical_bytes_read);
  el<HTMLElement>("stat-bytes").textContent = value;
  el<HTMLSpanElement>("stat-bytes-unit").textContent = unit;
  el<HTMLParagraphElement>("stat-bytes-note").textContent =
    `${bytesLabel(cost.expanded_bytes)} expanded · ${cost.random_reads} random reads`;

  renderEvidence();
  renderPlan();
  refreshTabCounts();
}

function refreshTabCounts(): void {
  const report = state.report;
  const counts: Record<string, string> = {
    evidence: report ? String(Object.keys(report.results).length) : "",
    plan: report ? String(report.execution.paths.length) : "",
    catalog: catalogCount,
    json: state.result ? "1" : "",
  };
  for (const tab of TABS) {
    const node = document.getElementById(`tab-count-${tab.id}`);
    if (node) node.textContent = counts[tab.id] ?? "";
  }
}

/* ------------------------------------------------------------- probe ---- */

const PHASES = [
  "reading bytes",
  "initializing engine",
  "planning read paths",
  "executing probe",
  "decoding envelope",
];

async function runProbe(planOnly: boolean): Promise<void> {
  const file = state.file;
  if (!file || state.busy) return;
  if (effectiveTargets().length === 0) {
    setStatus("Select at least one target.");
    return;
  }

  state.busy = true;
  refreshActions();
  refreshSteps();
  showOnly("running");

  const phase = el<HTMLSpanElement>("running-phase");
  const count = el<HTMLSpanElement>("running-count");
  const fill = el<HTMLDivElement>("track-fill");
  count.textContent = `${effectiveTargets().length} selectors · ${state.level}`;

  let step = 0;
  const advance = (): void => {
    phase.textContent = PHASES[Math.min(step, PHASES.length - 1)];
    phase.append(Object.assign(document.createElement("span"), {
      className: "caret",
      textContent: "_",
    }));
    fill.style.width = `${Math.min(90, 18 * (step + 1))}%`;
    step += 1;
  };
  advance();
  const ticker = reducedMotion.matches
    ? undefined
    : window.setInterval(advance, 130);

  setStatus(planOnly ? "Previewing plan…" : "Probing…");

  const options = buildOptions(planOnly);
  const started = performance.now();

  try {
    let result: ProbeResult;
    if (state.thread === "worker") {
      worker ??= createDeckProbeWorker();
      result = await worker.probe(file, options);
    } else {
      result = await probe(file, options);
    }

    const spent = performance.now() - started;
    if (!reducedMotion.matches && spent < RUN_MIN_MS) {
      await delay(RUN_MIN_MS - spent);
    }
    if (ticker !== undefined) window.clearInterval(ticker);
    fill.style.width = "100%";

    renderReport(result, file);
    setStatus(
      result.status === "error"
        ? "Probe returned an error."
        : planOnly
          ? "Plan preview complete."
          : "Probe complete.",
    );
  } catch (error) {
    if (ticker !== undefined) window.clearInterval(ticker);
    state.report = undefined;
    state.result = undefined;
    showOnly("error");
    el<HTMLSpanElement>("error-code").textContent = "SDK_ERROR";
    el<HTMLElement>("error-title").textContent = "The probe call threw.";
    el<HTMLSpanElement>("error-detail").textContent =
      error instanceof Error ? error.message : String(error);
    setStatus(error instanceof Error ? error.message : String(error));
  } finally {
    if (ticker !== undefined) window.clearInterval(ticker);
    state.busy = false;
    refreshActions();
    refreshSteps();
  }
}

/* ----------------------------------------------------------- catalog ---- */

let catalogCount = "";
let catalogLoaded = false;

function catalogRow(spec: TargetSpecReport): HTMLDivElement {
  const row = document.createElement("div");
  row.className = "catrow";
  if (!spec.applicable) row.classList.add("is-inapplicable");

  const id = document.createElement("code");
  id.textContent = spec.id;

  const desc = document.createElement("span");
  desc.className = "catrow-desc";
  desc.textContent = spec.description;

  const tags = document.createElement("span");
  tags.className = "catrow-tags";
  const entries = [
    { text: spec.scope, accent: false },
    { text: `${spec.cost_class} cost`, accent: false },
    {
      text: spec.applicable ? spec.supported_levels.join("/") : "n/a",
      accent: spec.applicable,
    },
  ];
  tags.append(
    ...entries.map((entry) => {
      const tag = document.createElement("span");
      tag.className = `cattag${entry.accent ? " is-accent" : ""}`;
      tag.textContent = entry.text;
      return tag;
    }),
  );

  row.append(id, desc, tags);
  return row;
}

async function loadCatalog(format: string): Promise<void> {
  const host = el<HTMLDivElement>("catalog-rows");
  try {
    const result = await targetsForFormat(format);
    if (!("targets" in result)) {
      host.replaceChildren();
      el<HTMLParagraphElement>("catalog-summary").textContent =
        result.status === "error"
          ? `${result.error.code} — ${result.error.message}`
          : "No target catalog for this format.";
      return;
    }
    const report = result as TargetsReport;
    catalogCount = String(report.targets.length);
    el<HTMLParagraphElement>("catalog-summary").textContent =
      `${report.targets.filter((t) => t.applicable).length} of ${report.targets.length} ` +
      `catalog targets are executable on ${report.driver}/${report.profile}.`;
    host.replaceChildren(...report.targets.map(catalogRow));
    refreshTabCounts();
  } catch (error) {
    host.replaceChildren();
    el<HTMLParagraphElement>("catalog-summary").textContent =
      error instanceof Error ? error.message : String(error);
  }
}

async function loadCapabilities(): Promise<void> {
  if (catalogLoaded) return;
  catalogLoaded = true;

  const select = el<HTMLSelectElement>("format-select");
  const formatsHost = el<HTMLDivElement>("formats-rows");

  try {
    const report: FormatsReport = await formats();
    formatsHost.replaceChildren(
      ...report.formats.map((entry) => {
        const row = document.createElement("div");
        row.className = "catrow";
        const driver = document.createElement("code");
        driver.textContent = entry.driver;
        const profiles = document.createElement("span");
        profiles.className = "catrow-desc";
        profiles.textContent = entry.profiles.join(" · ");
        const tags = document.createElement("span");
        tags.className = "catrow-tags";
        const tag = document.createElement("span");
        tag.className = "cattag is-accent";
        tag.textContent = entry.support;
        tags.append(tag);
        row.append(driver, profiles, tags);
        return row;
      }),
    );

    const profiles = report.formats.flatMap((entry) => entry.profiles);
    select.replaceChildren(
      ...profiles.map((profile) => {
        const option = document.createElement("option");
        option.value = profile;
        option.textContent = profile;
        return option;
      }),
    );
    const preferred = state.report?.driver.profile;
    if (preferred && profiles.includes(preferred)) select.value = preferred;
    if (profiles.length > 0) await loadCatalog(select.value);
  } catch (error) {
    el<HTMLParagraphElement>("catalog-summary").textContent =
      error instanceof Error ? error.message : String(error);
  }

  try {
    el<HTMLPreElement>("schema-json").textContent = JSON.stringify(
      await schema(),
      null,
      2,
    );
  } catch (error) {
    el<HTMLPreElement>("schema-json").textContent =
      error instanceof Error ? error.message : String(error);
  }
}

/* -------------------------------------------------------------- tabs ---- */

function renderTabs(): void {
  const host = el<HTMLDivElement>("tabs");
  host.replaceChildren(
    ...TABS.map((tab) => {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "tab";
      button.setAttribute("role", "tab");
      button.setAttribute("aria-controls", `panel-${tab.id}`);
      button.append(document.createTextNode(tab.label));
      const count = document.createElement("span");
      count.className = "tab-count";
      count.id = `tab-count-${tab.id}`;
      button.append(count);
      button.addEventListener("click", () => selectTab(tab.id));
      return button;
    }),
  );
  selectTab(state.tab);
}

function selectTab(id: string): void {
  state.tab = id;
  const buttons = [...el<HTMLDivElement>("tabs").querySelectorAll(".tab")];
  buttons.forEach((button, index) => {
    const on = TABS[index].id === id;
    button.setAttribute("aria-selected", String(on));
    (button as HTMLButtonElement).tabIndex = on ? 0 : -1;
  });
  for (const tab of TABS) {
    el<HTMLDivElement>(`panel-${tab.id}`).hidden = tab.id !== id;
  }
  if (id === "catalog") void loadCapabilities();
}

/* -------------------------------------------------------------- wire ---- */

let syncPresets: () => void = () => {};
let syncSelectors: () => void = () => {};
let syncLevels: () => void = () => {};
let syncSamples: () => void = () => {};

chipGroup(
  "thread-row",
  THREADS,
  "single",
  "",
  (id) => state.thread === id,
  (id) => {
    state.thread = id as "worker" | "main";
    el<HTMLParagraphElement>("mode-note").textContent = MODE_NOTE[id];
    refreshRequest();
  },
);
el<HTMLParagraphElement>("mode-note").textContent = MODE_NOTE[state.thread];

syncPresets = chipGroup(
  "preset-row",
  PRESETS.map((preset) => ({ id: preset.id, label: preset.title })),
  "single",
  "preset",
  (id) => activePresetId() === id,
  (id) => {
    const preset = PRESETS.find((entry) => entry.id === id);
    if (!preset) return;
    state.selectors = new Set(preset.selectors);
    state.level = preset.level;
    state.customTargets = [];
    renderCustomTargets();
    refreshRequest();
  },
  (button, id) => {
    const preset = PRESETS.find((entry) => entry.id === id) as Preset;
    const title = document.createElement("strong");
    title.textContent = preset.title;
    const code = document.createElement("small");
    code.className = "preset-code";
    code.textContent = `${preset.selectors.join(" ")} · ${preset.level}`;
    const desc = document.createElement("small");
    desc.className = "preset-desc";
    desc.textContent = preset.desc;
    button.append(title, code, desc);
  },
);

syncSelectors = chipGroup(
  "selector-row",
  SELECTORS.map((id) => ({ id, label: id })),
  "multi",
  "chip",
  (id) => state.selectors.has(id),
  (id) => {
    if (state.selectors.has(id)) state.selectors.delete(id);
    else state.selectors.add(id);
    refreshRequest();
    if (effectiveTargets().length === 0) setStatus("Select at least one target.");
  },
);

syncLevels = chipGroup(
  "level-row",
  LEVELS.map((level) => ({ id: level, label: level })),
  "single",
  "chip",
  (id) => state.level === id,
  (id) => {
    state.level = id as ProbeLevel;
    refreshRequest();
  },
);

const confidenceSelect = el<HTMLSelectElement>("confidence-select");
confidenceSelect.replaceChildren(
  ...CONFIDENCES.map((confidence) => {
    const option = document.createElement("option");
    option.value = confidence;
    option.textContent = confidence;
    return option;
  }),
);
confidenceSelect.value = state.minimumConfidence;
confidenceSelect.addEventListener("change", () => {
  state.minimumConfidence = confidenceSelect.value as Confidence;
  refreshRequest();
});

el<HTMLInputElement>("telemetry").addEventListener("change", (event) => {
  state.telemetry = (event.target as HTMLInputElement).checked;
  refreshRequest();
});

el<HTMLInputElement>("allow-piggyback").addEventListener("change", (event) => {
  state.allowPiggyback = (event.target as HTMLInputElement).checked;
  refreshRequest();
});

for (const id of ["budget-physical", "budget-expanded", "budget-entries", "budget-timeout"]) {
  el<HTMLInputElement>(id).addEventListener("input", renderSnippet);
}

el<HTMLButtonElement>("custom-target-add").addEventListener("click", () =>
  addCustomTarget(customInput.value),
);
customInput.addEventListener("keydown", (event) => {
  if (event.key !== "Enter") return;
  event.preventDefault();
  addCustomTarget(customInput.value);
});

fileInput.addEventListener("change", () => acceptFile(fileInput.files?.[0]));

// dragenter/dragleave fire for child elements too; counting keeps the
// highlight from flickering as the pointer crosses the inner text.
let dragDepth = 0;
platen.addEventListener("dragenter", (event) => {
  event.preventDefault();
  dragDepth += 1;
  platen.classList.add("is-dragover");
});
platen.addEventListener("dragover", (event) => event.preventDefault());
platen.addEventListener("dragleave", () => {
  dragDepth = Math.max(0, dragDepth - 1);
  if (dragDepth === 0) platen.classList.remove("is-dragover");
});
platen.addEventListener("drop", (event) => {
  event.preventDefault();
  dragDepth = 0;
  platen.classList.remove("is-dragover");
  acceptFile(event.dataTransfer?.files?.[0]);
});

probeButton.addEventListener("click", () => void runProbe(false));
planButton.addEventListener("click", () => void runProbe(true));

el<HTMLSelectElement>("evidence-filter").addEventListener("change", (event) => {
  state.filter = (event.target as HTMLSelectElement).value as "all" | "unresolved";
  renderEvidence();
});

el<HTMLSelectElement>("format-select").addEventListener("change", (event) => {
  void loadCatalog((event.target as HTMLSelectElement).value);
});

el<HTMLButtonElement>("copy-json").addEventListener("click", async () => {
  const button = el<HTMLButtonElement>("copy-json");
  try {
    await navigator.clipboard.writeText(el<HTMLPreElement>("raw-json").textContent ?? "");
    button.textContent = "copied";
  } catch {
    button.textContent = "copy failed";
  }
  window.setTimeout(() => {
    button.textContent = "copy";
  }, 1600);
});

el<HTMLButtonElement>("download-json").addEventListener("click", () => {
  if (!state.result) return;
  const blob = new Blob([JSON.stringify(state.result, null, 2)], {
    type: "application/json",
  });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = `${state.file?.name ?? "probe"}.json`;
  link.click();
  URL.revokeObjectURL(url);
});

window.addEventListener("pagehide", () => {
  worker?.terminate();
  worker = undefined;
});

renderSamples();
renderCustomTargets();
renderTabs();
renderEvidence();
renderPlan();
refreshRequest();

version()
  .then((engineVersion) => {
    el<HTMLElement>("engine-version").textContent = `v${engineVersion}`;
    el<HTMLElement>("runtime-label").textContent = "wasm runtime";
  })
  .catch((error: unknown) => {
    el<HTMLElement>("runtime-dot").classList.add("is-down");
    el<HTMLElement>("runtime-label").textContent = "engine offline";
    el<HTMLElement>("engine-version").textContent = "failed";
    setStatus(
      `DeckProbe engine failed to initialize: ${
        error instanceof Error ? error.message : String(error)
      }`,
    );
  });
