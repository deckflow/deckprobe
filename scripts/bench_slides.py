"""Run from the repository root after cargo build --release -p deckprobe."""
import json
from math import ceil
from pathlib import Path
from statistics import median
import subprocess
import tempfile
from time import perf_counter
from zipfile import ZipFile, ZIP_DEFLATED


def make_deck(path, pages=100):
    rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
    ns = "http://schemas.openxmlformats.org/presentationml/2006/main"
    ids, links = [], []
    with ZipFile(path, "w", ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", '<Types><Override PartName="/ppt/presentation.xml" '
                   'ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/></Types>')
        for i in range(1, pages + 1):
            ids.append(f'<p:sldId id="{255+i}" r:id="r{i}"/>')
            links.append(f'<Relationship Id="r{i}" Type="{rel}/slide" Target="slides/slide{i}.xml"/>')
            pictures = ''.join(f'<p:pic><p:nvPicPr><p:cNvPr id="{j}" name="pic{j}"/>'
                               '</p:nvPicPr></p:pic>' for j in range(1, 21))
            z.writestr(f'ppt/slides/slide{i}.xml', f'<p:sld xmlns:p="{ns}"><p:cSld>'
                       f'<p:spTree>{pictures}</p:spTree></p:cSld></p:sld>')
        z.writestr('ppt/presentation.xml', f'<p:presentation xmlns:p="{ns}" xmlns:r="{rel}">'
                   f'<p:sldIdLst>{"".join(ids)}</p:sldIdLst></p:presentation>')
        z.writestr('ppt/_rels/presentation.xml.rels', f'<Relationships>{"".join(links)}</Relationships>')


def run(path, args, repeats=30):
    samples = []
    for _ in range(repeats + 1):
        start = perf_counter()
        data = subprocess.check_output(["target/release/deckprobe", "--strict", *args, path])
        report = json.loads(data)
        samples.append((perf_counter() - start) * 1000)
        results = report["results"]
        if "powerpoint.slide_count" in results:
            assert results["powerpoint.slide_count"]["value"] == 100
        for key in ["powerpoint.slide_objects", "powerpoint.slide_summary"]:
            if key in results:
                value = results[key]["value"]
                assert value["complete"] and len(value["slides"]) == (100 if "all" in args else 1)
                assert all(s["object_count"] == 20 for s in value["slides"])
    times = sorted(samples[1:])
    return dict(args=args, runs=repeats, median_ms=round(median(times), 3),
                p95_ms=round(times[ceil(repeats * .95)-1], 3),
                expanded_bytes=report["execution"]["actual_cost"]["expanded_bytes"],
                paths=report["execution"]["paths"])


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        path = Path(temp) / "bench.pptx"
        make_deck(path)
        cases = [["-t", "slide_count"], ["--slides", "50"], ["--slides", "all"],
                 ["--slides", "50", "-t", "slide_objects"],
                 ["--slides", "50", "-t", "slide_count,slide_summary,slide_objects"]]
        print(json.dumps([run(path, args) for args in cases], indent=2))
