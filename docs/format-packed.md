# OpenUCL packed series format

OpenUCL reads two data layouts:

1. **Long (classic) layout** — ProUCL-compatible: one variable per column, one observation
   per row, plus optional group variable and nondetect flag/limit columns.
2. **Packed series layout** (the OpenUCL native layout, designed for large batch jobs) —
   **one series per row**:

| column | meaning | example |
|---|---|---|
| 1 | point / series identifier | `MW-07` |
| 2 | parameter / analyte | `TCE` |
| 3 | all values of the series, packed in a single cell | `1.2;0.8;<0.5;2.1;3.3` |
| 4+ | optional extra metadata (ignored or used as extra grouping) | |

The same file can contain thousands of series. The whole file is kept in memory while a
command runs.

## Value list rules

- Values inside a cell are separated by a **value separator**. Default: `;`
  (recommended inside Excel cells). In plain text files `|` is recommended as the default,
  because `;` commonly doubles as the CSV column separator in Italian/European locales.
  The separator is always configurable (`--value-sep`) and auto-detected otherwise,
  like the column separator of the file (`;`, `,` or tab; `--col-sep` to force it).
- **Nondetects** are written with a leading `<` followed by the detection/reporting limit:
  `<0.68`. This is equivalent to ProUCL's separate "ND flag" + "detection limit" columns.
  The long layout reads `<` too, besides its flag column, see
  [below](#nondetects-in-the-long-layout).
- **Missing values**: empty slots (`;;`), `NA`, `ND`, `NaN` or `1E31` and over (ProUCL's code
  of a missing value) are skipped; those not empty are reported as warnings. In the results,
  `n` counts the observations kept, nondetects included, and `nd` the nondetects.
- Non-finite numbers (`Infinity`, or an overflow such as `1e999`) are not data: in the packed
  format they stop the read with an error naming the token; in long-format files the cell is
  left out and reported.
- Decimal separator: `.` by default; `,` accepted when the value separator is not `,`.
  The auto-detection handles decimal commas (`1,2;0,8;2,1` → three values); only a
  single value such as `1,5` is ambiguous (read as two values) — set `--value-sep`
  in that case.

## Decimal or thousands?

`1,234` is 1.234 in Italy and 1234 in the United States. OpenUCL looks at the other values of the same
column (in the packed layout, of the same cell):

| The column also holds | Then `1,234` is |
|---|---|
| `2,5` or `0,125`, which can only be decimals | 1.234 |
| `1,234,567`, `1,234.5` or `0.5`: the comma can only mark thousands | 1234 |
| nothing that tells, in a CSV file separated by `;` | 1.234 |
| nothing that tells, in any other file, or values that contradict each other | left out, with a warning that names it |

Numbers stored as numbers in an Excel file have no such doubt.

## Text of a CSV file

- UTF-8, UTF-16 with its mark, or Windows-1252, the encoding of Excel's plain "CSV".
- A cell between double quotes may hold separators and line ends; `""` is a quote.
- Names of points and groups are kept as written: the well `1.10` is not `1.1`, nor is `001` the well `1`.

## Nondetects in the long layout

As in ProUCL, the column `D_TCE` flags the nondetects of the column `TCE`, without being named; a
note on the terminal says so. A column `D_X` without a column `X` is a variable like any other.

```
openucl ucl data.xls --value-col TCE
openucl anova data.xls --group-col Zone --value-col Zn --value-col Cu
```

- `--nd-flag-col` names a flag column with another name. `--nd-flag-col none` counts every value as
  detected, whatever its flag says.
- One `--nd-flag-col` holds for every variable. To give each variable its own, repeat the
  option once for each `--value-col`, in the same order.
- In a `D_` column holding 0/1, `0` marks the nondetects, as in ProUCL; in any other flag
  column the marker is `ND`. If the column contains neither, the command stops and asks
  for `--nd-flag-value`.
- The value column holds the detection limit of a nondetect, as in ProUCL. If the limits
  are in a column of their own, name it with `--dl-col`.
- A value written `<0.5` is a nondetect with detection limit 0.5, whatever the flags say.
- A blank cell of a `D_` column beside a value marks a nondetect, as in ProUCL.
- Any other text among the values, and `1E31` and over, is left out: a warning gives the text
  and the row, counted from 1 under the header, as `openucl dump` shows them.
- If a variable has a `D_` column with nondetects and `--nd-flag-col` names another column or
  `none`, a warning says so: the detection limits then count as detected values.

A CSV file is read in the long layout with `--long`, or when one of the options above is
given; `.xls` and `.xlsx` files always are. `--sheet <name>` selects a worksheet, by name or
number; without it the first is read, with a warning when others hold data.

## Example (semicolon-separated CSV, packed)

The values cell contains the column separator, so it **must be quoted** (any CSV writer does
this automatically):

```csv
point;parameter;values
MW-01;TCE;"1.2;0.8;<0.5;2.1;3.3"
MW-02;TCE;"<0.5;0.9;1.4"
MW-01;PCE;"4.0;4.5;5.1;4.2"
```

In hand-written files an unquoted cell with `;` inside is read as a **single value** (the
first one only). To avoid the quotes entirely, prefer `|` as value separator:

```csv
point;parameter;values
MW-01;TCE;1.2|0.8|<0.5|2.1|3.3
```

## Batch semantics

Every command applied to a packed file processes **every series** and prints the results
to stdout: `summary`, `gof` and `ndstats` print one table with a row per series, the other
commands one full sheet per series.

With `--out <dir>` (short form `-o <dir>`) the results go to files:

- a summary with one row per series or comparison, as `<input>_<command>_summary.csv` and
  `.xlsx`, in `<dir>`. It carries the run details (command, arguments, UTC time, number of
  series), the statistics of the command and a last `warnings` column with every warning
  of that series. In the XLSX file numbers are real numbers and the run details are on a
  second sheet;
- for `ucl`, `btv`, `outlier`, `test1`, `test2`, `trend` and `anova`, the full sheets in
  `<dir>/<command>/`, named `point__parameter.txt`. Characters not allowed in file names
  are replaced, and names that would coincide get `(2)`, `(3)`... `anova` writes one sheet
  per parameter. With `--bundle` all the sheets go into one
  `<input>_<command>_bundle.txt`;
- with `--workbook`, for the same commands, also one Excel workbook,
  `<input>_<command>_results.xlsx`: a summary with a link per result, then one worksheet each,
  as the window saves it.

A series that cannot be analysed gets a row with the reason, and the batch goes on. A row
of the input that cannot be read stops the command before any result.

A small packed example is available in the repository:
[`examples/demo-packed.csv`](../examples/demo-packed.csv). The repository also carries
[`examples/x-example-packed.csv`](../examples/x-example-packed.csv) — the series X of the
Technical Guide's Example 2-2, to check the program against the published values.

On long files, `--group-col <column>` gives one series per group, and the batch works in
the same way. `test2` also accepts one long file with exactly two `--value-col`, and
compares the first column with the second.

## In the window

A file is taken as packed when most of its rows have a list of values in the third column.
Above the grid, "Read as" tells which layout was chosen and changes it with one click; the
data stay as they are.

- The parameters take the place of the variables, all ticked at first, and the points that of
  the groups: one result per point, or all the points together. Two-sample tests compare two
  parameters or two points; ANOVA compares the points.
- Trends take the values in the order they are written, as events numbered from 1. Imputed nondetects are written beside
  each value, so they need the long layout.
- A row that cannot be read is listed in "Data check", with its cell in amber, and stays out
  until it is corrected there; the others are computed. The command line stops instead, so that
  a script never takes partial results for complete ones.
- Names stay as written: the points `1.1` and `1.10` are two points. In an `.xlsx` file this
  holds for cells stored as text.
- Two rows with the same point and parameter give two results, and the check says so.
- Several results open on a summary: click the head of a column to sort, filter by name, by
  warnings or by missing result, and click a row to open its sheet.

## A complete batch example

The repository ships a ready-made batch input, [`examples/demo-packed.csv`](../examples/demo-packed.csv):
6 series (3 wells × 2 parameters), three of them with nondetects. Running the BTV module
in batch mode:

```
openucl btv examples/demo-packed.csv -o demo-out
```

produces this layout (stdout stays quiet, with one line at the end):

```
demo-out/
├── btv/
│   ├── MW-01__PCE.txt            ← full sheet, one per series
│   ├── MW-01__TCE.txt
│   ├── MW-02__PCE.txt
│   ├── MW-02__TCE.txt
│   ├── MW-03__PCE.txt
│   └── MW-03__TCE.txt
├── demo-packed_btv_summary.csv   ← run-info header + one row per series
└── demo-packed_btv_summary.xlsx  ← same summary as Excel (2 sheets)
```

The summary CSV carries the run-info header, the column header and one row per series:

```
# command: btv
# arguments: examples/demo-packed.csv -o demo-out
# generated: 2026-12-20 09:47 UTC
# series: 6
point,parameter,n,nd,nd_pct,min,max,median,mean,sd,km_mean,km_sd,upl1_normal,utl_normal,usl_normal,utl_nonparam_cc,warnings
MW-01,TCE,8,1,12.5,0.5,3.3,1.9,1.74286,0.97785,1.5875,0.941326,3.4791,4.58778,3.49995,0.33658,
MW-02,TCE,7,1,14.29,0.7,2.2,1.25,1.35,0.568331,1.22857,0.564963,2.4022,3.14915,2.32355,0.301663,
MW-03,TCE,8,0,0,1.7,6.2,3.45,3.7625,1.50422,,,6.78524,8.55689,6.81855,0.33658,
...
```

`km_mean` and `km_sd` (Kaplan-Meier) are filled only for series with nondetects: MW-03 has
none. For those series the normal limits come from the Kaplan-Meier mean and sd, and the
nonparametric limits from all the values, each nondetect at its detection limit; `min` to
`sd` describe the detected values. `utl_nonparam_cc` is the confidence actually reached by
the nonparametric tolerance limit: with 6 to 8 values it is only 26% to 34%.

With `--bundle` one file takes the place of the six, here with `ucl`:

```
openucl ucl examples/demo-packed.csv -o demo-out --bundle
demo-out/ucl/demo-packed_ucl_bundle.txt   ← all 6 sheets, in sequence
```

Each command writes in its own subfolder, so the results of different commands never
overwrite each other.
