# OpenUCL examples

Small ready-made inputs for trying OpenUCL. `workshop.csv` and `wells.csv` are
plain tables, one value per row; the others are in the packed format (see
[its documentation](../docs/format-packed.md)). The [User Guide](../docs/user-guide.pdf) works through the first three in the window. Run the commands from this folder. The release archives contain only the program, so
download the files from here or clone the repository.

| file | what it is | try it with |
|---|---|---|
| [`workshop.csv`](workshop.csv) | invented nickel data, 16 background and 20 site samples, three nondetects written `<5`: a first file for the window, too | `openucl ucl workshop.csv --value-col Nickel --group-col Area` |
| [`wells.csv`](wells.csv) | invented TCE data, two wells every three months for three years: a trend on real dates | `openucl trend wells.csv --long --value-col TCE --group-col Well --time-col Date` |
| [`many-wells.csv`](many-wells.csv) | invented data, 30 wells × 4 substances: 120 results at once | `openucl ucl many-wells.csv -o results --workbook` |
| [`demo-packed.csv`](demo-packed.csv) | 6 series (3 wells × 2 parameters, three series with nondetects) — the batch example | `openucl btv demo-packed.csv -o demo-out` |
| [`x-example-packed.csv`](x-example-packed.csv) | series X of the Technical Guide Example 2-2 (n = 25) | `openucl ucl x-example-packed.csv` |

## The batch example

`demo-packed.csv` is the input used in the [batch walkthrough](../docs/format-packed.md#a-complete-batch-example):

```
openucl btv demo-packed.csv -o demo-out
```

produces one sheet per series in `demo-out/btv/` plus the summary CSV
and XLSX (`demo-packed_btv_summary.csv` / `.xlsx`). Other modules on the same input:

```
openucl ucl  demo-packed.csv -o demo-out --bundle   ← all sheets in one combined file
openucl gof  demo-packed.csv -o demo-out            ← goodness of fit, one table and the summary
openucl test1 demo-packed.csv --cs 2 -o demo-out    ← one-sample tests vs Cs = 2
```

## The anchoring example

`x-example-packed.csv` reproduces the Technical Guide's Example 2-2 UCL table: with
it, `openucl ucl x-example-packed.csv` prints Student's t 61.66, gamma adjusted
74.27 and the other published values; a test checks them at every change.
