<div align="center">

<img src="assets/openucl.svg" width="96" alt="OpenUCL icon: a U under a line, the upper limit">

# OpenUCL

**Open-source, cross-platform environmental statistics** — a clean-room reimplementation
of the statistical methods made popular by the U.S. EPA **ProUCL 5.2** software, designed
for **large "packed" data sets**, batch processing and full automation. Written in Rust:
one small program, with nothing else to install.

[![CI](https://github.com/fanellomiramare/OpenUCL/actions/workflows/ci.yml/badge.svg)](https://github.com/fanellomiramare/OpenUCL/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/fanellomiramare/OpenUCL)](https://github.com/fanellomiramare/OpenUCL/releases/latest)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)

**Website** — [openucl.org](https://openucl.org/)

**New here?** The [User Guide](docs/user-guide.pdf) goes from your data to a result you can explain, one question at a time.

**Download** — [Windows](#download) · [macOS](#download) · [Linux](#download) · [All releases](https://github.com/fanellomiramare/OpenUCL/releases)

*Not affiliated with or endorsed by the U.S. EPA. "ProUCL" is a U.S. EPA product,
referenced only to document methodological interoperability.*

</div>

---

## Download

One installer per system, built and tested by CI, with both programs: the window, which computes UCLs/EPCs,
background values, general statistics, goodness of fit, outlier tests, hypothesis tests, ANOVA, trend and minimum
sample sizes, and draws [graphs](docs/graphs.md); and the command line, `openucl`, for any terminal opened after the
installation. 👉 [Latest release](https://github.com/fanellomiramare/OpenUCL/releases/latest)

| System | Installer | Notes |
|---|---|---|
| **Windows** | [openucl-setup-win-x64.exe](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/openucl-setup-win-x64.exe) | Windows 10 or later (x64). For your user only: no administrator needed. Uninstall from the Windows settings. |
| **macOS** | [openucl-osx-universal.pkg](https://github.com/fanellomiramare/OpenUCL/releases/latest) | Intel and Apple Silicon. It can join a release later than the others, when GitHub has a free Mac to test it: if it is not there yet, take the [previous release](https://github.com/fanellomiramare/OpenUCL/releases). |
| **Linux** | [openucl-linux-x64.deb](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/openucl-linux-x64.deb) · [arm64](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/openucl-linux-arm64.deb) | Ubuntu 24.04, Debian 13 or later: `sudo apt install ./openucl-linux-x64.deb` |
| **Portable** | command line: [Windows](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/cli-win-x64.zip) · [macOS](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/cli-osx-universal.zip) · [Linux x64](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/cli-linux-x64.zip) · [arm64](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/cli-linux-arm64.zip)<br>window: [Windows](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/gui-win-x64.zip) · [macOS](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/gui-osx-universal.zip) · [Linux x64](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/gui-linux-x64.zip) · [arm64](https://github.com/fanellomiramare/OpenUCL/releases/latest/download/gui-linux-arm64.zip) | Nothing to install: unzip and run. The Linux command line runs on any distribution, the window on those with glibc 2.39 or later. |

> [!IMPORTANT]
> **The installers are not signed yet**, so the system warns about them. Download them only from this page
> or from [openucl.org](https://openucl.org/download/); `SHA256SUMS` in each release lets you check them.
> - **Windows:** "Windows protected your PC" → **More info** → **Run anyway**. On a computer managed by an
>   organization this may be blocked: ask its administrators, or try the portable files.
> - **macOS:** after the first attempt to open the .pkg, go to **System Settings → Privacy & Security** and choose
>   **Open Anyway**.

> [!NOTE]
> **The window** follows the ProUCL workflow. It opens data files as a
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
> **macOS:** to remove OpenUCL, `sudo rm -rf /Applications/OpenUCL.app /usr/local/bin/openucl`. The portable files
> downloaded with `curl` raise no warning:
> ```sh
> curl -fLO https://github.com/fanellomiramare/OpenUCL/releases/latest/download/cli-osx-universal.zip
> unzip cli-osx-universal.zip && ./openucl --help
> ```

Quick start, from a terminal in the folder of the [example files](examples/README.md) (with the portable
program in that folder, write `./openucl`, or `.\openucl` in Windows PowerShell):

```sh
openucl summary demo-packed.csv          # descriptive statistics for every series
openucl gof demo-packed.csv              # goodness of fit (Shapiro-Wilk, Lilliefors)
openucl ucl x-example-packed.csv         # UCLs with the recommended one
openucl btv demo-packed.csv              # background values: UPL, UTL, USL
openucl ndstats demo-packed.csv          # Kaplan-Meier, ROS, DL/2 with nondetects
openucl ucl demo-packed.csv -o results   # one sheet per series + CSV and XLSX summary
openucl ucl demo-packed.csv -o results --workbook   # also one workbook, summary with links
```

ProUCL's own files open directly, for example its Oahu data with nondetects:

```sh
openucl ucl Oahu.xls --value-col Arsenic
```

`openucl --help` lists every command and option, `openucl ucl --help` those of one
command, with examples. For scripts, the exit code says how it went:

| Exit code | Meaning |
|---|---|
| 0 | done; the series skipped are in the warnings and in the summary |
| 1 | no series gave a result |
| 2 | unknown command |
| 3 | error in the file or in the options; also `test2` and `anova` without the groups to compare |

Older releases and changelogs: [Releases](https://github.com/fanellomiramare/OpenUCL/releases).

> [!WARNING]
> **Please update.** Every earlier version could read a CSV file wrongly: `1,234` always as 1.234, and the wells `1.10` and `1.1`
> as one. On the command line the nondetects counted as detected, with a warning, when their `D_` column was not named.
> Check the results of such files: [v1.0.0-beta](https://github.com/fanellomiramare/OpenUCL/releases/tag/v1.0.0-beta).
>
> **From v1.0.0-beta to v1.0.0-beta.2** some results change too: the gamma UCLs on GROS, the gamma test above 1 000 values, and
> the lognormal ROS (LROS) when a detected value is zero or less. [What changes, with the numbers](https://github.com/fanellomiramare/OpenUCL/releases/tag/v1.0.0-beta.2).
> **v1.0.0-beta.3** computes the same numbers as v1.0.0-beta.2. It corrects one thing in the window: the data of a CSV file saved
> as `.xlsx` could still turn the well `1.10` into `1.1`, and join the two. Check the files saved that way.
>
> Earlier corrections that change results:
> - [v0.21.0](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.21.0): in files with one observation per row, nondetects
>   written `<0.5` were left out without a warning, which usually makes the UCL too high; `1E31` was used as a number; a blank `D_`
>   cell counted as detected.
> - [v0.17.1](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.17.1): background values (`btv`) with nondetects, from v0.7.0.
> - [v0.17.0](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.17.0): the nonparametric 95-95 upper tolerance limit, far too
>   low from 249 values up; Rosner's test; the conclusions of the sign and F tests; the rank tests with nondetects.
> - [v0.16.2](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.16.2), [v0.16.1](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.16.1),
>   [v0.16.0](https://github.com/fanellomiramare/OpenUCL/releases/tag/v0.16.0).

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
| License | free | free and open source (Apache-2.0) |
| Distribution | Windows installer | installers for Windows, macOS and Linux, and portable files |

### What we learned by comparing

ProUCL made environmental statistics available to everyone, and it inspired OpenUCL. We want to carry that work forward, not to
compete with it, and we publish the differences we find because better numbers help everyone: [our philosophy](https://openucl.org/philosophy/).
The [errors found in OpenUCL](docs/validation.md#what-the-campaign-corrected) are published too.

Of the numbers that OpenUCL and ProUCL 5.2 both print, three out of four are the same to the last digit. These are the serious exceptions: ProUCL can give a wrong result,
or lead to another decision, and nothing on its sheet warns. The last column is the correct one, given by OpenUCL.

| 🔴 Serious error | Case | ProUCL 5.2 | Correct |
|---|---|---|---|
| Some `.xlsx` files | written by Python (pandas, openpyxl) | **every number read as 0** | the numbers |
| Upper tolerance limit with nondetects, nonparametric | zinc, 117 values | **90** | 70 |
| Proportion test on small samples 📘 | 7 of 24 above the limit | **p = 0.005** | p = 0.015 |
| Suggested UCL with nondetects 📘 | 30 lognormal values | **385** | none can be recommended |
| Kaplan-Meier BCA bootstrap UCL | 12 values, 2 nondetects | **13.75** | 16.18 |
| Gamma UCL with few, very skewed values | 8 values, 2 nondetects | **3 461** | 4 077 |
| Gamma UCL on nondetects imputed by ROS (GROS) | arsenic, the same data in µg/L and in mg/L | **1.271 µg/L, or 0.00904 mg/L**, 7 times as much | the same limit in both units |
| Land's H-UCL | 60 very skewed values | **105.5** (on the cautious side) | 84.7 |
| Gehan test with tied values | copper in two zones | **z = −1.37, or −0.03** with the samples swapped | z = −0.71 either way |
| Nondetects imputed by ROS, by group | zinc in two zones | **beside the rows of another group** | each in its own row |

📘 ProUCL's own Technical Guide says otherwise.

> [!IMPORTANT]
> ### 🔎 We checked 41 sheets saved from ProUCL 5.2, number by number
> 🔴 **10 serious** · 🟠 **15 moderate** · 🟡 **15 minor** errors, each with the data and the numbers to check it yourself.
>
> ### 👉 [See all the errors, and every other difference](docs/differences-from-proucl.md)

## What OpenUCL computes today

The numbers on the sheets, and the UCL suggested, have been computed a second time in R on the 28 example files of
ProUCL 5.2 and two made for the purpose: 44 025 numbers, with [the results for each module and file](docs/validation.md)
and [what is not covered](docs/validation.md#what-is-not-covered). Most modules are also checked against live ProUCL 5.2 output and the worked examples of its Technical Guide.
The tests run in CI on all three systems.

Every formula is in the [OpenUCL Technical Guide](docs/technical-guide.pdf), with worked examples. The `eq. 5.4` or
`section 8.3.5` beside a result on a sheet is its place in the guide.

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
  nondetects as the EPA ProUCL guide asks; t, F and ANOVA use the detected values only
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

## The way to 1.0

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
| 4 | Desktop GUI | new interface in Rust: editable data grid, every module | ✅ v0.18–v0.24: every module, editable data grid with undo, packed files, light and dark theme, .xlsx results, full precision |
| 5 | Graphs | Q-Q plots, box plots, histograms, time series | ✅ v0.23: [box plots, histograms, Q-Q plots, goodness of fit with nondetects, trends](docs/graphs.md) |
| 5 | Sample sizes | the eight DQO plans, with exact sizes and power curves | ✅ v0.24: [in the window](docs/graphs.md#sample-sizes) |
| 6 | Validation campaign → 1.0.0-beta | 28 ProUCL reference data sets, side-by-side comparison | ✅ v1.0.0-beta: [compared with R and with saved ProUCL sheets](docs/validation.md); then the whole program reviewed |
| 6 | Technical Guide → 1.0.0-beta.2 | every formula, with worked examples and simulations | ✅ v1.0.0-beta.2: [the guide](docs/technical-guide.pdf), cited by the sheets; the errors found while writing it are corrected |
| 6 | User Guide and installers → 1.0.0-beta.3 | the window step by step; one installer per system | ✅ v1.0.0-beta.3: [the guide](docs/user-guide.pdf), the installers, and warnings where a choice can change the answer |

Everything planned for the beta is in it. Before 1.0.0 it needs use on real data: if a result, a file or a dialog does not
convince you, [open an issue](https://github.com/fanellomiramare/OpenUCL/issues).

Version-by-version changelog: [Releases](https://github.com/fanellomiramare/OpenUCL/releases).

## Documentation

- **[OpenUCL User Guide](docs/user-guide.pdf)** (PDF, 64 pages) — the window step by step, one question per chapter: from
  opening a file to writing the report, with the common mistakes and what each message means
- **[OpenUCL Technical Guide](docs/technical-guide.pdf)** (PDF, 141 pages) — the formulas, the assumptions, worked examples,
  simulations of how the methods behave, and what each row of a sheet means. Each release also has it as a web page
- [Graphs](docs/graphs.md) — examples, the window, and how they are computed
- [Packed series format](docs/format-packed.md) — one series per row, nondetects as `<DL`,
  with the complete batch-output walkthrough
- [Where OpenUCL differs from ProUCL](docs/differences-from-proucl.md) — the errors found in ProUCL, sorted by
  severity, its limits, and every other known difference, with the numbers
- [Validation](docs/validation.md) — the numbers compared with R and ProUCL, and [how to repeat it](validation/README.md)
- [The site](site/README.md) — the source of openucl.org, and how to build it
- [Examples](examples/README.md) — ready-made inputs and the exact commands to try them
- [ProUCL Technical Guide 5.2](https://www.epa.gov/land-research/proucl-software) —
  the methodological reference, publicly available from the EPA; each implementation cites the
  equations it reproduces

## Building from source

Requirements: a current stable [Rust](https://www.rust-lang.org/tools/install).

```sh
git clone https://github.com/fanellomiramare/OpenUCL.git
cd OpenUCL
cargo build --release     # the program is target/release/openucl
cargo test --release
cargo run --release -p openucl-gui   # the window
```

| Crate | Content |
|---|---|
| [`openucl-core`](crates/openucl-core) | statistical methods, no dependencies |
| [`openucl-data`](crates/openucl-data) | CSV, XLS and XLSX readers |
| [`openucl-report`](crates/openucl-report) | result sheets and CSV/XLSX summaries |
| [`openucl-cli`](crates/openucl-cli) | the `openucl` command |
| [`openucl-gui`](crates/openucl-gui) | the window |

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
documentation (the ProUCL Technical Guide and User Guide, published by the U.S.
EPA) and peer-reviewed literature, with citations in the code. Statistical
results can drive regulatory decisions: always validate critical results and consult
a qualified statistician when in doubt.
