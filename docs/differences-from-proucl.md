# Where OpenUCL differs from ProUCL

OpenUCL reproduces ProUCL 5.2. When ProUCL's result is approximate or wrong,
OpenUCL uses the correct method and lists the difference here. "Live" means
compared with ProUCL 5.2 output at Full Precision. File names are ProUCL's own
example files.

## Differences in results

### Land's H-UCL

ProUCL interpolates H from Land's (1975) tables, at 90% and 95% confidence only.
OpenUCL computes H exactly for any sample size and confidence level (conditional-t
polar integration). The difference also occurs inside the range of the tables (live):

| Data | n | sd of the logs | H, ProUCL | H, exact | Effect on the H-UCL |
|---|---|---|---|---|---|
| Oahu (Kaplan-Meier) | 24 | 0.547 | 2.02260 | 2.00677 | +0.2% |
| Blood_PB (Kaplan-Meier) | 27 | 0.873 | 2.36076 | 2.31572 | +0.8% |
| silver-data | 56 | 1.746 | – | – | +5.3% |
| TRS (Kaplan-Meier) | 55 | 3.286 | 5.69980 | 5.30698 | +19% |

Check on the last case: in 200 000 simulated samples, the UCL with the exact H
covered the true mean 94.96% of the time (target 95%).

### Shapiro-Wilk W

ProUCL uses the weights and critical values published in 1965 up to n = 50, and
Royston's 1982 approximation (AS 181, with Blom scores) above. Both were reproduced
to 7 decimals on live output. Up to n = 20 the 1965 weights are exact; beyond that
the weights drift from the exact ones (largest weight +0.024 at n = 50). For
silver-data (n = 56) ProUCL gives W = 0.2058, while the exact W is 0.1836.

OpenUCL uses Royston's 1995 algorithm (AS R94), as R and scipy do. It stayed within
0.0002 of the exact W on every data set checked. Conclusions can differ from
ProUCL's near the cut-off, and so can the recommended UCL.

### Upper tolerance limits: factor K

ProUCL uses a table up to n = 30 and Natrella's approximation above. OpenUCL computes
K from the noncentral t distribution for any n, confidence level and coverage.
Live: 2.309 against the exact 2.30929 at n = 24; 2.03198 against 2.03774 (−0.28%)
at n = 56.

### BCA bootstrap of the Kaplan-Meier mean

ProUCL's value is lower than the one computed by R's `boot` package on the three
data sets checked; the cause is unknown. OpenUCL follows the Technical Guide
(eq. 4-14 to 4-17) and agrees with R within bootstrap noise.

| 95% KM (BCA) UCL | ProUCL (live) | R `boot`, 20 000 runs | OpenUCL, 2 000 runs |
|---|---|---|---|
| Oahu | 1.226 | 1.287 | 1.308 |
| TRS | 12 625 | 13 868 | 14 305 |
| Blood_PB | 0.0673 | 0.0707 | 0.0709 |

### Gehan test with tied values

ProUCL does not average the ranks of equal detected values, so its z depends on which
sample is listed first. OpenUCL averages them, as in Gehan's original pairwise
definition; the order of the samples then only changes the sign. Without ties the two
programs agree (Tarone-ware-data: 1.812 in both).

| Data | ProUCL | ProUCL's method, samples swapped* | OpenUCL |
|---|---|---|---|
| Cu, Alluvial Fan against Basin Trough (Technical Guide, Table 6-8) | −1.372 | −0.028 | −0.708 |
| Site against Background (WMW-with NDs) | 1.152 | 1.220 | 1.187 |
| Cu against Zn (Zn-Cu-two-zones-NDs) | −9.928 | −9.646 | −9.814 |

\* computed with the method that reproduces ProUCL's printed values, sign turned back
for comparison; not run in ProUCL. Tarone-Ware matches ProUCL on every data set checked.

### Rosner outlier test

At every stage the test divides the largest distance from the mean by the standard
deviation (Rosner 1983, sample standard deviation). ProUCL divides by the population
standard deviation, with n instead of n − 1, at the first stage only; from the second
stage on it uses the sample one. Its first statistic is therefore too high by a factor
√(n / (n − 1)): 2% at n = 25, 0.9% at n = 56 (live, pyrene: 7.2417 against 7.17675). Near
the cut-off ProUCL can report one outlier more. The other stages and the critical values
agree.

### Wilcoxon-Mann-Whitney test, Form 2

The normal approximation includes a continuity correction of 0.5 towards the null
hypothesis, so its sign depends on the alternative. ProUCL always applies the one of
Form 1 (HA: sample 1 greater). In Form 2 (HA: sample 1 less) it has the wrong direction
and the p-value is slightly too low. In the Technical Guide's Table 6-7 ProUCL gives
z = −4.093 and p = 2.13E-5; the right values, given also by R, are −4.073 and 2.32E-5. The
effect grows as the samples get smaller.

### Kruskal-Wallis test with nondetects

The Technical Guide (section 9.3) ties all the nondetects together, but does not say how to
rank the detected values below the largest detection limit. OpenUCL ties them with the
nondetects, as the guide requires for the Wilcoxon-Mann-Whitney test (section 6.9.1.2), of
which Kruskal-Wallis is the extension to several groups. With a single detection limit
below every detected value the two readings give the same result. **This is our choice and
has not been compared with ProUCL output.** It can matter: for zinc in
Zn-Cu-two-zones-NDs, H = 5.565 (p = 0.018) with our reading and 6.701 (p = 0.0096) when
only the nondetects are tied.

### Dixon and Wilcoxon signed-rank tests

ProUCL uses tables of critical values: historical tables for Dixon; for the
signed-rank test, tables up to n = 20 and a normal approximation above (Technical
Guide 6.6.4). OpenUCL computes the exact distributions: Dixon up to n = 25 at any
significance level, signed-rank up to n = 1000.

The Dixon values were checked against the published tables, not against ProUCL output. For
the signed-rank test, OpenUCL finds the same T+ = 39 as ProUCL in the guide's Example 6-2
(Blood_PB); ProUCL's p there, 0.000123, is the normal approximation.

### Sign test

ProUCL uses a normal approximation above n = 40; OpenUCL uses the exact binomial
distribution for any n.

### Bootstrap UCLs

The two programs use different random number generators, so bootstrap UCLs never match
digit by digit. On the three data sets above, the Kaplan-Meier percentile bootstrap
differed by 0.2% to 3.5% and the bootstrap-t by 0.3% to 4.6%. OpenUCL prints the seed
on every sheet, so its own results can be reproduced.

### Small numerical differences

- **Gamma UCLs**: up to 0.00003 in relative terms, because ProUCL's chi-square quantile
  is approximate (OpenUCL's agrees with R).
- **Gamma Anderson-Darling critical values**: up to 0.6% between the nodes of the
  published tables.
- **GROS**: both programs raise imputed values below 0.01 to 0.01. OpenUCL never raises
  one above the detection limit of that nondetect.

## Where the Technical Guide and the ProUCL program disagree

OpenUCL follows the program in these cases:

- **Nonparametric percentiles**: the text of the guide and the program use Excel's
  `PERCENTILE.INC`; the worked example of eq. 3-1 uses the position p·n.
- **KM-gamma limits**: the program uses the bias-corrected shape k\* (KM); Table 4-4
  shows UCLs based on the uncorrected k hat.
- **Kaplan-Meier with nondetects below every detect**: the program assigns the remaining
  probability to the lowest detection limit (as R `survfit` does); eq. 4-1 sums over the
  detected values only.
