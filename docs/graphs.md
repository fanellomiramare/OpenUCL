# Graphs

Box plots, histograms and Q-Q plots made to be read, and to go straight into a report: every
value in sight, the nondetects always marked, the conventions written in the figure itself.

Every picture on this page was made by OpenUCL, without retouching, from
`Zn-Cu-two-zones-NDs.xls`, one of ProUCL's own example files: zinc and copper in the
groundwater of two zones, with nondetects.

- [Box plot](#box-plot) · [Histogram](#histogram) · [Q-Q plot](#q-q-plot)
- [Goodness of fit](#goodness-of-fit) · [In the window](#in-the-window) · [Files for a report](#files-for-a-report)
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

Normal, gamma or lognormal, with the least squares line, its correlation R and a 95% band: when a
distribution fits, about 95 points in 100 fall in the band. Here the lognormal fits Basin Trough (R 0.988) and not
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

The scale is logarithmic from the start when the values span more than 100 times, and the panel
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
  leave room for the nondetects. With more than one detection limit OpenUCL uses the Helsel-Cohn positions, and
  writes ProUCL's line beside its own ([why](differences-from-proucl.md#censored-q-q-plot)).
- **95% band**: 1.96 pointwise standard errors of an order statistic around the line. It guides the eye; the
  decision belongs to the [goodness-of-fit tests](../README.md#what-openucl-computes-today).
- **Fitted curves**: maximum likelihood for the gamma; mean and standard deviation, of the values or of
  their logarithms, for the normal and the lognormal.
