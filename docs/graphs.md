# Graphs

Box plots, histograms, Q-Q plots and trends made to be read, and to go straight into a report: every
value in sight, the nondetects always marked, the conventions written in the figure itself.

Every picture on this page was made by OpenUCL, without retouching, from ProUCL's own example
files. Most show `Zn-Cu-two-zones-NDs.xls`: zinc and copper in the groundwater of two zones, with
nondetects.

- [Box plot](#box-plot) · [Histogram](#histogram) · [Q-Q plot](#q-q-plot)
- [Goodness of fit](#goodness-of-fit) · [Trend](#trend) · [Sample sizes](#sample-sizes) · [In the window](#in-the-window) · [Files for a report](#files-for-a-report)
- [Compared with ProUCL](#compared-with-proucl) · [How they are computed](#how-they-are-computed)

## Box plot

![Box plots of zinc in two zones, with every value beside the box](images/box-plot.png)

The box shows the summary, the points beside it show the data: here most of the zinc of Alluvial Fan is
reported at 10 or 20, and one value stands at 620. Filled points are detects, open ones
nondetects. In the shaded area, below the largest detection limit, the order of the values is
uncertain.

Where many values are equal or very close, their points overlap in part; each one is still drawn.

Reference lines, such as a screening level or a background limit, have a name and a value, and their
labels never overlap.

Several variables can share a graph. Each one then has its own detection limit:

![Box plots of copper and zinc in two zones](images/box-plot-all.png)

## Histogram

![Histograms of zinc in two zones, one above the other](images/histogram.png)

One panel per group, on the same horizontal axis, so that the groups compare at a glance. The
hatched part of a bar is made of nondetects, the number above it is the count, and the ticks
under the bars are the single values. A normal, gamma or lognormal curve can be fitted on top.

## Q-Q plot

![Lognormal Q-Q plot of zinc in two zones, with 95% bands](images/qq-plot.png)

Normal, gamma or lognormal, with the least squares line, its correlation R and a 95% band. The band is
computed point by point for a known line, and the line drawn follows the points: when a normal or lognormal distribution
fits, nearly every point falls in the band; with a gamma, about 97 in 100. Here the lognormal fits Basin Trough (R 0.988) and not
Alluvial Fan (R 0.818).

Graphs are on white. A dark background is a choice of its own, for a slide:

![Gamma Q-Q plot on a dark background](images/qq-plot-dark.png)

## Goodness of fit

Which distribution fits, and does the answer hold whatever is done with the nondetects? ProUCL answers one
case at a time, each in a window of its own. OpenUCL answers all of them in one document: a table
with every distribution and every treatment of the nondetects, where a click on a cell shows its Q-Q plot
and its tests.

![Goodness of fit of zinc in Basin Trough: the table of the fits and, below, the lognormal Q-Q plot of the chosen cell](images/window-gof.png)

The detects are marked as the ones to decide on, as ProUCL's guide says. Imputed values follow the distribution
used to impute them, so they make it look better than the data do; the window says so under the tests.

The groups can share a plot, with the conclusion of the tests beside each name:

![Lognormal Q-Q plot of zinc in two zones, with the nondetects imputed, and the tests of each zone](images/window-gof-groups.png)

And a summary has a row per series, to sort and to click through:

![Summary of the goodness of fit of copper and zinc in two zones](images/window-gof-summary.png)

## Trend

Is the concentration going down? OLS Regression, Mann-Kendall, Theil-Sen and Time Series Plot open one document,
each on its own view: the values in time, the two lines, and the answer of the test in words.

![A decreasing trend in well MW-28, with the Theil-Sen and OLS lines and the OLS bands](images/trend.png)

Where a line goes below zero, the area is shaded: a straight line no longer describes the data there, and the
window says from which time. It also warns when Mann-Kendall and the OLS line disagree.

The bands are a choice: the limits of the Theil-Sen slope, the confidence of the OLS line, or the prediction of a
single value.

**Several wells** go on one graph or in a panel each, whatever the number of values of each well:

![Manganese in three wells, one panel each, with the result of the test beside each name](images/trend-wells.png)

A summary has a row per well, with a small graph of its values, the direction found and the slopes:

![Summary of the trends of three wells](images/window-trend-summary.png)

**Real dates** work as they are, and the slopes are then per year:

![The trend of uranium on a date column, in the window](images/window-trend.png)

**The residuals of the OLS line** show whether its p-value can be trusted. They should scatter around zero with
no pattern in time, and follow a normal distribution. Those of MW-28 pass the test of normality, but the graph in
time shows what the test cannot see: they curve, so the decrease is not a straight line.

![Residuals of the OLS line of MW-28, in time and in a normal Q-Q plot](images/trend-residuals.png)

The scale starts linear, because on a logarithmic one a straight line looks curved.

## Sample sizes

How many samples does a study need? Stats/Sample Sizes → DQOs Based Sample Sizes answers without a data file and
without a dialog. The question and the numbers are on the right; the answer follows each change, in words, in numbers
and as a graph.

![Minimum sample size for a t-test in the window: the answer in words, its numbers, and the chance of a yes for every true mean](images/window-sample-sizes.png)

The curve is the chance that the test answers yes, for every true mean. In the gray region the truth is too close to the
action level to be told apart, so that is where a test may well miss it. Write how many samples you have, or can afford,
and a second curve shows what they give: here 12 samples instead of 21 would notice the difference 70 times out of 100
instead of 90.

The table below answers the usual doubt: the standard deviation is often only a guess, and the size changes a lot with
it. The graph exports like the others; File → Save As writes the plans you opened to a workbook or a text file.
[How the sizes are computed, and where they differ from ProUCL](differences-from-proucl.md#differences-in-the-sample-sizes).

## In the window

**1. Choose.** Graphs → Box Plot, Histogram or Q-Q Plots asks only for the variables and the group
column, and says what it will draw.

![The dialog that chooses variables, groups and nondetects](images/window-dialog.png)

**2. Look, and adjust.** One document holds every graph: all the groups together, each group on
its own, all the variables. The options are beside the graph and change it at once: no
dialog to reopen, nothing to compute again.

![A box plot in the window, with the list of graphs on the left and the options on the right](images/window-box-plot.png)

![A histogram in the window, with the fitted curve chosen on the right](images/window-histogram.png)

The theme of the window is one thing, the background of the graph another: in a dark window the
graph stays white, ready for the report, until you choose otherwise.

![The same histogram in the dark window: the graph is still on white](images/window-dark.png)

Under the graph are its numbers. The mouse over a point gives the value and its row in
the data, to find an outlier in the file.

Except for trends, the scale is logarithmic from the start when the values span more than 100 times, and the panel
says so; one click changes it.

## Files for a report

- **PNG** at 300 dpi, the resolution that journals and printers ask for.
- **SVG**, a drawing that stays sharp at any size and can be edited in Inkscape or Illustrator.
- **Copy** puts the picture on the clipboard.

The file is the graph as you see it, with its lines, scale and background. The name of the data
file and the version of OpenUCL are written at the bottom, so that a figure can always be traced
back.

## Compared with ProUCL

| | ProUCL 5.2 | OpenUCL |
|---|---|---|
| Single values on a box plot | only those beyond the whiskers | every value, detects and nondetects apart |
| Histogram | 3D bars | flat bars, one panel per group on a shared axis, counts written |
| Nondetects in a histogram | in the bars like the other values, counted in the side panel | hatched in the bars |
| Q-Q plot | best fit line | line and 95% band |
| Goodness of fit with nondetects | 19 menu entries, one output each | one document: every distribution and treatment, compared in a table |
| Time of a trend | numbers only | dates, numbers, or events in file order |
| Several wells in time | same number of values in each | any number of values; one graph or a panel each |
| Residuals of the OLS line | a table | a table, a graph in time and a Q-Q plot |
| Scale | linear | linear or logarithmic, chosen from the data and always stated |
| Options | nondetects and reference lines in a dialog before the graph; mean, median, normal curve and number of bins beside it | all beside the graph, at once |
| Reference lines | up to 4 | as many as needed, labels kept apart |
| Files | .bmp | .png at 300 dpi, .svg, clipboard |

## How they are computed

- **Quartiles**: linear interpolation between the ordered values (R's type 7, Excel's
  `QUARTILE.INC`), the same as in General Statistics. The whiskers end at the last value within
  1.5 times the height of the box.
- **Nondetects** are drawn at their detection limit, at half of it (DL/2), or not at all; the quartiles,
  the means and the lines follow the choice, and the figure states it.
- **Q-Q plots**: the normal and the lognormal ones use Blom's plotting positions,
  (i − 0.375)/(n + 0.25); the gamma one (i − 0.5)/n and the bias-corrected shape k\*. These are ProUCL's
  own: R agrees with its GOF Statistics sheet to 7 decimals in 9 cases out of 9.
- **Counting the nondetects** (ProUCL's Using Censored Plot): only the detects are points, at quantiles that
  leave room for the nondetects. With more than one detection limit OpenUCL uses the Helsel-Cohn positions,
  ProUCL others ([why](differences-from-proucl.md#censored-q-q-plot)).
- **95% band**: 1.96 pointwise standard errors of an order statistic around the line. It guides the eye; the
  decision belongs to the [goodness-of-fit tests](../README.md#what-openucl-computes-today).
- **Trend lines**: Theil-Sen passes through the median time and the median value, after averaging the values
  of the same time; its limits are Gilbert's. The OLS bands are the usual Student's t ones, and hold if the residuals
  are normal.
- **Trend test**: Mann-Kendall, one-sided. Below 23 values without ties the p is exact; otherwise it is the normal
  approximation.
- **Fitted curves**: maximum likelihood for the gamma; mean and standard deviation, of the values or of
  their logarithms, for the normal and the lognormal.
