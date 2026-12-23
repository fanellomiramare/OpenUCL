"""Reads back the Excel workbooks of OpenUCL and compares them with the values of R (see README.md).

python validation/workbooks.py <openucl> <ProUCL data folder> <output folder of arbiter.R>
"""
import collections, csv, os, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

import openpyxl

program, data, output = map(os.path.abspath, sys.argv[1:])
here = os.path.dirname(os.path.abspath(__file__))
expected = collections.defaultdict(dict)
with open(os.path.join(output, "compared.tsv"), encoding="utf-8") as lines:
    for r in csv.DictReader(lines, delimiter="\t", quoting=csv.QUOTE_NONE):
        if r["value"] != "NA" and r["kind"] == "exact" and r["ok"] == "TRUE" \
                and r["section"] != "key results" and r["column"] != "method":
            expected[r["module"], r["file"], r["case"], r["options"]][r["section"], r["row"], r["column"]] = float(r["value"])


def commands():
    """Module, file, options of the export, options of the program and whether the values are flagged."""
    for line in open(os.path.join(here, "cases.tsv"), encoding="utf-8"):
        kind, file, *f = line.rstrip("\n").split("\t") + [""] * 6
        columns = ["--value-col", f[0]] + ["--nd-flag-col", f[1] or "none"]
        groups = ["--group-col", f[2]] if f[2] else []
        if kind == "series":
            yield "ucl", file, "", columns + groups, f
            yield "btv", file, "k=1", columns + groups, f
            yield "outlier", file, "detects", columns + groups + ["--max-outliers", "3"], f
        elif kind == "one":
            yield "test1", file, f"Greater S=0 cs={f[3]} p0={f[4]}", columns + groups + ["--cs", f[3], "--p0", f[4]], f
        elif kind == "anova":
            yield "anova", file, f[2], columns + groups, f
        elif kind == "trend":
            times = ["--time-col", f[3]] if f[3] else []
            yield "trend", file, f[3], ["--value-col", f[0]] + groups + times, f


def number(cell):
    if isinstance(cell, (int, float)):
        return float(cell)
    try:
        return float(str(cell).split(" = ")[-1])
    except ValueError:
        return None


def check(command):
    module, file, options, arguments, f = command
    counts, wrong, missing = collections.Counter(), [], collections.Counter()
    with tempfile.TemporaryDirectory() as folder:
        own = os.path.join(here, file)
        run = [program, module, own if os.path.exists(own) else os.path.join(data, file), *arguments, "--out", folder, "--workbook"]
        subprocess.run(run, capture_output=True)
        books = [b for b in os.listdir(folder) if b.endswith("_results.xlsx")]
        if not books:
            return module, counts, wrong, missing
        for sheet in openpyxl.load_workbook(os.path.join(folder, books[0])).worksheets[1:]:
            rows = [[c for c in r] for r in sheet.iter_rows(values_only=True)]
            if any(str(r[0]).startswith("No result") for r in rows):
                counts["sheets without a result"] += 1
                continue
            series = next((str(r[1]) for r in rows if r[0] == "series"), "").split("    ")[0].strip()
            flag = "|ND" if f[1] else ""
            cases = [k for k in expected if k[:2] == (module, file) and k[3] == options]
            if module == "anova":
                cases = [k for k in cases if k[2] == f[0] + flag]
            else:
                point = lambda k: k[2].removesuffix("|ND").split("|")[1]
                cases = [k for k in cases if k[2].split("|")[0] == f[0].strip() or k[2].split("|")[0] == f[0]]
                cases = [k for k in cases if k[2].endswith("|ND") == bool(flag) and point(k) == (series.split(" / ")[0] if " / " in series else "")]
            if not cases:
                counts["sheets not known to R"] += 1
                continue
            if len(cases) != 1:
                counts["sheets not recognised"] += 1
                wrong.append((file, sheet.title, series, f"{len(cases)} cases"))
                continue
            values = expected[cases[0]]
            titles = {title.lower(): title for title, _, _ in values}
            header, found, section, seen = [], set(), "", collections.Counter()
            for r in rows:
                if str(r[0]).lower() in titles and all(c is None for c in r[1:]):
                    section = titles[r[0].lower()]
                if len([c for c in r if c is not None]) > 1 and all(c is None or isinstance(c, str) and number(c) is None for c in r):
                    header = r
                label = str(r[0])
                times = seen[section, label] = seen[section, label] + 1
                label += f" #{times}" if times > 1 else ""  # as the export names a repeated row
                for cell, column in list(zip(r, header))[1:]:
                    key = (section, label, column)
                    if key in values and number(cell) is not None:
                        found.add(key)
                        v = values[key]
                        counts["numbers"] += 1
                        if abs(number(cell) - v) > 6e-6 * abs(v) + 1e-12:
                            wrong.append((file, sheet.title, *key, cell, v))
            counts["sheets"] += 1
            counts["not in the workbook"] += len(values) - len(found)
            missing.update(section for section, _, _ in values.keys() - found)
    return module, counts, wrong, missing


totals, absent, failures = [collections.defaultdict(collections.Counter) for _ in range(2)] + [[]]
with ThreadPoolExecutor(12) as pool:
    for module, counts, wrong, missing in pool.map(check, commands()):
        totals[module] += counts
        absent[module] += missing
        failures += wrong
for module, counts in totals.items():
    print(module, dict(counts), "| absent:", dict(absent[module]))
for line in failures:
    print("DIFFERENT", *line, sep=" | ")
sys.exit(bool(failures) or any(c["sheets not recognised"] for c in totals.values()))
