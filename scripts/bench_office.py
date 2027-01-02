"""Compare release binaries without logging private paths or document values.

python3 scripts/bench_office.py BEFORE AFTER < manifest.json
The manifest maps profiles (pptx, docx, xlsx, ppt, doc, xls) to local path lists.
Only run on trusted local files. The paths and raw evidence stay in memory.
"""
import json
import math
import os
import statistics
import subprocess
import sys

COUNTS = {"ppt": "slide_count", "doc": "page_count", "xls": "sheet_count"}
EXTRA = {
    "pptx": [["--slides", "1"], ["--slides", "1", "-t", "slide_objects"],
             ["-t", "chart_part_count"]],
    "docx": [["-l", "deep", "-t", "table_count"],
             ["-l", "deep", "-c", "medium", "-O", "word.statistics_path=document-xml", "-t", "word_count,table_count"]],
    "xlsx": [["-t", "sheet_names"], ["-O", "excel.workbook_path=xml", "-t", "sheet_count"]],
}


def run(binary, args, data, size):
    process = subprocess.run([binary, "--jsonl", "--telemetry", *args],
                             input=data, capture_output=True, timeout=300)
    rows = [json.loads(line) for line in process.stdout.splitlines()]
    if len(rows) != size:
        raise RuntimeError("incomplete batch")
    values, elapsed, expanded = [], [], []
    for row in rows:
        if "execution" not in row:
            raise RuntimeError(row.get("error", {}).get("code", "missing execution"))
        values.append((row["status"], row["results"]))
        cost = row["execution"]["actual_cost"]
        elapsed.append(cost["elapsed_ms"])
        expanded.append(cost["expanded_bytes"])
    return values, elapsed, sum(expanded)


def benchmark(binaries, files, args):
    data = b"".join(json.dumps({"path": p}).encode() + b"\n" for p in files)
    timings = [[] for _ in binaries]
    reference = None
    expanded = [0] * len(binaries)
    passes = int(os.environ.get("OFFICE_BENCH_PAIRS", "2"))
    if passes < 1:
        raise ValueError("OFFICE_BENCH_PAIRS must be positive")
    for step in range(passes * 2):
        order = range(len(binaries))
        if step % 2:
            order = reversed(order)
        for i in order:
            values, elapsed, expanded[i] = run(binaries[i], args, data, len(files))
            if reference is None:
                reference = values
            for index, (old, new) in enumerate(zip(reference, values)):
                if old != new:
                    raise ValueError(f"result mismatch at row {index} for {args}")
            timings[i].append(elapsed)
    for runs, size in zip(timings, expanded):
        samples = sorted(map(statistics.median, zip(*runs)))
        yield {"median_ms": statistics.median(samples), "total_ms": sum(samples),
               "p95_ms": samples[math.ceil(len(samples) * .95) - 1], "expanded_bytes": size}


def main():
    if len(sys.argv) not in (2, 3):
        raise SystemExit("usage: bench_office.py BEFORE [AFTER] < manifest.json")
    for profile, files in json.load(sys.stdin).items():
        if not files:
            continue
        tasks = [["-t", COUNTS[profile[:3]]], ["-t", "@summary"]]
        if profile == "xls":
            tasks.append(["-t", "binary_workbook"])
        if profile in EXTRA:
            tasks += [["-l", "deep", "-t", "signature_count"], *EXTRA[profile]]
        for args in tasks:
            print(json.dumps({"profile": profile, "files": len(files), "args": args,
                              "runs": list(benchmark(sys.argv[1:], files, args))}), flush=True)


if __name__ == "__main__":
    main()
