# Where OpenUCL differs from ProUCL

ProUCL made these methods available to everyone, and OpenUCL started from it. The differences are published here because better
numbers help everyone; the errors found in OpenUCL are in the [validation](validation.md#what-the-campaign-corrected).

OpenUCL reproduces ProUCL 5.2, and on most numbers the two programs agree: of those that both print on 41 sheets saved from
ProUCL, three out of four are the same to the last digit ([validation](validation.md)). Where ProUCL's result is approximate or
wrong, OpenUCL uses the correct method and lists the difference here, with the numbers to check it.

**[Errors in the ProUCL program](#errors-in-the-proucl-program)**: 🔴 [10 serious](#serious-errors) · 🟠 [15 moderate](#moderate-errors) · 🟡 [15 minor](#minor-errors)<br>
**[Limits worth knowing](#limits-worth-knowing)** · **[Choices of method](#choices-of-method)** · **[What OpenUCL does differently](#what-openucl-does-differently)**

"Live" means compared with ProUCL 5.2 output at Full Precision. File names are ProUCL's own example files, except `branches.xlsx`
and `branches-nds.xlsx`, two [files made for the validation](../validation/README.md) and run in ProUCL too.

## Errors in the ProUCL program

Found in December 2026 by running ProUCL 5.2 on its own example files and on a few made for the purpose
(Windows in Italian, Full Precision on in most runs) and checking the sheets, 41 of them number by number, with OpenUCL and R.
OpenUCL does not have them. They are sorted by what they can do to a result:

| Level | What it means |
|---|---|
| 🔴 **Serious** | can give a wrong result, or change a decision, and nothing on the sheet warns |
| 🟠 **Moderate** | a number slightly off, a sheet that contradicts itself, or a fault that stops the work |
| 🟡 **Minor** | a matter of presentation, or a negligible effect |
| 📘 | on any level: ProUCL's own Technical Guide says otherwise |

### Serious errors

| | Error | Case | ProUCL 5.2 | Correct |
|---|---|---|---|---|
| 🔴 | [Some `.xlsx` files read as zeros](#numbers-read-as-zero) | files written by Python (pandas, openpyxl) | every number is 0, no warning | the numbers |
| 🔴 | [Nonparametric UTL with nondetects](#nonparametric-utl-with-nondetects) | zinc, 117 values | 90 | 70 |
| 🔴 | [Proportion test on small samples](#proportion-test) 📘 | 7 of 24 above the limit, P0 = 0.1 | p = 0.005 | p = 0.015 |
| 🔴 | [Suggested UCL with nondetects](#ucl-suggested-for-lognormal-or-very-small-samples-with-nondetects) 📘 | 30 values, lognormal, sd of the logs 2.0 | KM H-UCL, 385 | no recommendation |
| 🔴 | [Kaplan-Meier BCA bootstrap UCL](#bca-bootstrap-of-the-kaplan-meier-mean) | 12 values, 2 nondetects | 13.75 (15% too low) | 16.18 |
| 🔴 | [Gamma UCLs with few degrees of freedom](#gamma-ucls-with-few-degrees-of-freedom) | 8 values, 2 nondetects | 3 461 (15% too low) | 4 077 |
| 🔴 | [GROS limits and the unit of the data](#gros-limits-and-the-unit-of-the-data) | arsenic (Oahu), µg/L or mg/L | 1.271 µg/L, or 0.00904 mg/L (7 times as much) | the same limit in both units |
| 🔴 | [Land's H-UCL](#lands-h-ucl) | 60 very skewed values | 105.5 (24% too high, on the cautious side) | 84.7 |
| 🔴 | [Gehan test with tied values](#gehan-test-with-tied-values) | copper in two zones | z = −1.37, or −0.03 with the samples swapped | z = −0.71 either way |
| 🔴 | [Nondetects imputed by ROS, by group](#nondetects-imputed-by-ros-by-group) | zinc in two zones | imputed values beside the rows of another group | each value in its own row |

### Moderate errors

| | Error | Case | ProUCL 5.2 | Correct |
|---|---|---|---|---|
| 🟠 | [Shapiro-Wilk W](#shapiro-wilk-w) | 56 values (silver) | 0.2058 | 0.1836 |
| 🟠 | [Rosner outlier test, first stage](#rosner-outlier-test) | 56 values (pyrene) | 7.242 | 7.177 |
| 🟠 | [Wilcoxon-Mann-Whitney, Form 2](#wilcoxon-mann-whitney-test-form-2-and-two-sided) | the guide's Table 6-7 | p = 2.13E-5 | p = 2.32E-5 |
| 🟠 | [Wilcoxon-Mann-Whitney, two-sided](#wilcoxon-mann-whitney-test-form-2-and-two-sided) | zinc in two zones, same ranks | p = 0.003926 | p = 0.003963 |
| 🟠 | [Mann-Kendall with repeated times](#other-moderate-errors) | MW-28 | S = −133, z = −5.000 | S = −136, z = −5.125 |
| 🟠 | [Theil-Sen, upper limit of the slope](#other-moderate-errors) | Val-A-miss | 42.16 | 42.92 |
| 🟠 | [Censored Q-Q plot](#censored-q-q-plot) | zinc, several detection limits | slope 0.774 | slope 0.890 |
| 🟠 | [Suggested UCL with nondetects, label](#other-moderate-errors) | 12 gamma values | “95% Hall's Bootstrap” | KM H-UCL |
| 🟠 | [Gamma goodness of fit, 3 values](#other-moderate-errors) | norm3 | both tests pass, conclusion “Not Gamma” | a conclusion that follows the tests |
| 🟠 | [Gamma BTVs with nondetects, nu star](#other-moderate-errors) | zinc | 34.70 | 35.15 |
| 🟠 | [Wilcoxon-Mann-Whitney, printed SD(U)](#other-moderate-errors) | zinc in two zones | 180.6 | 169.7 |
| 🟠 | [Outlier tests with DL/2, number of detects](#other-moderate-errors) | zinc in two zones | 67 and 50 | 51 and 46 |
| 🟠 | [Saved numbers](#other-moderate-errors) | any sheet | text, unusable in formulas | numbers |
| 🟠 | [Fields with decimals](#other-moderate-errors) | Windows with a decimal comma | OK blocked until every field is retyped | both separators accepted |
| 🟠 | [Two-sample dialog](#other-moderate-errors) | no group variable chosen | the program closes | the program stays open |

### Minor errors

🟡 Each is described here in full.

- **Sample size for acceptance sampling** 📘: the chi-square approximation can be one item lower than its own formula
  ([numbers](#differences-in-the-sample-sizes)).
- **Tolerance factor K of the UTLs**: ProUCL uses a table up to n = 30 and Natrella's approximation above. OpenUCL computes
  K from the noncentral t distribution for any n, confidence level and coverage.
  Live: 2.309 against the exact 2.30929 at n = 24; 2.03198 against 2.03774 (−0.28%)
  at n = 56.
- **Two-sided Wilcoxon signed-rank, sign of z**: z is printed positive also when T+ is below its mean. Aluminum
  against 8000: T+ = 134, mean 150, z printed 0.4428571 instead of −0.4428571. The p-value is right.
- **Gamma Anderson-Darling with a far outlier**: ProUCL loses digits in the upper tail. Zinc of Zn-Cu-two-zones-NDs, nondetects
  at DL: 9.20175 instead of 9.20173. The conclusions are the same.
- **Censored Q-Q plot, wrong label**: "Minimum Censored Quantile" is the largest quantile. Lognormal, Zn in
  Zn-Cu-two-zones-NDs: 2.554, the last point on the right of the graph.
- **Goodness of fit with nondetects, Log-ROS data**: the sheet prints "--" for k hat
  and theta hat, while the gamma graph of the same data computes them (k hat 1.0454).
- **Goodness of fit with nondetects**: the four Anderson-Darling rows have a statistic
  and a critical value but no conclusion; the Kolmogorov-Smirnov rows have one.
- **Full Precision ignored**: with the option on, the outlier tests, the classical ANOVA
  table, the two-sample t and F table, the OLS tables and the panel of the GOF graphs
  still show three or four significant digits.
- **General Statistics with nondetects**: the sheet is titled "General Statistics on
  Uncensored Data".
- **After Save As**, closing the sheet still asks whether to save it.
- **A workbook with several sheets** opens as "name.xls", "name_a.xls", even from an
  `.xlsx` file, and the sheet names are lost.
- **Two modules, one name**: the classical and the nonparametric ANOVA both produce
  ANOVACLASS.xls; Mann-Kendall and Theil-Sen both "Trend Test.gst"; the two time series
  plots both "Time Series.gst"; the sample sizes for the two-sample t, the Wilcoxon-Mann-Whitney test and acceptance
  sampling all SizeSStTest.xls, the name of the one-sample t. Other document names follow no common scheme.
- **Menus change with the data**: General Statistics and other menus
  have a "Full (w/o NDs) / With NDs" level only when the active sheet has `D_` columns, so
  the same command has two paths.
- **Graphs**: the x-axis labels of the Theil-Sen plot drop the decimals (ticks at 89.5
  read "89"); titles are cut off at the initial size of the GOF graphs; on box plots the
  labels of the line markers overlap; histogram axes have irregular steps.
- **Small inconsistencies**: sheets without nondetects speak of "Detected data"; the standard deviation of the Kaplan-Meier
  mean table is labeled "90KM SD"; the log panel shows a 12-hour clock without AM/PM; selection
  dialogs differ between modules (where the group variable sits, which columns are
  listed); text and numeric cells are mixed in one table; typos ("Regresion",
  "Dependendant", "Number or Reported Events", "Inputed ROS Options"); the same quantity
  has different labels on different sheets; About shows 5.2.0 while the program reports
  version 5.1.0.0.

## 🔴 Serious errors, one by one

### Numbers read as zero

An `.xlsx` file whose numeric cells carry the attribute
`t="n"` (valid, and the default type) opens with every number at 0, without a warning;
the log says the sheets "were imported". openpyxl, and so pandas `to_excel`, always
writes this attribute: sheets exported from Python open in ProUCL full of zeros. The
same file without the attribute opens correctly.

### Nonparametric UTL with nondetects

In Upper Limits/BTVs, With NDs, the sheet states
the order statistic r and the confidence it reaches, then prints the next value.
Zn in Zn-Cu-two-zones-NDs (n = 117): r = 115 and confidence 0.9357, both right, but
UTL 90, which is the 116th value; the 115th is 70. Without nondetects value and order
agree. Both programs give the same UPL (51) and USL (620).

The nondetects are the cause, and not the blank cell of that column: the same 117 values in a column without blanks give
90 again, and with one value left out (n = 116) ProUCL prints r = 114 and 90, while the 114th value is 70 (run in ProUCL on 23 December 2026).

### Proportion test

ProUCL prints a p-value from the normal approximation. OpenUCL concludes from the exact binomial
distribution, for any n, and shows the approximation beside it where n·P0 and n·(1 − P0) are at
least 5.

| Live ProUCL | n·P0 | ProUCL's p | Exact p |
|---|---|---|---|
| Aluminum above 10000 (SuperFund, 7 of 24), P0 = 0.1, two-sided | 2.4 | 0.0052757 | 0.0149123 |

The Technical Guide (section 6.6.2) says that ProUCL uses the exact distribution in such a case: the
program does not. When the two p-values lead to different conclusions, the
OpenUCL sheet says so in amber.

**Two-sided p.** OpenUCL takes twice the smaller tail. The rule written in the guide (section 6.6.2.3)
chooses the tail by comparing the values above with those below, which is right for P0 = 0.5 only: on the
aluminum above it would give twice P(B ≤ 7), that is 2, not a probability. ProUCL did not print that
value.

**Nondetects.** The guide asks for detection limits below the action level. OpenUCL also accepts a limit
equal to it, since a value below 10 is not above 10. With a limit above the action level it does not compute the
test, and says how many values are certainly above and how many may be.

### UCL suggested for lognormal or very small samples with nondetects

On three data sets with nondetects ProUCL does not suggest what the flowcharts of its own Technical Guide say (Appendix C).
OpenUCL follows the flowcharts and names the figure it used on the sheet.

| Data (branches-nds.xlsx) | Detects | Technical Guide, and OpenUCL | ProUCL program |
|---|---|---|---|
| nd8, n = 8 | not normal | Figure C-1, n < 10: no recommendation | KM (t) UCL, 692.3 |
| l30, n = 30 | lognormal, sd of the logs 0.784 | Figure C-5, n < 75: KM (t) 37.82 or KM BCA 43.16 | KM H-UCL, 35.49 |
| l30sd, n = 30 | lognormal, sd of the logs 2.008 | Figure C-5, n < 75: no recommendation | KM H-UCL, 385.4 |

From n = 75 on, guide and program agree on the KM H-UCL (l80). The other branches run in ProUCL, normal and
gamma, give the suggestion of the guide in both programs.

### BCA bootstrap of the Kaplan-Meier mean

ProUCL's value is lower than R's on the eleven data sets checked, by 2% to 24%; the cause is unknown. A bootstrap limit changes
with the random numbers, so R repeated it 400 times with 2 000 runs, as many as the two programs use: on seven data sets ProUCL is below
the lowest of the 400. OpenUCL follows the Technical Guide (eq. 4-14 to 4-17); with the same resamples R gives the same limit.

| 95% KM (BCA) UCL | ProUCL (live) | R, 100 000 runs or more | R, 2 000 runs: lowest and highest of 400 | OpenUCL, 2 000 runs |
|---|---|---|---|---|
| Oahu | **1.226** | 1.283 | 1.236 – 1.343 | 1.308 |
| TRS | **12 625** | 14 006 | 13 270 – 14 949 | 14 305 |
| Blood_PB | 0.0673 | 0.0703 | 0.0669 – 0.0754 | 0.0709 |
| nd8 (n = 8) | **706.1** | 931.7 | 711.1 – 936.6 | 714.4 |
| g12low (n = 12) | **13.75** | 16.18 | 14.60 – 17.62 | 15.89 |
| g30 (n = 30) | 26.54 | 27.05 | 26.24 – 27.85 | 27.13 |
| l30 (n = 30) | **37.62** | 42.98 | 40.61 – 45.54 | 43.16 |
| l30sd (n = 30) | **167.0** | 199.2 | 183.2 – 216.7 | 197.4 |
| g60 (n = 60) | 30.18 | 30.93 | 30.14 – 31.69 | 30.79 |
| g60low (n = 60) | 12.18 | 12.40 | 11.99 – 12.78 | 12.46 |
| l80 (n = 80) | **66.74** | 72.35 | 69.00 – 76.29 | 72.61 |

In bold, ProUCL below all 400; the last eight are in `branches-nds.xlsx`. With 8 values the limit jumps: one of them is 1 850, and
the limit falls near 712 or near 932 depending on the random numbers, in OpenUCL too. With so few values use more runs (`--boot 20000`
gives 932).

### Gamma UCLs with few degrees of freedom

The gamma UCLs divide by a low quantile of the chi-square distribution with ν = 2·n·k\* degrees of freedom. ProUCL's quantile
is an approximation, always too high, and the UCL is then too low. With ν above 20 the UCL is off by 0.003% at most, but the error
grows quickly as ν falls (live, compared with R's `qchisq`):

| Data | ν | Quantile at 5%, ProUCL | Exact (R) | Approximate gamma UCL | Adjusted gamma UCL |
|---|---|---|---|---|---|
| nd8 (Kaplan-Meier) | 3.01 | 0.37464 | 0.35418 | 1 989.6 instead of 2 104.6 (−5.5%) | 3 460.8 instead of 4 077.0 (−15%) |
| nd8 (GROS) | 3.23 | 0.44501 | 0.42753 | 1 793.9 instead of 1 867.3 (−3.9%) | 3 090.9 instead of 3 473.5 (−11%) |
| g12low (Kaplan-Meier) | 8.31 | 2.91514 | 2.91295 | −0.08% | −0.14% |
| none9 | 8.83 | 3.22445 | 3.22253 | −0.06% | −0.13% |

The GROS row has the nondetects raised to 0.01, [as ProUCL does](#gros-limits-and-the-unit-of-the-data), to show the effect of the quantile alone.

ν is small with few observations and very skewed data, where the UCL is already the most uncertain. OpenUCL computes the quantile
exactly.

### GROS limits and the unit of the data

Gamma ROS (GROS) replaces the nondetects with values read on a line, and the line can go below zero. ProUCL raises every value below
0.01 to 0.01, whatever the unit and the detection limit. The same data in another unit then give another limit (live, 95% adjusted
gamma UCL on GROS):

| Data | ProUCL, µg/L | ProUCL, the same data in mg/L | OpenUCL, µg/L | OpenUCL, mg/L |
|---|---|---|---|---|
| Arsenic (Oahu) | 1.271 | 0.00904, that is 9.04 µg/L | 1.271 | 0.001271 |
| g30 (branches-nds) | 36.02 | 0.0286, that is 28.6 µg/L | 34.13 | 0.03413 |

In mg/L, all the detected arsenic is below 0.01 (the largest is 0.0032), so ProUCL gives the nondetects values above every detect:
the mean becomes 0.00598 instead of 0.00096. For g30 the GROS limit is one of the two that ProUCL suggests. The sheet carries general
cautions on GROS (many nondetects, small k, few data), the same in both units, and nothing on the unit.

**OpenUCL raises a nondetect to 1% of its own detection limit at least**, so the limit follows the unit. With a detection limit of 1
the two rules are the same. Any minimum is a choice: the smaller it is, the higher the gamma limit. In 32 simulated cases of
10 000 samples each, the adjusted gamma UCL covered the true mean 94.6% of the times on average with 1% (82% in the worst case), and
92.0% with 10% (76%). When some nondetects are raised, the UCL sheet says how many, and to prefer Kaplan-Meier or LROS.

Where the line goes below the minimum, the GROS results of the two programs therefore differ in the usual unit too:

| 95% adjusted gamma UCL on GROS | Minimum of 0.01 | 1% of the detection limit |
|---|---|---|
| Blood_PB | 0.0636 | 0.0770 (+21%) |
| Pyrene | 235.0 | 218.6 (−7%) |
| TCE | 6.85 | 7.14 (+4%) |
| TRS | 16 167 | 15 711 (−3%) |
| Zinc (Zn-Cu-two-zones-NDs) | 27.44 | 26.64 (−3%) |

### Land's H-UCL

ProUCL interpolates H from Land's (1975) tables, at 90% and 95% confidence only.
OpenUCL computes H exactly for any sample size from 4 and any confidence level (conditional-t
polar integration); ProUCL prints an H-UCL with 3 values too. The difference also occurs inside the range of the tables (live):

| Data | n | sd of the logs | H, ProUCL | H, exact | Effect on the H-UCL |
|---|---|---|---|---|---|
| Oahu (Kaplan-Meier) | 24 | 0.547 | 2.02260 | 2.00677 | +0.2% |
| Blood_PB (Kaplan-Meier) | 27 | 0.873 | 2.36076 | 2.31572 | +0.8% |
| silver-data | 56 | 1.746 | – | – | +5.3% |
| TRS (Kaplan-Meier) | 55 | 3.286 | 5.69980 | 5.30698 | +19% |
| ln40 (branches.xlsx) | 40 | 1.418 | – | – | +1.8% |
| gam20low (branches.xlsx) | 20 | 2.435 | – | – | +8.1% |
| gam60low (branches.xlsx) | 60 | 2.418 | – | – | +24% |

In a few cases ProUCL's H-UCL is slightly lower, by less than 0.1%.

Check on TRS: in 200 000 simulated samples, the UCL with the exact H
covered the true mean 94.96% of the time (target 95%).

### Gehan test with tied values

ProUCL does not average the ranks of equal detected values, so its z depends on which
sample is listed first. OpenUCL averages them, as in Gehan's original pairwise
definition; the order of the samples then only changes the sign. Without ties the two
programs agree (Tarone-ware-data: 1.812 in both).

| Data | ProUCL | ProUCL, samples swapped* | OpenUCL |
|---|---|---|---|
| Cu, Alluvial Fan against Basin Trough (Technical Guide, Table 6-8) | −1.372 | −0.028 | −0.708 |
| Site against Background (WMW-with NDs) | 1.152 | 1.220 (computed) | 1.187 |
| Cu against Zn (Zn-Cu-two-zones-NDs) | −9.928 | −9.646 (computed) | −9.814 |

\* sign turned back for comparison. The first pair was run in ProUCL in both orders: z = −1.372 (p = 0.915), then
z = +0.0284 (p = 0.489), where +1.372 was expected. The other two are computed with the method that reproduces ProUCL's
printed values. Tarone-Ware matches ProUCL on every data set checked.

### Nondetects imputed by ROS, by group

The imputed column of a group is written
from row 1 down, not in the rows of that group, so the values end up next to rows of
another group. One missing value in a group stops the imputation of the whole group
("Bad Data was removed"), while the GOF with Log-ROS on the same data skips it.

## 🟠 Moderate errors, one by one

### Shapiro-Wilk W

ProUCL uses the weights and critical values published in 1965 up to n = 50, and
Royston's 1982 approximation (AS 181, with Blom scores) above. Both were reproduced
to 7 decimals on live output. Up to n = 20 the 1965 weights are exact; beyond that
the weights drift from the exact ones (largest weight +0.024 at n = 50). For
silver-data (n = 56) ProUCL gives W = 0.2058, while the exact W is 0.1836.

OpenUCL uses Royston's 1995 algorithm (AS R94), as R and scipy do. It stayed within
0.0002 of the exact W on every data set checked. Conclusions can differ from
ProUCL's near the cut-off, and so can the recommended UCL.

Among about 200 reference
data sets the recommended UCL changes twice: random-136 (n = 60, normal for OpenUCL at 0.01, not for
ProUCL: Student's t 1.2108 against approximate gamma 1.2215) and the Nitrate trend
data (n = 202, lognormal for ProUCL at 0.10: H-UCL 14.4878 against Student's t
14.4883). The sheets give OpenUCL's result only; up to v0.24.0 they also repeated ProUCL's.

### Rosner outlier test

At every stage the test divides the largest distance from the mean by the standard
deviation (Rosner 1983, sample standard deviation). ProUCL divides by the population
standard deviation, with n instead of n − 1, at the first stage only; from the second
stage on it uses the sample one. Its first statistic is therefore too high by a factor
√(n / (n − 1)): 2% at n = 25, 0.9% at n = 56 (live, pyrene: 7.2417 against 7.17675). Near
the cut-off ProUCL can report one outlier more. The other stages and the critical values
agree.

### Wilcoxon-Mann-Whitney test, Form 2 and two-sided

The normal approximation includes a continuity correction of 0.5 towards the null
hypothesis, so its sign depends on the alternative. ProUCL always applies the one of
Form 1 (HA: sample 1 greater). In Form 2 (HA: sample 1 less) it has the wrong direction
and the p-value is slightly too low. In the Technical Guide's Table 6-7 ProUCL gives
z = −4.093 and p = 2.13E-5; the right values, given also by R, are −4.073 and 2.32E-5. The
effect grows as the samples get smaller.

In the two-sided test ProUCL leaves the correction out, although it applies it in the one-sided forms. OpenUCL
applies it in every form, as R does. Live, zinc of Zn-Cu-two-zones-NDs, Alluvial Fan against Basin Trough:
z = −2.884063 and p = 0.0039258; with the correction and the same ranks they are −2.881117 and 0.0039627. OpenUCL
ranks the values at the largest detection limit differently ([why](#wilcoxon-mann-whitney-test-with-several-detection-limits)) and gives p = 0.0184587.

### Censored Q-Q plot

Goodness-of-Fit Tests → With NDs → Using Censored Plot draws the detects only, at quantiles that count
the nondetects. ProUCL ranks each nondetect at its detection limit, as if it had been measured
there: a nondetect below 10 is placed above a detected 9, although it may be smaller. Reproduced on a live run
(the table below) and on Figure 4-11 of the Technical Guide (slope 2.64, intercept 0.576, R 0.994).

OpenUCL uses the plotting positions for several detection limits (Helsel and Cohn 1988), the same as in the ROS
methods of both programs, so its line is the one that LROS imputes from. With one detection limit below every
detect the two plots are the same. The tests, on the detects, do not change.

| Lognormal censored plot | ProUCL's method | OpenUCL |
|---|---|---|
| Zn, all values (Zn-Cu-two-zones-NDs) | slope 0.774, intercept 2.615, R 0.946 | slope 0.890, intercept 2.542, R 0.955 |

### Other moderate errors

- **Mann-Kendall with repeated times**. Two measurements at the same time should count 0
  in S. ProUCL sorts by time and then by increasing value, so each such pair counts +1,
  pushing S towards an upward trend. MW-28 against Time (days)-6, three repeated times:
  S = −133 and z = −5.000 instead of −136 and −5.125. The standard deviation of S ignores them
  too: 26.4008 instead of 26.3439. OpenUCL counts such pairs 0, and corrects the variance as Kendall (1970) does,
  when a time column is given (`--time-col`, or the time column in the window). Up to v0.24 it corrected S only.
- **Theil-Sen confidence interval of the slope**. The upper limit is the M2-th ordered
  slope; Gilbert (1987), the source of the method, takes the (M2 + 1)-th, so the interval
  is one rank too narrow (42.16 instead of 42.92 on Val-A-miss). The Technical Guide also
  writes M2. OpenUCL follows Gilbert.
- **UCL suggested with nondetects, wrong label**: for gamma detects, k\* ≤ 1 and n < 15, the second suggestion is called "95% Hall's
  Bootstrap" but its value, 28.773386 on g12low, is the KM H-UCL of the same sheet, the method that the guide asks for.
- **Gamma goodness of fit with 3 observations**: both tests say "Detected data appear Gamma Distributed", and the conclusion
  below them "Data Not Gamma Distributed" (norm3 in branches.xlsx).
- **Gamma BTVs with nondetects** (With NDs, Gamma): "nu star (KM)" repeats nu hat,
  34.7026. The right value, 2·n·k\* = 35.1461, is the one the "All" sheet prints for the
  same data.
- **Wilcoxon-Mann-Whitney with nondetects, printed SD(U)**. "SD(U) - Adj ties" corrects
  for the ties among the detected values only, while z is computed with the standard
  deviation corrected for every tie, including the block of values below the largest
  detection limit. WMW-with NDs: printed 15.2245, used 14.6994. Zn by Zone: printed
  180.596, used 169.726. The z values and the p-values are right.
- **Outlier tests with DL/2**: "Number Detects" counts the nondetects too (67 and 50
  for Zn by Zone, instead of 51 and 46).
- **Numbers saved as text**, with the decimal comma of the system ("0,7481823"): in Excel
  they cannot be used in formulas.
- **Decimal fields** (Windows with a decimal comma): the defaults are written with a
  comma ("0,95") but the field accepts only a point, so OK stays blocked ("Unable to parse
  entry as a double value") even when nothing was changed. A typed comma turns into a
  point, and the point of the numeric keypad does not work: every field must be retyped
  with the point of the main keyboard.
- **Crash**: in the two-sample dialog, choosing "Using Group Variable" without a group
  variable and pressing OK closes ProUCL (unhandled .NET exception).

## Limits worth knowing

Not errors: ProUCL does what its User Guide says, or lacks an option. The effect on a result can still be large.

- **Values written `<0.5` are discarded** as text, like any missing value. They are the lowest values, so the mean and its UCL go up:
  43% on the Oahu arsenic data, 1.76 instead of 1.23 ([details](#differences-in-reading-the-data)).
- **Kruskal-Wallis and ANOVA ignore the `D_` columns**: each nondetect counts as if it had been measured. Zinc in two zones: p = 0.052, instead
  of 0.018 when the nondetects are ranked as such (next section).

### Kruskal-Wallis test with nondetects

The Technical Guide (section 9.3) ties all the nondetects together, but does not say how to
rank the detected values below the largest detection limit. OpenUCL ties them with the
nondetects, as the guide requires for the Wilcoxon-Mann-Whitney test (section 6.9.1.2), of
which Kruskal-Wallis is the extension to several groups. A detected value equal to the
largest limit is not tied ([why](#wilcoxon-mann-whitney-test-with-several-detection-limits)). With a single detection limit
below every detected value the two readings give the same result. It can matter: for zinc
in Zn-Cu-two-zones-NDs, H = 5.565 (p = 0.018) with our reading and 6.701 (p = 0.0096) when
only the nondetects are tied.

ProUCL has no nondetect option for this test, nor for the classical ANOVA: it ignores the
`D_` columns and ranks each nondetect at its detection limit as if it were measured. Live,
zinc above: H = 3.765 (p = 0.052, tie corrected). OpenUCL gives the same values when told
to ignore the nondetects (`--nd-flag-col none`); otherwise it applies the rule above (and the classical ANOVA
uses the detected values only).

## Choices of method

Both ways can be defended, or the difference is too small to matter. OpenUCL says what it does and why.

### Wilcoxon-Mann-Whitney test with several detection limits

With more than one detection limit, the Technical Guide (section 6.9.1.2) "censors all of
the observations below the largest DL, and are treated as NDs at the largest DL". The
sentence can be read two ways for a detected value **equal** to the largest detection limit:

- it is not *below* the limit, so it stays a detected value, ranked above every nondetect;
- the nondetects are placed *at* the limit, so they take its value and tie with it.

ProUCL follows the second reading ("All observations <= Max DL are ranked the same").
OpenUCL follows the first, which is also the usual practice for censored data (Helsel,
*Statistics for Censored Environmental Data*, 2012): a value measured at 10 is known to be
larger than one reported as "<10", and tying them discards that information. With a single
detection limit, or with no detected value equal to the largest one, the two readings agree.

Live comparison, zinc in Zn-Cu-two-zones-NDs, Alluvial Fan against Basin Trough, Form 1:
the largest detection limit is 10 and 25 detected values equal it. ProUCL ties 57
observations and gives W = 3463.5, z = −2.887, p = 0.9981. OpenUCL ties 32 and gives
z = −2.362, p = 0.9909. With ProUCL's reading, R reproduces ProUCL's values exactly. The
conclusion is the same here, but it can change near the significance level.

### Dixon and Wilcoxon signed-rank tests

ProUCL uses tables of critical values: historical tables for Dixon; for the
signed-rank test, tables up to n = 20 and a normal approximation above (Technical
Guide 6.6.4). OpenUCL computes the exact distributions: Dixon up to n = 25 at any
significance level, signed-rank up to n = 1000.

Live, Aluminum in SuperFund (n = 24): both programs give the statistics 0.067 (upper tail)
and 0.084 (lower tail). ProUCL's critical values are 0.367, 0.413 and 0.497 (10%, 5%, 1%);
the exact ones are 0.3662, 0.4129 and 0.4953. A statistic between the two could lead to
different conclusions. For
the signed-rank test, OpenUCL finds the same T+ = 39 as ProUCL in the guide's Example 6-2
(Blood_PB); ProUCL's p there, 0.000123, is the normal approximation. The sheet shows this
approximation too, in a row of its own: on Aluminum against 8000, two-sided, it is 0.657869 in both programs,
and the exact p is 0.663444.

### Sign test

ProUCL uses a normal approximation above n = 40; OpenUCL uses the exact binomial
distribution for any n.

### Bootstrap UCLs

The two programs use different random number generators, so bootstrap UCLs never match
digit by digit. On Oahu, TRS and Blood_PB, the Kaplan-Meier percentile bootstrap
differed by 0.2% to 3.5% and the bootstrap-t by 0.3% to 4.6%. OpenUCL prints the seed
on every sheet, so its own results can be reproduced.

Both print the Chebyshev limits on the mean at 90%, 95%, 97.5% and 99%, with and without nondetects.

### Small numerical differences

- **Gamma Anderson-Darling and Kolmogorov-Smirnov critical values**: up to 0.8% between
  the nodes of the published tables (for example, n = 97: Anderson-Darling 0.7781 against
  ProUCL's 0.7776, Kolmogorov-Smirnov 0.09307 against 0.09317), and about 3% for
  Kolmogorov-Smirnov at n = 117 (0.0847 against 0.0871). The statistics are the same.
- **Gamma Kolmogorov-Smirnov critical values above 1 000 observations**, where the published tables end. At 5%, lognormal data with k about 11:
  ProUCL 0.0217 against OpenUCL's 0.0205 at n = 2 000 (6% higher), 0.0182 against 0.0167 at n = 3 000 (9% higher). OpenUCL continues the
  table as 1/√n; simulations in R at n = 2 000 and 5 000 agree with it within 3%.
- **The same critical values with 3 or 4 observations**: the published tables start at n = 5. ProUCL continues them downwards,
  OpenUCL has [simulated them](../validation/gamma_small_n.R), 2 million samples per value. At 5% with n = 3 (norm3), Kolmogorov-Smirnov 0.417
  against ProUCL's 0.431, Anderson-Darling 0.584 against 0.635; with n = 4 (norm4) 0.394 in both, and 0.657 in both. Up to v0.24
  OpenUCL used the row of n = 5.
- **Lilliefors critical values with 3 observations**, below the published table: 0.372 at 10% and 0.470 at 1%, against ProUCL's 0.389 and
  0.429 (0.367 and 0.383 by simulation). At 1%, the level of the normal test in the suggestion, neither program can reject.
- **Mann-Kendall, tabulated p with tied values**: when ties make S odd, ProUCL reads its table at the next S towards zero
  (S = −47 in MW-1: 0.021, the entry of 46). OpenUCL gives the normal approximation corrected for the ties, 0.0191, the same as
  ProUCL's own approximate p.

### Where the Technical Guide and the ProUCL program disagree

OpenUCL follows the guide for the [UCL suggested with nondetects](#ucl-suggested-for-lognormal-or-very-small-samples-with-nondetects),
where the program does not apply its flowcharts. It follows the program in these cases:

- **Nonparametric percentiles**: the text of the guide and the program use Excel's
  `PERCENTILE.INC`; the worked example of eq. 3-1 uses the position p·n.
- **KM-gamma limits**: the program uses the bias-corrected shape k\* (KM); Table 4-4
  shows UCLs based on the uncorrected k hat.
- **Kaplan-Meier with nondetects below every detect**: the program assigns the remaining
  probability to the lowest detection limit (as R `survfit` does); eq. 4-1 sums over the
  detected values only.
- **Standard error of the lognormal MVUE mean**: eq. 2-16 is misprinted. Its first term reads [gₙ(2s²)]², with s the standard deviation
  of the logs, and must be [gₙ(s²/2)]², as in Gilbert (1987, eq. 13.5). On the guide's own Example 2-2 the printed formula gives 1 766 and
  the correct one 26.24. Only the second leads to the 95% Chebyshev (MVUE) UCL of 176.3 that ProUCL prints: the program is right.
- **Gamma UCL without nondetects, which one**: the text (section 2.5.2.2 and Table 2-12) goes by the bias-corrected shape k\* against 1, with
  the bootstrap-t or Hall's limit for k\* ≤ 1 and n < 15. The flowchart (Figure C-2) goes by k hat against 0.5, and asks for the adjusted
  gamma UCL below it. The program follows the flowchart.
- **Gamma UCL with exactly 50 observations**: section 2.4.2 gives the approximate UCL for n > 50 and the adjusted one for n ≤ 50. Table 2-12, the
  flowcharts and the sheets of the program use the approximate one from n = 50.
- **Gamma percentiles**: section 3.3.4 (eq. 3-5) puts the maximum likelihood estimates in the formula. The program uses the
  bias-corrected ones, k\* and theta\*.

One statement of the guide is wrong whatever the program does:

- **The USL95 is not a limit for any number of future observations.** Sections 3.1 and 3.6 say that current and future background observations are
  below it with 95% confidence, and that the false positive rate does not change with the number of comparisons. The 95% holds for the
  observations it was computed from. With 30 normal ones, 30 new observations of the same population are all below the USL95 86% of the times, and
  100 new ones 66% (simulated in R). With 100 samples, a site as clean as its background fails one time in three. Both programs compute the
  same USL: what changes is how to read it. For a number of comparisons known beforehand, the UPL for k future observations keeps its 95%.

## What OpenUCL does differently

### Differences in reading the data

What each cell counts as, in a table with one observation per row. ProUCL's rules are those
of its User Guide, section 1.2.4.

| Cell | ProUCL 5.2 | OpenUCL |
|---|---|---|
| `<0.5` among the values | text: discarded as a missing value | nondetect with detection limit 0.5, with or without a `D_` column |
| `<0`, or a nondetect with 0 as its limit | not checked here | a nondetect, and reported: most often a slip |
| other text (`ND`, `3.2 J`, `three`) | discarded as a missing value | left out too, and reported: text, row and reason |
| `1E31` and over | missing | the same, and reported |
| blank `D_` cell beside a value | nondetect | the same, and reported |
| `D_` column with values other than 0 and 1, or without its variable | not checked here | not used, and reported |
| `1,234` in a CSV file | not checked here | [decimals or thousands](format-packed.md#decimal-or-thousands), as the rest of the column says; in doubt left out, and reported |
| names of groups such as `001` and `1.10` in a CSV file | not checked here | as written: `1.10` is not `1.1` |

The `D_` column of a variable marks its nondetects without being named, in the window as in ProUCL and, from v1.0.0-beta, on the command
line too, where `--nd-flag-col none` ignores it.

**Why `<0.5` matters.** Laboratories report nondetects this way, and they are the lowest
values: discarding them raises the mean and its UCL. With the 13 nondetects of ProUCL's
Oahu arsenic data (n = 24) written as `<`, OpenUCL suggests the same 95% UCL as with the
`D_` column, 1.23 (KM t). On the 11 detected values alone the suggestion is 1.76
(Student's t), 43% higher.

**Nothing is left out in silence.** ProUCL prints how many values are missing. OpenUCL also
says which ones and why: the window colors the cells, with the reason on hover, and lists
the first texts and rows above the data ("Data check"); its dialogs count them beside each
variable; the command line prints the same list as warnings; the key results of a single
series give their number. Two of ProUCL's 28 example files hold such cells
(Theil-Sen-with missing-vals, Time-series-by-groups). Laboratory qualifiers such as `J` are not interpreted, because their meaning changes
from one laboratory to another.

A CSV row shorter than the header is reported as well, and a workbook with data on several
worksheets warns the command line's user that only the first is read, unless `--sheet`
names another.

### Differences with many results

- **Packed files.** ProUCL reads one series per column, or one column split by a group. OpenUCL
  also reads one series per row, thousands in a file, in the window too
  ([format](format-packed.md)).
- **A summary first.** ProUCL writes the results of several variables and groups one under the
  other in a single sheet. OpenUCL opens them on a summary with a row per result, which sorts
  and filters; each row leads to its sheet, and the saved workbook has the same summary with
  links.
- **A result that fails does not hide.** It keeps its row in the summary, with the reason, and
  can be listed on its own.
- **Many series at once.** They are computed on every core of the computer: the UCLs of 10 000
  series, each with 2000 bootstrap runs, take about 7 seconds on a 16-thread one. The results
  and their order do not depend on the number of cores.
- **Scripts know how it went.** ProUCL has no command line. OpenUCL ends with 0 when it is done,
  1 when no series gave a result, 2 for an unknown command and 3 for an error in the file or in
  the options.

### Differences in editing the data

The grid of the window changes the data in place, as ProUCL's does, with these differences:

- **Undo and redo** take back every change, the imputed columns included. ProUCL's Edit menu
  has Cut, Copy, Paste and Header Name only.
- **A renamed variable keeps its nondetects.** The status column is tied to the variable by
  its name (`Zn`, `D_Zn`): renaming `Zn` to `Zinc` renames `D_Zn` to `D_Zinc` in the same step.
  Otherwise its nondetects would count as detected.
- **The check follows the changes**: nondetects and cells left out are marked again after
  every change, so a mistyped number shows at once.
- **Copied numbers** carry the decimal separator of the system on Windows. With a decimal
  comma, a spreadsheet would read "8.5" as a date. A paste accepts both.
- **Save never replaces a file made by another program.** Of a workbook OpenUCL writes the open sheet
  only, without the other sheets, formulas and formats; of a CSV file, its own separators and encoding. The first Save asks
  for a name.
- **Results say what they come from**: computed on data changed and not saved, they are marked
  "changed in OpenUCL, not saved" and carry the hash of the changed data.

#### Imputed nondetects (ROS)

Stats/Sample Sizes → Imputed NDs using ROS Methods adds a column per variable: `LnROS_`,
`GROS_` or `NROS_` and its name.

- **Every value stays in its own row**, and the groups are imputed each on its own into the
  same column. ProUCL adds a column per group, filled from row 1 down, beside the rows of
  another group; one missing value stops the whole group
  ([details](#nondetects-imputed-by-ros-by-group)). The imputed values are the same: the four of Zn
  in Basin Trough (Zn-Cu-two-zones-NDs, lognormal ROS) are 3.48713, 4.98477, 1.87133 and
  6.36391 in both programs. The gamma and normal columns were not compared with ProUCL.
- **The dialog says when to be careful**, before adding anything: more than 50% of
  nondetects, against the advice of the User Guide (2.2); gamma values raised to 1% of the detection limit (all
  16 nondetects of Zn in Alluvial Fan); normal values of zero or less.

### Differences in the graphs

Examples and a full comparison: [Graphs](graphs.md).

- **Box plots use the quartiles of General Statistics** (R's type 7). ProUCL's come from its charting
  component, whose rule the User Guide leaves undocumented, and can differ from its own
  sheets: for Zn in Basin Trough (Zn-Cu-two-zones-NDs) Q3 is 28.75 in OpenUCL and about 30 on
  ProUCL's graph, so the upper whisker ends at 50 instead of 60.
- **The scale can start logarithmic**, when the largest value is more than 100 times the
  smallest. ProUCL's is linear. OpenUCL says so beside the graph, and one click changes it.
- **Every value is drawn** on a box plot, and nondetects are told apart in every graph. With several
  variables together, each has its own largest detection limit.
- **No "Multiple" commands.** The same command draws a variable, its groups and all the variables
  chosen, in one document.
- **Q-Q plots have ProUCL's plotting positions** (Blom for normal and lognormal, (i − 0.5)/n with
  k\* for gamma) and the same R, with a 95% band added.
- **Files** are PNG at 300 dpi and SVG. ProUCL saves .bmp only.

### Differences in the goodness of fit

- **One document for every menu entry.** ProUCL has an entry, and an output, for each distribution under each
  treatment of the nondetects. In OpenUCL each entry opens the same document on its own case, with the others one
  click away. The statistics and R are ProUCL's: on Zn (Zn-Cu-two-zones-NDs) they agree with its GOF Statistics
  sheet for the detects, DL, DL/2 and the three ROS methods.
- **The detects are marked as recommended**, as in the User Guide, and imputed or substituted values carry a
  caution. In Basin Trough the lognormal fits the detected copper only approximately, and fits without
  reservation once the nondetects are imputed by the lognormal itself.
- **Normal ROS can impute zero or negative values.** The gamma and the lognormal are then "not defined".

### Warnings before and after a computation

The defaults and the numbers are ProUCL's; what OpenUCL adds is a warning, in the dialog and, for the nondetects, on
the sheet and in the files saved from it:

- **Nondetects counted as detected.** "Full (w/o NDs)" and ANOVA ignore the marks of the data, as in ProUCL. The dialog and
  the sheet say how many values this concerns.
- **Wells taken together in a trend.** The dialog says when the same dates appear more than once, no group is chosen and a
  column of names would tell them apart.

### Differences in the hypothesis tests

![The question of a t-test in the window](images/window-test.png)

- **The hypothesis is a question.** "Is the mean above 8000?", with ProUCL's name under it (Form 1, Form 2, Form 2 with S,
  Two-sided) and a sketch of what the test can show. The substantial difference S is asked for only by the form that uses it.
- **The answer is in words**, with its limits. With S, rejecting H0 shows a mean below the action level plus S, not
  below the action level: the dialog and the sheet say so.
- **The command line has the same tests**: `--two-sided`, `--difference` and `--p0`. S does not apply to the proportion
  test nor, with two samples, to the rank tests, as in ProUCL.

Checked on live ProUCL: the t tests with S (one and two samples) and the two-sided two-sample t, sign and Tarone-Ware tests
give the same statistics and p-values, and so does the approximation of the two-sided signed-rank test. [Gehan](#gehan-test-with-tied-values) differs
where values are tied.

### Differences in the trend analysis

- **One document for OLS Regression, Mann-Kendall, Theil-Sen and Time Series Plot.** Each entry opens it on its own
  view, with the others one click away. On MW-28 (Trend-MW-28-Real-data) the OLS line, its table and its bands are
  ProUCL's.
- **Dates can be the time**, in the window and with `--time-col`; slopes are then per year of 365.25 days. ProUCL's
  User Guide asks for a numeric copy of the date column.
- **Without a time column the events are numbered from 1**, and a missing value keeps its place, as on ProUCL's time
  series plot. Up to v0.22 OpenUCL counted from 0 and closed the gaps: intercepts change, and so do slopes where
  values are missing.
- **Which Mann-Kendall p decides.** ProUCL prints a tabulated and an approximate p. OpenUCL computes the exact p below
  23 values without ties and concludes from it, as the Technical Guide asks; otherwise from the approximation.
  The sheet states which one was used.
- **Wells need not have the same number of values.** ProUCL's time series plot of several groups asks for it.
- **The residuals of the OLS line are drawn**, in time and in a normal Q-Q plot, with their Shapiro-Wilk test.
- **Warnings** appear when a line goes below zero within the data, and when Mann-Kendall and OLS disagree.

Two errors of ProUCL are corrected here: [Mann-Kendall with repeated times, and the upper limit of the Theil-Sen
slope](#other-moderate-errors).

### Differences in the sample sizes

Stats/Sample Sizes → DQOs Based Sample Sizes. The main number comes from the formulas of the Technical Guide (chapter 8), as
in ProUCL. All the worked examples of the two guides give the same numbers here, and so do the eight plans on the live
program, except for one approximation (below).

- **One document for the eight menu entries**, with no dialog: every change is computed at once
  ([example](graphs.md#sample-sizes)).
- **The size for the exact test is beside the number of the formula**, with the chance that the formula's number really
  gives. For the t tests (noncentral t distribution) the two almost always agree. For the proportion test the formula is a
  normal approximation and can fall short: with ProUCL's starting values (false rejection 5%, false acceptance 10%,
  P0 = 0.3, gray region 0.15) it asks for 87 samples, which notice the difference 88.9% of the times, not 90%. It takes
  98. OpenUCL then shows the chance in amber, and the exact size.
- **The exact size of the binomial tests** (proportion and sign) is the one from which the chance never falls below what
  was asked for: with whole counts it goes up and down as samples are added, so a smaller size can reach it by luck.
- **The chances of the Wilcoxon tests are approximate**, and marked "≈": those of the t-test with 16% fewer samples, the
  allowance that the Technical Guide makes.
- **Too few samples for a Wilcoxon test.** When the difference is more than about twice the standard deviation, the
  formulas can ask for so few samples that the test can never reject: 4 for the signed-rank test with 5% false rejection,
  10% false acceptance and a difference of 2.5 standard deviations, when its smallest p with 4 values is 0.0625. The
  number of the formula stays, with a chance of 0% and the fewest samples that the test needs, here 5.
- **Plans that cannot be.** When P0 plus or minus the gray region is not between 0 and 1 there is no such share to
  notice. As ProUCL, OpenUCL does not compute that side, and plans a two-sided test for the other one (P0 = 0.3, gray
  region 0.4: 13 samples); it also says why.
- **Noether's number for the Wilcoxon-Mann-Whitney test** is the one of the formula. MARSSIM asks to raise it by 20%:
  that is left to the user, as the sheet says.
- **Acceptance sampling, chi-square approximation**: with 1 non-conforming item allowed (95% confidence, 5% of the lot)
  the formula of the Technical Guide (8-17) gives 93.005, so 94 items; ProUCL prints 93. With 5 allowed and 10% of the lot
  it gives 102.37, so 103; ProUCL prints 102. Both are what comes out when half the number of items allowed, 0.5 and 2.5, is
  cut to a whole number. The exact binomial sizes, which are the ones to use, are the same in both programs: 93 and 103.

The User Guide (2.3) calls the input of the two Wilcoxon plans the standard deviation "of the test statistic". It is the standard
deviation of the data, as ProUCL's own dialog says.
