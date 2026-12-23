<div align="center">

# OpenUCL

**Open-source, cross-platform environmental statistics** — a clean-room reimplementation
of the statistical methods made popular by the U.S. EPA **ProUCL 5.2** software, designed
for **large "packed" data sets**, batch processing and full automation. Written in Rust:
one small program, nothing to install.

[![CI](https://github.com/fanellomiramare/OpenUCL/actions/workflows/ci.yml/badge.svg)](https://github.com/fanellomiramare/OpenUCL/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/fanellomiramare/OpenUCL)](https://github.com/fanellomiramare/OpenUCL/releases/latest)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)

**Download** — [Windows](#download) · [macOS](#download) · [Linux](#download) · [All releases](https://github.com/fanellomiramare/OpenUCL/releases)

*Not affiliated with or endorsed by the U.S. EPA. "ProUCL" is a U.S. EPA product,
referenced only to document methodological interoperability.*

</div>

---

## Download

Each release has two executables per system, built and tested by CI: the command line
and the window, a preview that computes UCLs/EPCs, background values, general statistics,
goodness of fit, outlier tests, hypothesis tests, ANOVA, trend and minimum sample sizes, and draws
[graphs](docs/graphs.md). 👉 [Latest release](https://github.com/fanellomiramare/OpenUCL/releases/latest)

| System | Command line | Window (preview) | Notes |
|---|---|---|---|
| **Windows** | [cli-win-x64.zip](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/cli-win-x64.zip) | [gui-win-x64.zip](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/gui-win-x64.zip) | Windows 10 or later (x64). Unzip and run. |
| **macOS** | [cli-osx-universal.zip](https://github.com/fanellomiramare/OpenUCL/releases/latest) | [gui-osx-universal.zip](https://github.com/fanellomiramare/OpenUCL/releases/latest) | Intel and Apple Silicon. Its files join a release later than the others, when GitHub has a free Mac to test them: if they are not there yet, take them from the [previous one](https://github.com/fanellomiramare/OpenUCL/releases). Install with the commands below to avoid the Gatekeeper warning. |
| **Linux** | [cli-linux-x64.zip](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/cli-linux-x64.zip) · [arm64](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/cli-linux-arm64.zip) | [gui-linux-x64.zip](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/gui-linux-x64.zip) · [arm64](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/gui-linux-arm64.zip) | Command line: any distribution. Window: glibc with X11 or Wayland. Unzip, `chmod +x`, run. |

> [!IMPORTANT]
> **The window is a preview.** Modeled on the ProUCL workflow, it opens data files as a
> grid that can be edited, or starts an empty one to paste data in, and computes, for several
> variables and groups at once or for every series of a packed file, UCLs/EPCs and background
> values (all methods, or one distribution at a time), general statistics, goodness of fit,
> outlier tests, hypothesis tests, ANOVA and trend, each in a new document that saves as
> .xlsx or text. It also draws box plots, histograms, Q-Q plots and
> trends in time ([examples](docs/graphs.md)), and tells how many samples a study needs
> ([example](docs/graphs.md#sample-sizes)). The earlier .NET
> window, which only computed outlier sheets, remains in
> [v0.16.2](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.16.2).

> [!NOTE]
> **macOS:** browser downloads are quarantined by Gatekeeper, downloads made with `curl`
> are not. A 404 error means that the macOS files of the latest release are not ready yet.
> ```sh
> curl -fLO https://github.com/fanellomiramare/OpenUCL/releases/latest/download/cli-osx-universal.zip
> unzip cli-osx-universal.zip && chmod +x openucl
> ./openucl --help
> curl -fLO https://github.com/fanellomiramare/OpenUCL/releases/latest/download/gui-osx-universal.zip
> unzip gui-osx-universal.zip && chmod +x openucl-gui
> ./openucl-gui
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
./openucl ucl demo-packed.csv -o results --workbook   # also one workbook, summary with links
```

ProUCL's own files open directly, for example its Oahu data with nondetects:

```sh
./openucl ucl Oahu.xls --value-col Arsenic --nd-flag-col D_Arsenic
```

`./openucl --help` lists every command and option, `./openucl ucl --help` those of one
command, with examples. For scripts, the exit code says how it went:

| Exit code | Meaning |
|---|---|
| 0 | done; the series skipped are in the warnings and in the summary |
| 1 | no series gave a result |
| 2 | unknown command |
| 3 | error in the file or in the options; also `test2` and `anova` without the groups to compare |

Older releases and changelogs: [Releases](https://github.com/fanellomiramare/OpenUCL/releases).

> [!WARNING]
> **Please update.** v0.21.0 corrects how data files are read. In files with one observation
> per row, every earlier version left out the nondetects written `<0.5`, without a warning,
> which usually makes the UCL too high; `1E31`, ProUCL's code of a missing value, was used as a number,
> and a blank `D_` cell counted as detected. Check the results of such files:
> [v0.21.0](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.21.0).
> v0.17.1 corrected the background values (`btv`) of data with
> nondetects: from v0.7.0 the limits at the top of the sheet used the detected values
> only. Details: [v0.17.1](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.17.1).
> v0.17.0 corrected results of every earlier version, above all the nonparametric 95-95
> upper tolerance limit (`btv`), far too low from 249 values up, Rosner's test, the
> conclusions of the sign and F tests, and the rank tests with nondetects:
> [v0.17.0](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.17.0). Earlier
> corrections: [v0.16.2](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.16.2),
> [v0.16.1](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.16.1),
> [v0.16.0](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.16.0).

---

## Graphs made for reports

Every value in sight, nondetects always marked, conventions written in the figure. Box plots,
histograms and Q-Q plots whose options sit beside the graph and change it at once, saved as PNG at
300 dpi or as SVG. A goodness of fit that puts every distribution and every treatment of the nondetects in
one table, each cell with its Q-Q plot. And trends in time, well by well, with real dates.

<p align="center">
  <a href="docs/graphs.md#box-plot"><img src="docs/images/box-plot.png" width="250" alt="Box plots of zinc in two zones, with every value beside the box"></a>
  <a href="docs/graphs.md#q-q-plot"><img src="docs/images/qq-plot.png" width="250" alt="Lognormal Q-Q plot of zinc in two zones, with 95% bands"></a>
  <a href="docs/graphs.md#trend"><img src="docs/images/trend.png" width="172" alt="A decreasing trend in time, with the Theil-Sen and OLS lines and the OLS bands"></a>
</p>

**👉 [See the graphs, with examples and the window](docs/graphs.md)**

---

## Why OpenUCL

| | ProUCL 5.2 | OpenUCL |
|---|---|---|
| Platform | Windows only | Windows, macOS, Linux |
| Data layout | one series per column | one series per **row** (packed values) + classic layout; the window recognises which one a file has |
| Scale | one Excel sheet at a time | batch over every series of a file, thousands at a time, from the window or the command line, on every core: the UCLs of 10 000 series take about 7 seconds on a 16-thread computer |
| Many results | one long sheet, one block under the other | a summary with a row per result, to sort, filter and click through to each sheet; saved as one workbook with links |
| Graphs | reference lines and nondetects chosen in a dialog before the graph, saved as .bmp | options beside the graph; every value and every nondetect in sight; .png at 300 dpi and .svg ([examples](docs/graphs.md)) |
| Goodness of fit with nondetects | 19 menu entries, one output each | one document: a table of every distribution and treatment, a click away from its Q-Q plot and tests ([example](docs/graphs.md#goodness-of-fit)) |
| Trend | numbers only as time; a time series plot of several wells needs the same number of values in each | real dates, with slopes per year; wells of any length, on one graph or a panel each; a summary with a row per well ([example](docs/graphs.md#trend)) |
| Sample sizes | a dialog per case, one number as the answer | one document, computed as you type: the answer in words, the chance to notice a difference on a graph, and what the samples you can afford would give ([example](docs/graphs.md#sample-sizes)) |
| Automation | none | full CLI, documented exit codes, scriptable |
| Data check | the number of missing values | also which cells are left out and why; nondetects and cells left out are colored in the grid |
| Editing the data | cut, copy, paste, one column name at a time | also undo and redo, insert and delete rows and columns, fill a selection; a renamed variable keeps its `D_` column; nondetects and cells left out are marked again at every change |
| Reproducibility | fixed output sheets | self-documenting sheets: command, options, seed, input hash |
| License | free, closed source | open source (Apache-2.0) |
| Distribution | Windows installer | one executable per system, nothing to install |

### Where OpenUCL differs from ProUCL

OpenUCL reproduces ProUCL 5.2. Where ProUCL's result is approximate or wrong, OpenUCL
uses the correct method and says so:

| Method | ProUCL 5.2 | OpenUCL | Effect |
|---|---|---|---|
| Land's H-UCL | H interpolated from the 1975 tables, 90% and 95% only | exact H, any n from 4 and any confidence level | ProUCL's UCL up to 24% higher in the cases checked; most with very skewed data |
| Shapiro-Wilk W | 1965 weights up to n = 50, 1982 approximation above | 1995 algorithm, as in R and scipy | W 0.2058 instead of the exact 0.1836 at n = 56; conclusions can differ near the cut-off. OpenUCL shows ProUCL's W beside its own and, when the suggested UCL would change, what ProUCL would suggest |
| BCA bootstrap of the Kaplan-Meier mean | lower than R's `boot` package | Technical Guide formulas, agrees with R | ProUCL 1% to 24% below R on 11 data sets |
| Gamma UCLs with few degrees of freedom | approximate chi-square quantile | exact quantile, as in R | ProUCL's UCL 4% to 15% too low with 8 very skewed values; 0.003% at most in ordinary cases |
| UCL suggested with nondetects, lognormal or n < 10 | not always what the flowcharts of its own guide say | the flowcharts of the Technical Guide | 30 lognormal values: KM H-UCL 35.5 instead of KM (t) 37.8 or KM BCA 42.7; with 8 values not normal, a UCL where the guide gives none |
| Tolerance factor K (UTL) | table up to n = 30, approximation above | exact for any n, confidence and coverage | −0.28% at n = 56 |
| Gehan test with tied values | z depends on which sample is listed first | tied ranks averaged: same z either way | z −1.372 against −0.708 for copper in the Technical Guide's Table 6-8; same conclusion |
| Rosner outlier test | the first stage divides by n instead of n − 1 | sample standard deviation at every stage | ProUCL's first statistic is 2% too high at n = 25, 0.9% at n = 56 |
| Wilcoxon-Mann-Whitney, Form 2 | continuity correction of Form 1, in the wrong direction | correction in the direction of the test, as in R | ProUCL's p slightly too low: 2.13E-5 instead of 2.32E-5 in the Technical Guide's Table 6-7 |
| Proportion test | normal approximation, even where the guide asks for the exact test | exact binomial test, the approximation beside it | aluminum of SuperFund above 10000, P0 = 0.1: p 0.0053 instead of the exact 0.0149 |
| Sample size for the proportion test | normal approximation only | the same number, and beside it the one for the exact test | with ProUCL's starting values, 87 samples reach 88.9% instead of the 90% asked for; it takes 98 |
| Wilcoxon-Mann-Whitney, two-sided | no continuity correction, unlike its one-sided forms | the same correction in every form, as in R | p 0.00393 instead of 0.00396 on zinc of Zn-Cu-two-zones-NDs |
| Dixon, Wilcoxon signed-rank | tables of critical values; normal approximation for the signed-rank test above n = 20 | exact distributions (Dixon n ≤ 25, signed-rank n ≤ 1000) | same statistics on live output; the critical values and so p can differ slightly |
| Values written `<0.5` in a data column | discarded as text, like any missing value | nondetects with detection limit 0.5 | without its 13 nondetects, the suggested UCL of ProUCL's Oahu arsenic data is 1.76 instead of 1.23 |
| Nondetects imputed by ROS, by group | written from row 1 down, beside the rows of another group; one missing value stops the whole group | every value in its own row; missing values stay blank | same imputed values, in the right place |
| Censored Q-Q plot | each nondetect ranked at its detection limit, as if measured there | plotting positions for several detection limits (Helsel-Cohn), as in the ROS methods | zinc of Zn-Cu-two-zones-NDs, lognormal: slope 0.774 instead of 0.890; the tests do not change |
| Bootstrap UCLs | its own random generator | xoshiro256**, seed printed on every sheet | small random differences: usually under 1%, up to 5% for bootstrap-t |

Figures, checks and smaller differences:
[Where OpenUCL differs from ProUCL](docs/differences-from-proucl.md). The same page lists
the [errors of the ProUCL program](docs/differences-from-proucl.md#errors-in-the-proucl-program)
found by running every menu on live ProUCL 5.2: results (for example the nonparametric UTL
with nondetects, Mann-Kendall with repeated times), files read or saved wrongly, and
interface faults.

## What OpenUCL computes today

Every number on the sheets has been computed a second time in R on the 28 example files of ProUCL 5.2:
41 485 numbers, with [the results for each module and file](docs/validation.md). Most modules
are also checked against live ProUCL 5.2 output and the worked examples of its Technical Guide.
The tests run in CI on all three systems.

- **Data reading** — CSV, XLS and XLSX; nondetects from ProUCL's `D_` columns, from a flag
  column with a separate detection limit, or written `<0.5`. Cells that cannot be used are
  always reported, never dropped in silence
  ([rules](docs/differences-from-proucl.md#differences-in-reading-the-data))
- **Descriptive statistics**
- **Goodness of fit** — normal and lognormal (Shapiro-Wilk, Lilliefors), gamma
  (Anderson-Darling, Kolmogorov-Smirnov); in the window, with nondetects, on the detects, on the values
  imputed by normal, gamma or lognormal ROS, at DL/2 or at DL, with the Q-Q plot of each case and
  the censored one
- **UCLs/EPCs** — Student's t, modified-t, CLT, Chebyshev, gamma, lognormal (Land's
  H-UCL, MVUE), bootstrap (standard, percentile, BCA, bootstrap-t, Hall)
- **UCLs with nondetects** — Kaplan-Meier (t, z, Chebyshev, bootstrap, gamma, H-UCL),
  LROS and GROS
- **UCL recommendation** — the ProUCL 5.2 decision flowcharts, with the reasoning
  printed on the sheet. Every UCL it can choose is checked in R; all the
  branches without nondetects but one (more than 1001 values), and with nondetects the normal one, the five gamma ones and
  the lognormal one from n = 75, are also confirmed on live ProUCL output
- **Background values** — percentiles, UPLs, UTLs and USLs, with and without nondetects
  (with nondetects: Kaplan-Meier limits, and nonparametric limits from all the values,
  each nondetect at its detection limit, as ProUCL)
- **General statistics** — as ProUCL's: the detected values, Kaplan-Meier with nondetects,
  percentiles of all the values, raw or log-transformed (window)
- **Nondetect estimates** — Kaplan-Meier, LROS, GROS, DL/2; in the window, nondetects imputed
  by lognormal, gamma or normal ROS as new columns of the data, by group too
- **Outlier tests** — Dixon (n ≤ 25) and Rosner (n ≥ 25); in the window, nondetects left out
  or at half their detection limit, as ProUCL's DL/2 Estimates
- **Hypothesis tests** — one sample (t, proportion, sign, Wilcoxon signed-rank); two samples
  (t, Satterthwaite, F, Wilcoxon-Mann-Whitney, and with nondetects Tarone-Ware and Gehan);
  several groups (one-way ANOVA, Kruskal-Wallis). One-sided, two-sided or with a substantial
  difference S; the window asks for the hypothesis [as a question](docs/differences-from-proucl.md#differences-in-the-hypothesis-tests). The rank and sign tests account for the
  nondetects as the Technical Guide asks; t, F and ANOVA use the detected values only
- **Trend** — Mann-Kendall (exact p below 23 values without ties), Theil-Sen, OLS with its
  residuals; on dates, on numbers or on events in file order
- **Graphs** — box plots, histograms, Q-Q plots and trends in time, by group and for several variables,
  in the window ([examples](docs/graphs.md))
- **Minimum sample sizes** — ProUCL's eight DQO plans: to estimate a mean, for the t, proportion, sign and
  Wilcoxon signed-rank tests, for the two-sample t and Wilcoxon-Mann-Whitney tests, and for acceptance sampling;
  in the window ([example](docs/graphs.md#sample-sizes))
- **Workbooks** — results saved as .xlsx from the window hold a Summary sheet with one row and a link
  per result, then one sheet per result, laid out as on screen, with sections that fold
  with Excel's +/− and numbers stored as numbers. ProUCL stacks every result in one sheet
- **Batch output** — one sheet per series plus CSV and XLSX summaries
  ([walkthrough](docs/format-packed.md#a-complete-batch-example)), and with `--workbook` the
  workbook of the window; a series that cannot be analysed gets a row with the reason and the
  batch goes on
- **Batch in the window** — a packed file is computed like any other: its parameters take the
  place of the variables and its points that of the groups, in every module but the imputed
  columns ([how](docs/format-packed.md#in-the-window))

### Current limits

- In the window but not in the command line: graphs; minimum sample sizes; goodness of fit on imputed or substituted
  nondetects (the command line uses the detects); imputed nondetects as new columns; full
  precision (10 significant digits), where the command line prints 6.

## Roadmap to 1.0-beta

| Phase | Component | Subtasks | Status |
|---|---|---|---|
| 1 | Data engine | packed format, ProUCL-compatible long layout, CSV/XLSX/XLS | ✅ v0.2–v0.7 |
| 1 | Descriptive stats & GOF | normal/lognormal/gamma, Shapiro-Wilk, Lilliefors, A-D | ✅ v0.2 |
| 2 | UCLs/EPCs | t, modified-t, CLT, gamma, bootstrap, KM, ROS, Land, Hall; ProUCL 5.2 recommendation flowcharts | ✅ v0.5–v0.16 |
| 2 | Background values | percentiles, UPL1/UPLk, UTL 95-95, USL, KM-based with NDs | ✅ v0.7–v0.10 |
| 2 | Parametric USLs | d2max critical values, USL with nondetects | ✅ v0.14 |
| 3 | Outlier tests | Dixon (exact critical values), Rosner | ✅ v0.8 |
| 3 | Hypothesis tests | one- & two-sample, ANOVA/Kruskal-Wallis, trend; rank and sign tests with nondetects | ✅ v0.8–v0.17 |
| 3 | Historical methods | MVUE, Chebyshev (MVUE), Hall's bootstrap, Land's exact H-UCL | ✅ v0.11–v0.12 |
| 4 | Batch output & reports (CLI) | per-series sheets, summary tables (CSV + XLSX), bundle mode, output folders | ✅ v0.15.1–v0.15.3 |
| 4 | Move from C#/.NET to Rust | engine, file readers, sheets, command line | ✅ v0.17 |
| 4 | Desktop GUI | new interface in Rust: editable data grid, every module | 🔄 window, data grid, light and dark theme, .xlsx results, full precision; every module computed by the engine; editable grid with undo; packed files and a summary of many results; computation on every core |
| 5 | Graphs | Q-Q plots, box plots, histograms, time series | ✅ v0.23: [box plots, histograms, Q-Q plots, goodness of fit with nondetects, trends](docs/graphs.md) |
| 5 | Sample sizes | the eight DQO plans, with exact sizes and power curves | ✅ v0.24: [in the window](docs/graphs.md#sample-sizes) |
| 6 | Validation campaign → 1.0.0-beta | 28 ProUCL reference data sets, side-by-side comparison | 🔄 [compared with R and with saved ProUCL sheets](docs/validation.md); an independent audit to come |

The window computes every module of the command line. What is left before 1.0.0-beta: an
independent audit.

Version-by-version changelog: [Releases](https://github.com/fanellomiramare/OpenUCL/releases).

## Documentation

- [Graphs](docs/graphs.md) — examples, the window, and how they are computed
- [Packed series format](docs/format-packed.md) — one series per row, nondetects as `<DL`,
  with the complete batch-output walkthrough
- [Where OpenUCL differs from ProUCL](docs/differences-from-proucl.md) — every known
  difference, with figures and checks
- [Validation](docs/validation.md) — every number against R and ProUCL, and [how to repeat it](validation/README.md)
- [Examples](examples/README.md) — ready-made inputs and the exact commands to try them
- [ProUCL Technical Guide 5.2](https://www.epa.gov/land-research/proucl-software) —
  the methodological reference (public domain); each implementation cites the
  equations it reproduces

## Building from source

Requirements: a current stable [Rust](https://www.rust-lang.org/tools/install).

```sh
git clone https://github.com/fanellomiramare/OpenUCL.git
cd OpenUCL
cargo build --release     # the program is target/release/openucl
cargo test --release
cargo run --release -p openucl-gui   # the window (preview)
```

| Crate | Content |
|---|---|
| [`openucl-core`](crates/openucl-core) | statistical methods, no dependencies |
| [`openucl-data`](crates/openucl-data) | CSV, XLS and XLSX readers |
| [`openucl-report`](crates/openucl-report) | result sheets and CSV/XLSX summaries |
| [`openucl-cli`](crates/openucl-cli) | the `openucl` command |
| [`openucl-gui`](crates/openucl-gui) | the window (preview) |

## Contributing

Contributions are welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) first —
in particular the **contribution policy**: OpenUCL's statistical code must never be
derived from the ProUCL binaries; the UI workflow will be modeled on the ProUCL application
by black-box observation only (ProUCL embeds licensed third-party components, so its
binaries are never decompiled or disassembled). The people and agents behind the project are listed in
[CONTRIBUTORS.md](CONTRIBUTORS.md).

## License and disclaimer

[Apache-2.0](LICENSE) · [Full disclaimer](DISCLAIMER.md). Every download carries the licenses
of the libraries it includes.

OpenUCL is an independent open-source project, **not** affiliated with, endorsed by
or sponsored by the U.S. EPA. All methods are implemented from publicly available
documentation (the ProUCL Technical Guide and User Guide, works of the U.S. Federal
Government) and peer-reviewed literature, with citations in the code. Statistical
results can drive regulatory decisions: always validate critical results and consult
a qualified statistician when in doubt.
