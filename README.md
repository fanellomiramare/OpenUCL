<div align="center">

# OpenUCL

**Open-source, cross-platform environmental statistics** — a clean-room reimplementation
of the statistical methods made popular by the U.S. EPA **ProUCL 5.2** software (desktop
interface modeled on the ProUCL workflow), designed for **large "packed" data sets**,
batch processing and full automation.

[![CI](https://github.com/fanellomiramare/OpenUCL/actions/workflows/ci.yml/badge.svg)](https://github.com/fanellomiramare/OpenUCL/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/fanellomiramare/OpenUCL)](https://github.com/fanellomiramare/OpenUCL/releases/latest)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)

**Download** — [Windows](#download) · [macOS](#download) · [Linux](#download) · [All releases](https://github.com/fanellomiramare/OpenUCL/releases)

*Not affiliated with or endorsed by the U.S. EPA. "ProUCL" is a U.S. EPA product,
referenced only to document methodological interoperability.*

</div>

---

## Download

Every release ships **self-contained, single-file executables** (no runtime to install)
built automatically by CI for all three operating systems.
👉 [Latest release](https://github.com/fanellomiramare/OpenUCL/releases/latest)

> [!IMPORTANT]
> **OpenUCL today works through the CLI only.**
> The GUI download is a graphical shell under development
> (roadmap Phase 4 — reporting & desktop GUI): it opens data files
> (packed and ProUCL-style long layout), previews them in a data grid
> and computes outlier sheets on long-layout files without nondetects —
> nondetect designation and the other analysis modules are being added.

| OS | CLI — the working interface (batch) | GUI — shell in development | Notes |
|---|---|---|---|
| **Windows** | [cli-win-x64.zip](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/cli-win-x64.zip) | [gui-win-x64.zip](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/gui-win-x64.zip) | Windows 10+ (x64). Unzip and run — nothing to install. |
| **macOS** | [cli-osx-universal.zip](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/cli-osx-universal.zip) | [gui-osx-universal.zip](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/gui-osx-universal.zip) | Native on Intel **and** Apple Silicon (universal binary). First run: right-click → *Open*, or install with the command below — no Gatekeeper warning. |
| **Linux** | [cli-linux-x64.zip](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/cli-linux-x64.zip) · [arm64](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/cli-linux-arm64.zip) | [gui-linux-x64.zip](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/gui-linux-x64.zip) · [arm64](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/gui-linux-arm64.zip) | glibc-based distributions. Unzip, `chmod +x`, run. |

> [!NOTE]
> **macOS, no Gatekeeper friction (free):** browser downloads are quarantined;
> downloads made with `curl` are not.
> ```sh
> curl -fLO https://github.com/fanellomiramare/OpenUCL/releases/latest/download/cli-osx-universal.zip
> unzip cli-osx-universal.zip && chmod +x openucl
> ./openucl --help
> ```

Quick start, with the [example files](examples/README.md) in the same folder as the
program (in Windows PowerShell write `.\openucl` instead of `./openucl`):

```sh
./openucl summary demo-packed.csv          # descriptive statistics for every series
./openucl gof demo-packed.csv              # goodness of fit (Shapiro-Wilk, Lilliefors)
./openucl ucl x-example-packed.csv         # UCLs with the recommended one
./openucl btv demo-packed.csv              # background values: UPL, UTL, USL
./openucl ndstats demo-packed.csv          # Kaplan-Meier, ROS, DL/2 with nondetects
./openucl ucl demo-packed.csv -o results   # one sheet per series + CSV and XLSX summary
```

ProUCL's own files open directly, for example its Oahu data with nondetects:

```sh
./openucl ucl Oahu.xls --value-col Arsenic --nd-flag-col D_Arsenic
```

Older releases and changelogs: [Releases](https://github.com/fanellomiramare/OpenUCL/releases).

> [!NOTE]
> **Recent versions correct results for data with nondetects — please update.**
> v0.16.2 fixes the Gehan test, wrong in every version since v0.10.0. v0.16.1 fixes
> LROS and GROS UCLs, the reading of ProUCL 0/1 nondetect columns and the KM-gamma
> limits. Before/after values in the release notes:
> [v0.16.2](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.16.2),
> [v0.16.1](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.16.1),
> [v0.16.0](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.16.0).

---

## Why OpenUCL

| | ProUCL 5.2 | OpenUCL |
|---|---|---|
| Platform | Windows only | Windows, macOS, Linux |
| Data layout | one series per column | one series per **row** (packed values) + classic layout |
| Scale | in-memory Excel sheet | batch over every series of a file; packed files are read row by row, long-layout files in memory |
| Automation | none | full CLI, exit codes, scriptable |
| Reproducibility | fixed output sheets | self-documenting sheets: command, options, seed, input hash |
| License | free, closed source | open source (Apache-2.0) |
| Distribution | Windows installer | ready-to-run executables for all 3 OS |

### Where OpenUCL differs from ProUCL

OpenUCL reproduces ProUCL 5.2. Where ProUCL's result is approximate or wrong, OpenUCL
uses the correct method and says so:

| Method | ProUCL 5.2 | OpenUCL | Effect |
|---|---|---|---|
| Land's H-UCL | H interpolated from the 1975 tables, 90% and 95% only | exact H, any n and confidence level | ProUCL's UCL from +0.2% to +19% higher in the cases checked; most with very skewed data |
| Shapiro-Wilk W | 1965 weights up to n = 50, 1982 approximation above | 1995 algorithm, as in R and scipy | W 0.2058 instead of the exact 0.1836 at n = 56; conclusions can differ near the cut-off |
| BCA bootstrap of the Kaplan-Meier mean | lower than R's `boot` package | Technical Guide formulas, agrees with R | ProUCL 5% to 9% below R on 3 data sets |
| Tolerance factor K (UTL) | table up to n = 30, approximation above | exact for any n, confidence and coverage | −0.28% at n = 56 |
| Gehan test with tied values | z depends on which sample is listed first | tied ranks averaged: same z either way | z −1.372 against −0.708 for copper in the Technical Guide's Table 6-8; same conclusion |
| Dixon, Wilcoxon signed-rank | tables of critical values; normal approximation for the signed-rank test above n = 20 | exact distributions (Dixon n ≤ 25, signed-rank n ≤ 1000) | not compared with live ProUCL output |
| Bootstrap UCLs | its own random generator | xoshiro256**, seed printed on every sheet | small random differences: usually under 1%, up to 5% for bootstrap-t |

Figures, checks and smaller differences:
[Where OpenUCL differs from ProUCL](docs/differences-from-proucl.md).

## What OpenUCL computes today

Checked against the worked examples of the public ProUCL 5.2 Technical Guide and,
for most modules, against live ProUCL 5.2 output. The tests embed the original data
sets and run in CI on all three operating systems.

- **Descriptive statistics**
- **Goodness of fit** — normal and lognormal (Shapiro-Wilk, Lilliefors), gamma
  (Anderson-Darling, Kolmogorov-Smirnov)
- **UCLs/EPCs** — Student's t, modified-t, CLT, Chebyshev, gamma, lognormal (Land's
  H-UCL, MVUE), bootstrap (standard, percentile, BCA, bootstrap-t, Hall)
- **UCLs with nondetects** — Kaplan-Meier (t, z, Chebyshev, bootstrap, gamma, H-UCL),
  LROS and GROS
- **UCL recommendation** — the ProUCL 5.2 decision flowcharts, with the reasoning
  printed on the sheet. With nondetects, three branches are confirmed on live
  ProUCL output (normal and the two KM-gamma ones)
- **Background values** — percentiles, UPLs, UTLs and USLs, with and without nondetects
- **Nondetect estimates** — Kaplan-Meier, LROS, GROS, DL/2
- **Outlier tests** — Dixon (n ≤ 25) and Rosner (n ≥ 25)
- **Hypothesis tests** — one sample (t, sign, Wilcoxon signed-rank); two samples
  (t, Satterthwaite, F, Wilcoxon-Mann-Whitney); with nondetects Tarone-Ware and Gehan
- **ANOVA and trend** — one-way ANOVA, Kruskal-Wallis, Mann-Kendall, Theil-Sen, OLS
- **Batch output** — one sheet per series plus CSV and XLSX summaries
  ([walkthrough](docs/format-packed.md#a-complete-batch-example)); a series that cannot
  be analysed gets a row with the reason and the batch goes on

### Current limits

- In ProUCL but not yet here: goodness of fit with nondetects, Wilcoxon-Mann-Whitney
  with nondetects, graphs.
- Long-layout files: one nondetect column applies to every value column, so files with
  one per variable must be analysed one variable at a time.
- The desktop GUI only computes outlier sheets, for data without nondetects.

## Roadmap to 1.0-beta

| Phase | Component | Subtasks | Status |
|---|---|---|---|
| 1 | Data engine | packed format, ProUCL-compatible long layout, CSV/XLSX/XLS | ✅ v0.2–v0.7 |
| 1 | Descriptive stats & GOF | normal/lognormal/gamma, Shapiro-Wilk, Lilliefors, A-D | ✅ v0.2 |
| 2 | UCLs/EPCs | t, modified-t, CLT, gamma, bootstrap, KM, ROS, Land, Hall; ProUCL 5.2 recommendation flowcharts | ✅ v0.5–v0.16 |
| 2 | Background values | percentiles, UPL1/UPLk, UTL 95-95, USL, KM-based with NDs | ✅ v0.7–v0.10 |
| 2 | Parametric USLs | d2max critical values, USL with nondetects | ✅ v0.14 |
| 3 | Outlier tests | Dixon (exact critical values), Rosner | ✅ v0.8 |
| 3 | Hypothesis tests | one- & two-sample, with nondetects, ANOVA/Kruskal-Wallis, trend | ✅ v0.8–v0.10 |
| 3 | Historical methods | MVUE, Chebyshev (MVUE), Hall's bootstrap, Land's exact H-UCL | ✅ v0.11–v0.12 |
| 4 | Batch output & reports (CLI) | per-series sheets, summary tables (CSV + XLSX), bundle mode, output folders | ✅ v0.15.1–v0.15.3 |
| 4 | Desktop GUI | document model, file loading, data grid, outlier module | 🔄 started (v0.16.0) |
| 5 | Graphs | Q-Q plots, box plots, histograms, time series | ⬜ planned |
| 6 | Validation campaign → 1.0.0-beta | 28 ProUCL reference data sets, side-by-side comparison | ⬜ planned |

Phases 1–3 — the statistical engine — are complete and shipping, and the
CLI side of Phase 4 (batch output) is done. The upcoming work is the
desktop GUI (Phase 4), graphs (Phase 5) and the validation campaign that
leads to 1.0.0-beta (Phase 6).

Every phase ships runnable CLI executables — see the
[Releases](https://github.com/fanellomiramare/OpenUCL/releases) page for the
version-by-version changelog.

## Documentation

- [Packed series format](docs/format-packed.md) — one series per row, nondetects as `<DL`,
  with the complete batch-output walkthrough
- [Where OpenUCL differs from ProUCL](docs/differences-from-proucl.md) — every known
  difference, with figures and checks
- [Examples](examples/README.md) — ready-made inputs and the exact commands to try them
- [ProUCL Technical Guide 5.2](https://www.epa.gov/land-research/proucl-software) —
  the methodological reference (public domain); each implementation cites the
  equations it reproduces

## Building from source

Requirements: [.NET SDK 8.0](https://dotnet.microsoft.com/download/dotnet/8.0).

```sh
git clone https://github.com/fanellomiramare/OpenUCL.git
cd OpenUCL
dotnet build
dotnet test
```

## Contributing

Contributions are welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) first —
in particular the **contribution policy**: OpenUCL's statistical code must never be
derived from the ProUCL binaries; the UI workflow is modeled on the ProUCL application
by black-box observation only (ProUCL embeds licensed third-party components, so its
binaries are never decompiled or disassembled). The people and agents behind the project are listed in
[CONTRIBUTORS.md](CONTRIBUTORS.md).

## License and disclaimer

[Apache-2.0](LICENSE) · [Full disclaimer](DISCLAIMER.md).

OpenUCL is an independent open-source project, **not** affiliated with, endorsed by
or sponsored by the U.S. EPA. All methods are implemented from publicly available
documentation (the ProUCL Technical Guide and User Guide, works of the U.S. Federal
Government) and peer-reviewed literature, with citations in the code. Statistical
results can drive regulatory decisions: always validate critical results and consult
a qualified statistician when in doubt.
