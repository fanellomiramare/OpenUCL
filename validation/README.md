# Validation campaign

The numbers OpenUCL writes for ProUCL's example files, computed a second time in R. The results are
in [docs/validation.md](../docs/validation.md); this page says how to repeat them.

| File | What it is |
|---|---|
| `cases.tsv` | the cases: file, variable, `D_` column, group, comparison values |
| `branches.xlsx`, `branches-nds.xlsx` | made-up data, one variable per branch of the UCL suggestion that ProUCL's example files never reach |
| `arbiter.R` | reads the data, computes every number again and compares |
| `workbooks.py` | opens the Excel workbooks written by the program and compares them with the values of R |
| `gamma_small_n.R` | simulates the critical values of the gamma tests with 3 and 4 observations, which the published tables lack |

You need ProUCL's example files (they come with ProUCL 5.2, in its `Data` folder), LibreOffice, R 4.6 with
`EnvStats`, `NADA`, `nortest` and `survival`, and Python 3 with `openpyxl`. From the root of the
repository, with `<data>` for the folder of the example files and `<out>` for a folder of your choice:

```sh
# 1. The data as CSV, read by LibreOffice and not by OpenUCL (also the two files of this folder).
#    arbiter.R accepts a decimal point or comma, and dates as dd/mm/yyyy.
soffice --headless --convert-to 'csv:Text - txt - csv (StarCalc):44,34,76,1,,0,false,true' --outdir <out>/csv <data>/*.xls* validation/*.xlsx

# 2. Every number of every sheet, at 17 digits, and the random choices of the bootstrap in <out>/results.draws
cargo run --release -p openucl-report --example validation -- <data> <out>/results.tsv

# 3. The same numbers from R, and the comparison (under a minute on 20 threads)
Rscript validation/arbiter.R <out>/results.tsv <out>/csv <out>/compared

# 4. The workbooks
cargo build --release
python validation/workbooks.py target/release/openucl <data> <out>/compared
```

R also follows the flowcharts of the Technical Guide by itself: the suggested methods are compared as their place in the list
`METHODS` of `arbiter.R`.

`arbiter.R` writes `compared.tsv` (every number, with R's), `different.tsv`, `unchecked.tsv` (numbers R did
not compute), `missing.tsv` (numbers R expected and the sheets lack) and `matrix.md`, the table of the public page.

## When two numbers agree

| Kind | Numbers | Agree within |
|---|---|---|
| exact | almost all | 1 part in 10⁹ |
| rounded | percentages and probabilities shown with few digits | 7 parts in 10 000 |
| simulated | critical values of Lilliefors, of the gamma tests and of Dixon, which R simulates | 4% |
| same resamples | bootstrap UCLs, which R computes on the random choices of OpenUCL | 1 part in 10⁹ |
