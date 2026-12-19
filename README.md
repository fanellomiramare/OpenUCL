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

Quick start (works identically on all three systems):

```sh
openucl summary wells.csv                 # descriptive statistics, batch over all series
openucl gof data.xlsx --value-col TCE     # goodness of fit (Shapiro-Wilk, Lilliefors, gamma)
openucl ucl data.xlsx --nd-flag-col C     # UCL/EPC suite with recommendation sheet
openucl btv data.csv --value-sep '|'      # background values: UPL, UTL, USL
openucl ndstats wells.csv                 # Kaplan-Meier, ROS, DL/2 with nondetects
```

Older releases and changelogs: [Releases](https://github.com/fanellomiramare/OpenUCL/releases).

> [!NOTE]
> **v0.16.1 corrects results for data with nondetects — please update.** LROS
> and GROS UCLs could be wrong with several detection limits or unsorted
> detects, ProUCL 0/1 nondetect columns could be read as all detected, and the
> KM-gamma limits now match ProUCL 5.2. Before/after values in the
> [v0.16.1 release notes](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.16.1);
> coming from v0.15.x, read the
> [v0.16.0 notes](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.16.0) too.

---

## Why OpenUCL

| | ProUCL 5.2 | OpenUCL |
|---|---|---|
| Platform | Windows only | Windows, macOS, Linux |
| Data layout | one series per column | one series per **row** (packed values) + classic layout |
| Scale | in-memory Excel sheet | streaming, batch over thousands of series |
| Automation | none | full CLI, exit codes, scriptable |
| Reproducibility | fixed output sheets | self-documenting sheets: command, options, seed, input hash |
| License | free, closed source | open source (Apache-2.0) |
| Distribution | Windows installer | ready-to-run executables for all 3 OS |

### Beyond ProUCL: exact critical values

Where ProUCL relies on tabulated or approximated critical values, OpenUCL
computes them exactly. Within the range covered by ProUCL's tables the two
agree to display precision; outside that range, OpenUCL remains exact. The
Land, tolerance-factor, Shapiro-Wilk and percentile rows are golden-locked
against live ProUCL 5.2 output at Full Precision (seven decimals),
verification campaigns of November 2026; the Dixon row is checked against
the published tables. Shapiro-Wilk and the KM BCA bootstrap are the exceptions
to "agree to display precision": there ProUCL's own result is off (see their rows).

| Method | ProUCL 5.2 | OpenUCL |
|---|---|---|
| Land's H-UCL | H interpolated from Land's (1975) tables; 90% and 95% levels only (H-UCL +3.6% vs exact at n = 55, +5.3% at n = 56, +19% for the KM H-UCL of the very skewed TRS example, log sd 3.29) | exact H for any sample size and confidence level (conditional-t polar integration) |
| UTL tolerance factor K | tabulated for n ≤ 30 (2.309 vs exact 2.30929 at n = 24), Natrella approximation beyond (−0.28% vs exact at n = 56) | exact noncentral-t K for any n, confidence level and coverage — no table/approximation switch |
| Dixon outlier test | tabulated critical values (historical tables, e.g. Gilbert 1987) | exact critical values by integration of order-statistic ratios (n ≤ 25, any α) |
| Shapiro-Wilk W | the published 1965 weights and critical values up to n = 50, Royston's 1982 approximation (AS 181, with Blom scores) above — both reproduced to 7 decimals on live ProUCL output. For n > 20 those weights drift from the exact Shapiro-Wilk weights (largest weight +0.024 at n = 50), so W is off: silver n = 56 gives 0.2058 where the exact W is 0.1836. Conclusions can differ near the cut-off | Royston's 1995 revision (AS R94), the algorithm in R and scipy (identical to 7 decimals on 5 data sets): within 2·10⁻⁴ of the exact W (computed from the exact weights) on every data set checked |
| Wilcoxon signed-rank | tabulated exact critical values for n ≤ 20, normal approximation above (Technical Guide §6.6.4, eq. 6-4) | exact up to n = 1000, the same normal approximation above |
| BCA bootstrap of the KM mean | below the BCA computed by R's `boot` package on all three data sets checked, and below ProUCL's own percentile bootstrap on one (TRS: 12 625 vs 12 698) although the data are right-skewed. R gives 1.287, 13 868 and 0.0707 where ProUCL prints 1.226, 12 625 and 0.0673 (Oahu, TRS, Blood_PB) | the Technical Guide's own formulas (eq. 4-14 to 4-17), in agreement with R within bootstrap noise (1.308, 14 305 and 0.0709) |
| Nonparametric percentile | Excel PERCENTILE.INC convention — while the TG's own worked example contradicts the TG text (it uses p·n) | same Excel convention as ProUCL, with the TG discrepancy documented |

## What OpenUCL computes today

Validated against the worked examples of the public ProUCL 5.2 Technical Guide and
against live ProUCL 5.2 output (the golden tests embed the original sample data
sets and run in full on every machine and in CI):

- **Descriptive statistics** — batch over every series of a file (packed or long layout)
- **Goodness of fit** — Shapiro-Wilk (Royston AS R94), Lilliefors K-S (critical
  values from the Abdi & Molin 2007 table cited by the Technical Guide for n ≤ 50,
  their large-sample formula above); gamma Anderson-Darling and K-S with the
  Singh, Singh & Iaci critical values
- **UCLs/EPCs** — Student's t, modified-t, jackknife, CLT, adjusted CLT, Chebyshev,
  approximate and adjusted gamma, bootstrap (standard, percentile, BCA, bootstrap-t;
  seeded xoshiro256**, seed printed on every sheet), with and without nondetects
  (KM, KM-gamma, KM H-UCL, LROS, GROS)
- **UCL recommendation** — the ProUCL 5.2 decision flowcharts (Technical Guide,
  Appendix C): goodness of fit at the flowchart levels (normal 1%, gamma 5%,
  lognormal 10%), then the suggested 95% UCL by distribution, sample size and
  skewness; the reasoning is printed on the sheet. Matched on live ProUCL 5.2
  sheets for data sets without nondetects and, with nondetects, for the normal
  and the two KM-gamma branches; the other nondetect branches follow the flowcharts
- **Background values (BTVs)** — upper percentiles, UPL1/UPLk/UPLk-mean, UTL 95-95
  (exact noncentral-t tolerance factor), USLs for full and censored data sets
  (normal, lognormal, gamma WH/HW), nonparametric limits with achieved confidence
- **Nondetect estimation** — Kaplan-Meier, robust ROS (LROS/GROS) with Helsel-Cohn
  plotting positions, DL/2. KM, KM-gamma, LROS and GROS results match live ProUCL 5.2
  output on three of its example files (Oahu, TRS, Blood_PB)
- **Batch output** — `-o` folder mode on every analysis module: per-series sheets,
  summary CSV and Excel (XLSX) with a run-info header; `--bundle` writes one
  combined file ([walkthrough](docs/format-packed.md#a-complete-batch-example)).
  A series that cannot be analysed (e.g. all values identical) gets a summary
  row with the reason and the batch goes on
- **Outlier tests** — Dixon (n ≤ 25) and Rosner (n ≥ 25)
- **One-sample hypothesis tests** — Student's t, exact sign test, Wilcoxon
  signed-rank (exact up to n = 1000)
- **Two-sample hypothesis tests** — Student's t (pooled), Satterthwaite,
  Wilcoxon-Mann-Whitney, F test, Gehan, Tarone-Ware (with nondetects)
- **ANOVA & trend** — one-way ANOVA, Kruskal-Wallis, Mann-Kendall, Theil-Sen
  (median of all pairwise slopes, up to n = 5000), OLS
- **Historical methods** — MVUE of the lognormal mean (Finney/Bradu-Mundlak),
  Chebyshev (MVUE), Hall's skewness-adjusted bootstrap, Land's exact H-UCL
  (1975 conditional-t polar integration; ProUCL computes the same statistic by
  table interpolation, which deviates from the exact values for sample sizes
  beyond the table range)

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
