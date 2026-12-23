# Validation

What has been compared, with what, and how far apart the results are. Every difference has an
explanation: the ones that come from ProUCL are in [Where OpenUCL differs from ProUCL](differences-from-proucl.md).

The campaign can be repeated: [how](../validation/README.md).

- [Against R](#against-r) · [Matrix](#matrix) · [Against ProUCL](#against-live-proucl-52) · [Workbooks](#workbooks) · [What it corrected](#what-the-campaign-corrected) · [What is not covered](#what-is-not-covered)

## Against R

The numbers on the sheets of OpenUCL, for the 28 example files of ProUCL 5.2 and two files made for the
branches of the UCL suggestion the examples never reach. R reads the data on its own and computes each number
from its packages (`survival`, `EnvStats`, `NADA`, `nortest`) or from the definition of the method.
Land's H is integrated numerically, without tables.

**44 025 numbers compared: 43 978 agree, 47 differ, and the 47 have two causes, both known.** What was not compared is
[listed below](#what-is-not-covered).

| Module | Numbers | Largest difference of the exact numbers | Simulated critical values, largest difference | Different |
|---|---|---|---|---|
| General statistics | 7 574 | 5e-12 | | 0 |
| Goodness of fit | 6 437 | 1e-10 | 3% | 10 ¹ |
| UCLs/EPCs | 8 111 | 6e-10 | 3% | 10 ¹ |
| Upper limits/BTVs | 11 384 | 2e-11 | 3% | 20 ¹ |
| Outlier tests | 4 379 | 1e-13 | 0.2% | 0 |
| Nondetect estimates | 1 466 | 2e-12 | | 0 |
| One-sample tests | 1 172 | 4e-14 | | 0 |
| Two-sample tests | 740 | 3e-13 | | 0 |
| ANOVA, Kruskal-Wallis | 504 | 1e-13 | | 0 |
| Trend | 543 | 2e-13 | | 7 ² |
| Sample sizes | 1 715 | 0 | | 0 |

Differences are relative: 1e-12 means that the first 12 digits are the same. Percentages and probabilities shown with few digits agree
within their rounding.

**Bootstrap limits.** Among the numbers of the UCLs there are 875, of nine methods. R is given the random choices of OpenUCL and computes each limit from
its definition on the same 20 000 resamples: the 875 limits are the same to 13 digits. The random choices are tested by themselves: every value is drawn as
often as the others, and also after any other (96 chi-square tests, smallest p 0.009).

**Suggested UCL.** R follows the flowcharts of the Technical Guide with its own tests and estimates, and suggests the same methods as OpenUCL
in all 144 series, none and two methods included.

¹ **Lilliefors with three observations.** The published table starts at n = 4. Below, OpenUCL uses the usual formula for large samples: 0.407 at 5%,
against a simulated 0.376. With three values the statistic never goes beyond 0.385, so at 5% and 1% the test never rejects, in ProUCL either.

² **Fifteen digits instead of seventeen.** Some values of the nitrate file differ only in the last digits of
the .xls. LibreOffice writes 15 digits to the CSV that R reads, and two pairs become equal: S = −4682 instead of −4684.
On the CSV file, OpenUCL also gives −4682.

## Matrix

In each cell: numbers compared, then the largest difference of the exact ones. An empty cell means that the module
has nothing to do with that file, or was not run on it.

| File | stats | gof | ucl | btv | outlier | ndstats | test1 | test2 | anova | trend |
|---|---|---|---|---|---|---|---|---|---|---|
| Al-with-Outlier.xls | 47<br>1e-13 | 22<br>1e-12 | 52<br>5e-12 | 78<br>1e-12 | 44<br>2e-14 | 9<br>0 |  |  |  |  |
| ASHALL7groups.xls | 2 584<br>5e-12 | 1 160<br>5e-12 | 2 754<br>3e-10 | 4 136<br>2e-12 | 1 820<br>1e-13 | 504<br>2e-14 | 364<br>4e-15 | 92<br>8e-15 | 280<br>1e-13 |  |
| Blood_PB.xls | 67<br>3e-15 | 105<br>3e-13 | 70<br>2e-12 | 84<br>1e-12 | 29<br>2e-14 | 13<br>9e-16 | 46<br>2e-14 |  |  |  |
| branches-nds.xlsx | 536<br>1e-14 | 840<br>1e-12 | 562<br>3e-11 | 672<br>2e-11 | 247<br>5e-14 | 104<br>2e-15 |  |  |  |  |
| branches.xlsx | 470<br>2e-13 | 220<br>3e-13<br>**2 differ**¹ | 517<br>3e-11<br>**2 differ**¹ | 780<br>8e-12<br>**4 differ**¹ | 260<br>4e-14 | 90<br>4e-15 |  |  |  |  |
| Ex- lognormal-Gamma.xls | 47<br>4e-15 | 22<br>8e-14 | 52<br>6e-12 | 78<br>6e-12 | 56<br>2e-14 | 9<br>1e-15 |  |  |  |  |
| FULLIRIS-with-NDs.xls | 972<br>3e-13 | 1 353<br>2e-11 | 1 030<br>2e-10 | 1 314<br>9e-13 | 704<br>1e-13 | 188<br>5e-14 |  | 116<br>3e-13 | 96<br>2e-15 |  |
| ISM-discrete-data.xlsx | 141<br>4e-14 | 66<br>3e-12<br>**2 differ**¹ | 154<br>3e-10<br>**2 differ**¹ | 234<br>3e-12<br>**4 differ**¹ | 72<br>1e-13 | 27<br>3e-13 |  |  |  |  |
| Ln(2,2)-data-Gen-Stats.xls | 47<br>1e-14 | 22<br>2e-14 | 52<br>1e-11 | 78<br>3e-12 | 44<br>3e-14 | 9<br>7e-16 |  |  |  |  |
| MW-1-8-9.xls | 188<br>1e-13 | 88<br>5e-12 | 208<br>2e-11 | 312<br>2e-12 | 86<br>3e-14 | 36<br>3e-16 | 156<br>2e-15 | 46<br>9e-15 | 24<br>9e-16 | 109<br>1e-14 |
| Nitrate-data-trend-test.xls | 47<br>2e-13 | 22<br>1e-10 | 52<br>6e-10 | 78<br>5e-13 | 44<br>1e-13 | 9<br>2e-14 | 52<br>3e-15 |  |  | 36<br>2e-13<br>**7 differ**² |
| Oahu.xls | 67<br>6e-15 | 105<br>2e-12 | 70<br>9e-13 | 84<br>2e-12 | 14<br>0 | 13<br>7e-16 |  |  |  |  |
| Onsite-Lead.xls | 47<br>1e-15 | 22<br>6e-15 | 52<br>1e-12 | 78<br>4e-12 | 14<br>0 | 9<br>8e-16 | 52<br>1e-14 |  |  |  |
| pyrene-She-data.xls | 67<br>9e-15 | 105<br>7e-14 | 70<br>1e-11 | 84<br>9e-13 | 44<br>4e-14 | 13<br>2e-16 | 52<br>3e-14 |  |  |  |
| silver-data.xls | 114<br>6e-15 | 127<br>1e-13 | 122<br>2e-11 | 162<br>2e-12 | 73<br>4e-14 | 22<br>5e-15 |  |  |  |  |
| SuperFund.xls | 517<br>2e-13 | 242<br>1e-11 | 572<br>7e-12 | 858<br>6e-12 | 154<br>0 | 99<br>9e-15 | 150<br>1e-14 | 92<br>4e-14 |  |  |
| Tarone-ware-data.xls | 268<br>2e-14 | 464<br>4e-12<br>**6 differ**¹ | 274<br>3e-12<br>**6 differ**¹ | 336<br>9e-12<br>**12 differ**¹ | 56<br>0 | 52<br>2e-12 |  | 116<br>2e-14 |  |  |
| TCE-NDs-Blanks-data.xls | 67<br>2e-15 | 105<br>2e-13 | 70<br>7e-13 | 84<br>2e-12 | 14<br>0 | 13<br>3e-16 | 46<br>6e-15 |  |  |  |
| Theil-Sen-with missing-vals.xls | 47<br>6e-16 | 22<br>1e-13 | 52<br>2e-12 | 78<br>9e-13 | 14<br>0 | 9<br>1e-14 |  |  |  | 36<br>4e-14 |
| Time-series-by-groups.xls | 141<br>5e-15 | 66<br>3e-13 | 156<br>4e-12 | 234<br>2e-11 | 42<br>0 | 27<br>3e-16 |  |  | 24<br>1e-14 | 111<br>5e-15 |
| Trend-MW-28-Real-data.xls | 47<br>3e-15 | 22<br>2e-14 | 52<br>9e-12 | 78<br>8e-12 | 14<br>0 | 9<br>3e-16 |  |  |  | 73<br>2e-14 |
| Trend-MW-Real-data.xls | 47<br>3e-15 | 22<br>2e-14 | 52<br>9e-12 | 78<br>8e-12 | 14<br>0 | 9<br>3e-16 |  |  |  | 36<br>5e-15 |
| Trend-Sulfate -OLS.xls | 47<br>3e-14 | 22<br>1e-12 | 52<br>3e-12 | 78<br>9e-13 | 14<br>0 | 9<br>1e-14 |  |  |  | 36<br>2e-14 |
| Trend-Theil-sodium.xls | 47<br>2e-13 | 22<br>1e-12 | 52<br>1e-12 | 78<br>1e-12 | 14<br>0 | 9<br>2e-14 |  |  |  | 37<br>3e-14 |
| Trend data-with missing.xls | 47<br>7e-16 | 22<br>5e-13 | 52<br>3e-13 | 78<br>3e-12 | 14<br>0 | 9<br>2e-16 |  |  |  | 69<br>2e-14 |
| TRS-Real-data-with-NDs.xls | 67<br>3e-15 | 105<br>4e-13 | 70<br>5e-11 | 84<br>4e-12 | 44<br>4e-14 | 13<br>2e-15 |  |  |  |  |
| WMW-with NDs.xls | 134<br>5e-14 | 221<br>1e-13 | 140<br>1e-12 | 168<br>7e-12 | 28<br>0 | 26<br>4e-15 |  | 58<br>4e-15 |  |  |
| WMW-with ties.xls | 94<br>5e-13 | 44<br>5e-13 | 104<br>4e-12 | 156<br>3e-12 | 70<br>2e-14 | 18<br>1e-15 |  | 46<br>1e-15 |  |  |
| WSR EPA (2006).xls | 161<br>6e-15 | 149<br>1e-12 | 174<br>2e-11 | 240<br>2e-12 | 72<br>3e-14 | 31<br>3e-15 | 150<br>2e-14 |  |  |  |
| Zn-Cu-two-zones-NDs.xls | 402<br>1e-13 | 630<br>3e-13 | 422<br>6e-11 | 504<br>2e-12 | 264<br>7e-14 | 78<br>1e-15 | 104<br>4e-14 | 174<br>5e-14 | 80<br>4e-14 |  |

## Against live ProUCL 5.2

The sheets saved from ProUCL 5.2 during the project, most with full precision on: 41 sheets on 10 of the example files and
three files made for the purpose, from every module but the graphs and the sample sizes, which were compared on screen.
Each number ProUCL prints was looked for among those of OpenUCL for the same data, 5 898 in all:

- **3 300 are the same**, to the last digit printed;
- **74 differ in the last digits only** (at most 5 in 100 000);
- **912 differ for a reason on the page of the differences**: Shapiro-Wilk, critical values, chi-square quantile, tolerance factor K, Land's H,
  the minimum of GROS, ties and continuity in the rank tests, Rosner's first stage, Mann-Kendall with repeated times;
- **184 are bootstrap limits**, random in both programs. Without nondetects they agree within the spread of 2 000 runs; with
  nondetects ProUCL's BCA limit is too low, as R confirms;
- **1 428 are quantities OpenUCL does not show**, such as degrees of freedom of the gamma fit, rank sums
  or DL/2 estimates, or are only written in another form (`<1e-4`).

No number was left without an explanation. How ProUCL computes Shapiro-Wilk is
[reproduced in a test](../crates/openucl-core/tests/proucl_shapiro_wilk/main.rs), to the digits it prints.

For the quantities that both programs show, the largest differences on the 40 UCL and BTV series of the last runs:

| Quantity | Largest difference | Cause |
|---|---|---|
| t, CLT, Chebyshev, KM (t) and KM (z) UCLs; percentiles, UPLs and USLs | 7e-6 | digits printed by ProUCL |
| UTLs and tolerance factor K | 0.3% | exact K |
| Approximate and adjusted gamma UCLs | 0.13%; 15% with ν = 3 | [chi-square quantile](differences-from-proucl.md#gamma-ucls-with-few-degrees-of-freedom) |
| Gamma UCLs on GROS | 21% | [minimum of the imputed values](differences-from-proucl.md#gros-limits-and-the-unit-of-the-data), besides the quantile |
| Critical values of the gamma tests, n ≥ 5 | 0.8% | interpolation between the nodes of the tables |
| Land's H-UCL and KM H-UCL | 24% | [exact H](differences-from-proucl.md#lands-h-ucl) |

**Suggested UCL.** The 10 series of `branches.xlsx`, 5 of the 8 of `branches-nds.xlsx` and the 10 remaining variables of SuperFund get the
same suggestion from both programs. In the other three ProUCL does not follow
[the flowcharts of its guide](differences-from-proucl.md#ucl-suggested-for-lognormal-or-very-small-samples-with-nondetects).

## Workbooks

The Excel workbooks written by the program, for every case of the matrix that the command line can run, opened with another
program and compared with R: **13 726 numbers, none different**.

## What the campaign corrected

Errors of OpenUCL up to v0.24.0, each now with a test:

- **Gamma shape k**: one coefficient of the digamma function was wrong, and k was off by up to 1 part in 100 000. ProUCL's
  digits were right. No suggestion changed.
- **F test of two variances**: the two-sided p was 1 whenever F fell below its median (Tarone-ware-data: 1 instead of 0.964).
- **Mann-Kendall with repeated times**: the variance of S now accounts for them (MW-28: z −5.125 instead of −5.114).
- **Gamma Anderson-Darling with a far outlier**: digits were lost in the upper tail.
- **Gamma tests with 3 or 4 observations**: they used the critical values of n = 5, and with n = 3 the Kolmogorov-Smirnov test rejected a true gamma
  31% of the time instead of 5%. The values are now [simulated](../validation/gamma_small_n.R). No conclusion changed in the example files; a suggested UCL
  can change only with nondetects, 4 detects and at least 10 observations, in less than 1% of simulated samples.

A separate review of the whole program, made with an AI assistant (December 2026), found errors that the example files do not show. Each now has a test:

- **`1,234` in a CSV file** was always read as 1.234, also where the column says it is 1234. Now [the column decides](format-packed.md#decimal-or-thousands).
- **Groups with names like numbers** in a CSV file, such as the wells `1.10` and `1.1`, became one group.
- **A line end inside a quoted cell** of a CSV file broke the row, and accents were lost in files saved by Excel as plain "CSV".
- **The command line counted nondetects as detected**, with a warning, when the `D_` column was not named.
- **Bootstrap-t with repeated values**: the limit could be in the millions, because of the rounding in resamples of one value.
- **BCA limits with tied means**: the limit could change with the unit of the data.
- **Bootstrap-t and Hall's limits at 95% and 99%** took the next of the ordered resamples (the 101st of 2 000 instead of the 100th): found by R once it had the
  same resamples. The effect is smaller than that of another seed.
- **Gamma tests and gamma limits of data that hardly vary** (k above 10 000 or so): the incomplete gamma function stopped short, and such data could be
  "not gamma".

Writing the Technical Guide of OpenUCL, after version 1.0.0-beta, found these. Each now has a test:

- **Gamma UCLs on GROS**: the least value given to a nondetect was 0.01 in any unit, as in ProUCL. Now it is
  [1% of its detection limit](differences-from-proucl.md#gros-limits-and-the-unit-of-the-data).
- **Gamma Kolmogorov-Smirnov test above 1 000 observations**: the critical value stayed that of n = 1 000, and data that are not gamma could pass.
- **Lognormal ROS with a detected value of zero or less**: the value was dropped without a word. Now there is no LROS, and a warning.
- **Detected values all equal**: the sheet called them "not normal" and gave an LROS. Now it says that no distribution can be checked. The suggested UCL is the same.
- **Sample sizes for the Wilcoxon tests**: a chance such as 96% beside a number of samples with which the test can never reject. Now it is
  [0%, with the fewest samples needed](differences-from-proucl.md#differences-in-the-sample-sizes).

## What is not covered

- **691 numbers of the sheets were not compared in R.** 685 are critical values on imputed data, explained
  here below; 6 are counts of cells left out. Of the 793 key results that repeat a number of the tables, all but 2 counts were found there.

- Critical values on values imputed by ROS or put at DL or DL/2: they come from the same functions checked on the detected values.
- The graphs are checked by eye. The numbers they show are those of the sheets.
- The suggestion for detects that follow no distribution, with nondetects, is checked against the guide and not on ProUCL.
- The random choices are those of OpenUCL: R checks what is computed from them and that they are evenly spread.
- With fewer than about 10 values, or very skewed ones, a bootstrap limit with 2 000 runs can jump from one seed to another
  ([an example](differences-from-proucl.md#bca-bootstrap-of-the-kaplan-meier-mean)); `--boot` asks for more.
- More than 1001 observations with a lognormal fit, where ProUCL suggests nothing.
