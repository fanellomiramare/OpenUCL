# Validation

What has been compared, with what, and how far apart the results are. Every difference has an
explanation: the ones that come from ProUCL are in [Where OpenUCL differs from ProUCL](differences-from-proucl.md).

The campaign can be repeated: [how](../validation/README.md).

- [Against R](#against-r) · [Matrix](#matrix) · [Against ProUCL](#against-live-proucl-52) · [Workbooks](#workbooks) · [What it corrected](#what-the-campaign-corrected) · [What is not covered](#what-is-not-covered)

## Against R

Every number on the sheets of OpenUCL, for the 28 example files of ProUCL 5.2 and two files made for the
branches of the UCL suggestion the examples never reach. R reads the data on its own and computes each number
from its packages (`survival`, `EnvStats`, `NADA`, `nortest`) or from the definition of the method.
Land's H is integrated numerically, without tables.

**41 485 numbers compared: 41 438 agree, 47 differ, and the 47 have two causes, both known.**

| Module | Numbers | Largest difference of the exact numbers | Simulated critical values, largest difference | Different |
|---|---|---|---|---|
| General statistics | 6 918 | 5e-12 | | 0 |
| Goodness of fit | 6 626 | 1e-10 | 3% | 10 ¹ |
| UCLs/EPCs | 6 986 | 6e-10 | 3% | 10 ¹ |
| Upper limits/BTVs | 11 096 | 2e-11 | 3% | 20 ¹ |
| Outlier tests | 4 047 | 1e-13 | 0.2% | 0 |
| Nondetect estimates | 1 466 | 2e-12 | | 0 |
| One-sample tests | 988 | 4e-14 | | 0 |
| Two-sample tests | 628 | 3e-13 | | 0 |
| ANOVA, Kruskal-Wallis | 487 | 1e-13 | | 0 |
| Trend | 528 | 2e-13 | | 7 ² |
| Sample sizes | 1 715 | 0 | | 0 |

Differences are relative: 1e-12 means that the first 12 digits are the same. Among the 6 986 numbers of the
UCLs there are 872 bootstrap limits, random in both programs, all inside the interval of R.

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
| Al-with-Outlier.xls | 43<br>1e-13 | 21<br>1e-12 | 45<br>5e-12 | 76<br>1e-12 | 42<br>2e-14 | 9<br>0 |  |  |  |  |
| ASHALL7groups.xls | 2 364<br>5e-12 | 1 106<br>5e-12 | 2 376<br>3e-10 | 4 028<br>2e-12 | 1 668<br>1e-13 | 504<br>2e-14 | 308<br>4e-15 | 76<br>8e-15 | 273<br>1e-13 |  |
| Blood_PB.xls | 61<br>3e-15 | 113<br>2e-13 | 60<br>2e-12 | 82<br>1e-12 | 27<br>2e-14 | 13<br>7e-16 | 38<br>2e-14 |  |  |  |
| branches-nds.xlsx | 488<br>1e-14 | 904<br>1e-12 | 480<br>3e-11 | 656<br>2e-11 | 231<br>5e-14 | 104<br>2e-15 |  |  |  |  |
| branches.xlsx | 430<br>2e-13 | 210<br>3e-13<br>**2 differ**¹ | 448<br>3e-11<br>**2 differ**¹ | 760<br>8e-12<br>**4 differ**¹ | 240<br>4e-14 | 90<br>4e-15 |  |  |  |  |
| Ex- lognormal-Gamma.xls | 43<br>4e-15 | 21<br>8e-14 | 45<br>6e-12 | 76<br>6e-12 | 54<br>2e-14 | 9<br>1e-15 |  |  |  |  |
| FULLIRIS-with-NDs.xls | 886<br>3e-13 | 1 436<br>4e-11 | 885<br>2e-10 | 1 282<br>9e-13 | 672<br>1e-13 | 188<br>5e-14 |  | 100<br>3e-13 | 92<br>2e-15 |  |
| ISM-discrete-data.xlsx | 129<br>4e-14 | 63<br>3e-12<br>**2 differ**¹ | 133<br>3e-10<br>**2 differ**¹ | 228<br>3e-12<br>**4 differ**¹ | 66<br>1e-13 | 27<br>3e-13 |  |  |  |  |
| Ln(2,2)-data-Gen-Stats.xls | 43<br>1e-14 | 21<br>2e-14 | 45<br>1e-11 | 76<br>3e-12 | 42<br>3e-14 | 9<br>7e-16 |  |  |  |  |
| MW-1-8-9.xls | 172<br>1e-13 | 84<br>5e-12 | 180<br>2e-11 | 304<br>2e-12 | 78<br>3e-14 | 36<br>3e-16 | 132<br>2e-15 | 38<br>9e-15 | 23<br>9e-16 | 106<br>1e-14 |
| Nitrate-data-trend-test.xls | 43<br>2e-13 | 21<br>1e-10 | 45<br>6e-10 | 76<br>5e-13 | 42<br>1e-13 | 9<br>2e-14 | 44<br>3e-15 |  |  | 35<br>2e-13<br>**7 differ**² |
| Oahu.xls | 61<br>6e-15 | 113<br>2e-12 | 60<br>9e-13 | 82<br>2e-12 | 12<br>0 | 13<br>7e-16 |  |  |  |  |
| Onsite-Lead.xls | 43<br>1e-15 | 21<br>6e-15 | 45<br>1e-12 | 76<br>4e-12 | 12<br>0 | 9<br>8e-16 | 44<br>1e-14 |  |  |  |
| pyrene-She-data.xls | 61<br>9e-15 | 113<br>7e-14 | 60<br>1e-11 | 82<br>9e-13 | 42<br>4e-14 | 13<br>2e-16 | 44<br>3e-14 |  |  |  |
| silver-data.xls | 104<br>6e-15 | 134<br>1e-13 | 105<br>2e-11 | 158<br>2e-12 | 69<br>4e-14 | 22<br>5e-15 |  |  |  |  |
| SuperFund.xls | 473<br>2e-13 | 231<br>1e-11 | 495<br>7e-12 | 836<br>6e-12 | 132<br>0 | 99<br>9e-15 | 126<br>1e-14 | 76<br>4e-14 |  |  |
| Tarone-ware-data.xls | 244<br>2e-14 | 496<br>4e-12<br>**6 differ**¹ | 234<br>3e-12<br>**6 differ**¹ | 328<br>9e-12<br>**12 differ**¹ | 48<br>0 | 52<br>2e-12 |  | 100<br>2e-14 |  |  |
| TCE-NDs-Blanks-data.xls | 61<br>2e-15 | 104<br>2e-13 | 60<br>7e-13 | 82<br>2e-12 | 12<br>0 | 13<br>2e-16 | 38<br>6e-15 |  |  |  |
| Theil-Sen-with missing-vals.xls | 43<br>6e-16 | 21<br>1e-13 | 45<br>2e-12 | 76<br>9e-13 | 12<br>0 | 9<br>1e-14 |  |  |  | 35<br>4e-14 |
| Time-series-by-groups.xls | 129<br>5e-15 | 63<br>3e-13 | 135<br>4e-12 | 228<br>2e-11 | 36<br>0 | 27<br>3e-16 |  |  | 23<br>1e-14 | 108<br>5e-15 |
| Trend-MW-28-Real-data.xls | 43<br>3e-15 | 21<br>2e-14 | 45<br>9e-12 | 76<br>8e-12 | 12<br>0 | 9<br>3e-16 |  |  |  | 71<br>2e-14 |
| Trend-MW-Real-data.xls | 43<br>3e-15 | 21<br>2e-14 | 45<br>9e-12 | 76<br>8e-12 | 12<br>0 | 9<br>3e-16 |  |  |  | 35<br>5e-15 |
| Trend-Sulfate -OLS.xls | 43<br>3e-14 | 21<br>1e-12 | 45<br>3e-12 | 76<br>9e-13 | 12<br>0 | 9<br>1e-14 |  |  |  | 35<br>2e-14 |
| Trend-Theil-sodium.xls | 43<br>2e-13 | 21<br>1e-12 | 45<br>1e-12 | 76<br>1e-12 | 12<br>0 | 9<br>2e-14 |  |  |  | 36<br>3e-14 |
| Trend data-with missing.xls | 43<br>7e-16 | 21<br>5e-13 | 45<br>3e-13 | 76<br>3e-12 | 12<br>0 | 9<br>2e-16 |  |  |  | 67<br>2e-14 |
| TRS-Real-data-with-NDs.xls | 61<br>3e-15 | 113<br>2e-13 | 60<br>5e-11 | 82<br>4e-12 | 42<br>4e-14 | 13<br>2e-15 |  |  |  |  |
| WMW-with NDs.xls | 122<br>5e-14 | 237<br>1e-13 | 120<br>1e-12 | 164<br>7e-12 | 24<br>0 | 26<br>4e-15 |  | 50<br>4e-15 |  |  |
| WMW-with ties.xls | 86<br>5e-13 | 42<br>5e-13 | 90<br>4e-12 | 152<br>3e-12 | 66<br>2e-14 | 18<br>1e-15 |  | 38<br>1e-15 |  |  |
| WSR EPA (2006).xls | 147<br>6e-15 | 155<br>1e-12 | 150<br>2e-11 | 234<br>2e-12 | 66<br>3e-14 | 31<br>3e-15 | 126<br>2e-14 |  |  |  |
| Zn-Cu-two-zones-NDs.xls | 366<br>1e-13 | 678<br>3e-13 | 360<br>6e-11 | 492<br>2e-12 | 252<br>7e-14 | 78<br>2e-15 | 88<br>4e-14 | 150<br>5e-14 | 76<br>4e-14 |  |

## Against live ProUCL 5.2

The sheets saved from ProUCL 5.2 during the project, most with full precision on: 39 sheets on 10 of the example files and
the two files made for the branches, from every module but the graphs and the sample sizes, which were compared on screen.
Each number ProUCL prints was looked for among those of OpenUCL for the same data, 5 555 in all:

- **3 193 are the same**, to the last digit printed;
- **75 differ in the last digits only** (at most 5 in 100 000);
- **731 differ for a reason on the page of the differences**: critical values, chi-square quantile, tolerance factor K, Land's H,
  ties and continuity in the rank tests, Rosner's first stage, Mann-Kendall with repeated times;
- **180 are bootstrap limits**, random in both programs. Without nondetects they agree within the spread of 2 000 runs; with
  nondetects ProUCL's BCA limit is too low, as R confirms;
- **1 376 are quantities OpenUCL does not show**, such as degrees of freedom of the gamma fit, rank sums,
  the 97.5% and 99% Chebyshev limits on the mean, or DL/2 estimates, or are only written in another form (`<1e-4`).

No number was left without an explanation. In the same sheets are ProUCL's own Shapiro-Wilk statistics, which OpenUCL repeats
beside its own and R does not have.

For the quantities that both programs show, the largest differences on the 40 UCL and BTV series of the last runs:

| Quantity | Largest difference | Cause |
|---|---|---|
| t, CLT, Chebyshev, KM (t) and KM (z) UCLs; percentiles, UPLs and USLs | 7e-6 | digits printed by ProUCL |
| UTLs and tolerance factor K | 0.3% | exact K |
| Approximate and adjusted gamma UCLs | 0.13%; 15% with ν = 3 | [chi-square quantile](differences-from-proucl.md#gamma-ucls-with-few-degrees-of-freedom) |
| Critical values of the gamma tests, n ≥ 5 | 0.8% | interpolation between the nodes of the tables |
| Land's H-UCL and KM H-UCL | 24% | [exact H](differences-from-proucl.md#lands-h-ucl) |

**Suggested UCL.** The 10 series of `branches.xlsx`, 5 of the 8 of `branches-nds.xlsx` and the 10 remaining variables of SuperFund get the
same suggestion from both programs. In the other three ProUCL does not follow
[the flowcharts of its guide](differences-from-proucl.md#ucl-suggested-for-lognormal-or-very-small-samples-with-nondetects).

## Workbooks

The Excel workbooks written by the program, for every case of the matrix that the command line can run, opened with another
program and compared with R: **13 159 numbers, none different**.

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

## What is not covered

- ProUCL's own Shapiro-Wilk, for comparison only, is checked on the saved ProUCL sheets and not in R.
- Critical values on values imputed by ROS or put at DL or DL/2: they come from the same functions checked on the detected values.
- The graphs are checked by eye. The numbers they show are those of the sheets.
- The suggestion for detects that follow no distribution, with nondetects, is checked against the guide and not on ProUCL.
- More than 1001 observations with a lognormal fit, where ProUCL suggests nothing.
