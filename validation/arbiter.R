# Computes again, in R, the numbers on the sheets of OpenUCL and compares them (see README.md):
# Rscript validation/arbiter.R <results.tsv> <folder of the CSV files> <output folder> [R library]
# The data are read by LibreOffice, not by OpenUCL; the methods come from base R, survival, EnvStats
# and NADA, or from their definition when no package has them.

arguments <- commandArgs(TRUE)
if (length(arguments) > 3) .libPaths(c(arguments[4], .libPaths()))
suppressPackageStartupMessages({ library(EnvStats); library(NADA); library(survival); library(parallel) })
here <- dirname(sub("^--file=", "", grep("^--file=", commandArgs(), value = TRUE)))
RUNS <- 20000 # as OpenUCL in the export
# The random choices of OpenUCL for samples of n values, one column per resample: with the same ones the
# bootstrap limits have to be the same numbers. More columns than runs: see km_boot.
draws <- function(n) {
  path <- file.path(sub("\\.tsv$", ".draws", arguments[1]), paste0(n, ".bin"))
  matrix(readBin(path, "integer", file.size(path) / 2, size = 2, signed = FALSE) + 1L, n)
}
resamples <- function(x) { i <- draws(length(x)); matrix(x[i[, seq_len(RUNS)]], length(x)) }

# ---- data ----------------------------------------------------------------------------------------

number <- function(x) {
  v <- suppressWarnings(as.numeric(sub(",", ".", x, fixed = TRUE)))
  ifelse(!is.na(v) & v < 1e31, v, NA)
}
read_file <- function(folder, file) {
  path <- file.path(folder, sub("\\.xlsx?$", ".csv", file))
  read.csv(path, colClasses = "character", check.names = FALSE, fileEncoding = "UTF-8", na.strings = "")
}
# One data frame per group: x, nd, t (time).
series <- function(table, value, flag = "", group = "", time = "") {
  d <- data.frame(x = number(table[[value]]))
  d$nd <- if (nzchar(flag)) number(table[[flag]]) %in% 0 else FALSE
  g <- if (nzchar(group)) trimws(table[[group]]) else rep("", nrow(d))
  if (time == "") d$t <- ave(seq_len(nrow(d)), g, FUN = seq_along)
  else {
    d$t <- number(table[[time]])
    if (all(is.na(d$t))) d$t <- as.numeric(as.Date(table[[time]], "%d/%m/%Y") - as.Date("1899-12-30"))
  }
  keep <- !is.na(g) & !is.na(d$x) & !is.na(d$t)
  lapply(split(d[keep, ], factor(g[keep], unique(g[keep]))),
         function(s) { attr(s, "missing") <- sum(is.na(d$x) & g %in% g[as.integer(rownames(s)[1])]); s })
}

# ---- estimates -----------------------------------------------------------------------------------

skew <- function(x) { n <- length(x); n / ((n - 1) * (n - 2)) * sum(((x - mean(x)) / sd(x))^3) }
gamma_fit <- function(x) {
  s <- log(mean(x)) - mean(log(x)); n <- length(x)
  if (any(x <= 0) || !is.finite(s) || s < 1e-14) return(NULL)
  k <- exp(uniroot(function(l) l - digamma(exp(l)) - s, c(-12, 25), tol = 1e-15, maxiter = 5000)$root)
  star <- (n - 3) * k / n + 2 / (3 * n)
  list(k = k, theta = mean(x) / k, k_star = star, theta_star = mean(x) / star)
}
# Kaplan-Meier as the survival of the reversed values, with the mass left over at the lowest one
# (Efron), as survfit and ProUCL do. EnvStats and NADA leave it at the lowest detect.
km <- function(x, nd) {
  top <- max(x) + 1; n <- length(x)
  f <- survfit(Surv(top - x, !nd) ~ 1)
  t <- summary(f, rmean = top - min(x))$table; k <- sum(!nd); m <- top - t[["rmean"]]
  p <- -diff(c(1, head(f$surv, -1), 0))
  se <- if (k > 1 && length(unique(x)) > 1) sqrt(k / (k - 1)) * t[["se(rmean)"]] else NaN
  c(mean = m, sd = sqrt(sum(p * (top - f$time - m)^2)), se = se)
}
# Regression on order statistics: NADA's positions, or the ranks when the only limit is below every detect.
positions <- function(x, nd, gamma) {
  if (length(unique(x[nd])) == 1 && all(x[!nd] > max(x[nd]))) {
    n <- length(x); i <- rank(ifelse(nd, -Inf, x), ties.method = "first")
    if (gamma) (i - 0.5) / n else (i - 0.375) / (n + 0.25)
  } else hc.ppoints(x, nd)
}
ros <- function(x, nd, q = qnorm, to = identity, back = identity, gamma = FALSE) {
  o <- order(x, !nd); x <- x[o]; nd <- nd[o]
  p <- positions(x, nd, gamma)
  line <- unname(coef(lm(to(x[!nd]) ~ q(p[!nd]))))
  c(x[!nd], back(line[1] + line[2] * q(p[nd])))
}
lros <- function(x, nd) ros(x, nd, qnorm, log, exp)
gros <- function(x, nd) {
  f <- gamma_fit(x[!nd]); limits <- sort(x[nd])
  v <- ros(x, nd, function(p) qgamma(p, f$k, scale = f$theta), gamma = TRUE)
  low <- (sum(!nd) + 1):length(v)
  v[low] <- pmax(v[low], pmin(0.01, limits))
  v
}

# Land (1971) from its definition: with theta = mu + sigma^2/2, the mean of the logs given
# W = SS + n (mean - theta)^2 has density (W - n u^2)^((n-3)/2) exp(-n u / 2) when theta is true.
land_ucl <- function(m, s, n, cc) {
  ss <- (n - 1) * s^2
  tail <- function(theta) {
    u <- m - theta; w <- sqrt((ss + n * u^2) / n)
    f <- function(a, shift) cos(a)^(n - 2) * exp(-n * w * (sin(a) - shift) / 2)
    grid <- seq(-pi / 2, pi / 2, length.out = 4001)
    logs <- (n - 2) * log(pmax(cos(grid), 1e-300)) - n * w * sin(grid) / 2
    top <- grid[which.max(logs)]; at <- max(logs)
    g <- function(a) exp((n - 2) * log(pmax(cos(a), 1e-300)) - n * w * sin(a) / 2 - at)
    here <- asin(max(-1, min(1, u / w)))
    piece <- function(a, b) {
      cuts <- sort(unique(pmin(b, pmax(a, c(a, top - 0.3, top - 0.05, top, top + 0.05, top + 0.3, b)))))
      sum(mapply(function(l, h) integrate(g, l, h, rel.tol = 1e-11, subdivisions = 500)$value,
                 cuts[-length(cuts)], cuts[-1]))
    }
    piece(-pi / 2, here) / piece(-pi / 2, pi / 2)
  }
  low <- m + s^2 / 2
  high <- low + s + s^2
  while (tail(high) > 1 - cc) high <- high + s + s^2
  uniroot(function(t) tail(t) - (1 - cc), c(low - s, high), tol = 1e-12)$root
}

beta_level <- function(n) { # TG Table 2-2 at 0.05
  if (n > 40) 0.05 - (0.05 - 0.044) * 40 / n
  else approx(c(5, 10, 20, 40), c(0.0086, 0.0267, 0.0380, 0.0440), max(n, 5))$y
}
g_finney <- function(m, z) { # the series summed as a Bessel function
  w <- m^2 * z / (2 * (m + 1)); a <- m / 2
  if (w == 0) 1 else exp(lgamma(a) + (1 - a) / 2 * log(w) + log(besselI(2 * sqrt(w), a - 1, TRUE)) + 2 * sqrt(w))
}

# ---- expected values -----------------------------------------------------------------------------

v <- function(row, column, value, section = "") {
  if (!length(value)) return(NULL)
  data.frame(section, row, column, value = as.numeric(value))
}
all_of <- function(column, ..., section = "") {
  x <- list(...)
  do.call(rbind, Map(function(row, value) v(row, column, value, section = section), names(x), x))
}

ranked <- function(sorted, p) sorted[pmax(1, pmin(length(sorted), ceiling(p * length(sorted) - 1e-9)))]
bca <- function(row, means, point, jackknife) { # a mean equal to the point but for its rounding is not below it
  below <- mean(means < point - 1e-12 * max(abs(means)))
  z0 <- if (below == 0) -6 else if (below == 1) 6 else qnorm(below); d <- mean(jackknife) - jackknife
  a <- if (any(d != 0)) sum(d^3) / (6 * sum(d^2)^1.5) else 0
  s <- z0 + qnorm(0.95)
  v(row, "UCL", ranked(means, min(max(pnorm(z0 + s / (1 - a * s)), 1 / RUNS), 1 - 1 / RUNS)))
}

stats <- function(s, log) {
  x <- s$x; nd <- s$nd
  if (log) { if (any(x <= 0)) return(NULL); x <- log(x) }
  d <- x[!nd]; n <- length(d)
  if (log && !n) return(NULL)
  r <- all_of("value", number = n, missing = attr(s, "missing"), minimum = min(d), maximum = max(d), mean = mean(d), median = median(d),
    variance = var(d), sd = sd(d), SEM = sd(d) / sqrt(n), "MAD/0.675" = mad(d, constant = 1 / 0.6745),
    skewness = skew(d), kurtosis = kurtosis(d), CV = sd(d) / mean(d))
  if (!log && all(d > 0)) r <- rbind(r, v("geometric mean", "value", exp(mean(log(d)))))
  p <- c("10%" = .1, "20%" = .2, "25% (Q1)" = .25, "50% (median)" = .5, "75% (Q3)" = .75, "80%" = .8,
         "90%" = .9, "95%" = .95, "99%" = .99)
  r <- rbind(r, v(names(p), "value", quantile(x, p, type = 7)))
  if (any(nd)) {
    k <- km(x, nd)
    r <- rbind(r, all_of("value", detects = n, nondetects = sum(nd), "% nondetects" = 100 * mean(nd),
      "smallest nondetect" = min(x[nd]), "largest nondetect" = max(x[nd]), "KM mean" = k[["mean"]],
      "KM variance" = k[["sd"]]^2, "KM sd" = k[["sd"]], "KM CV" = k[["sd"]] / k[["mean"]]))
  }
  r
}

gof_tests <- function(d, section) {
  simulate <- section %in% c("", "goodness of fit (detected observations)") # the same tables serve the ROS data
  normal <- function(x, prefix) {
    if (sd(x) == 0) return(NULL)
    w <- shapiro.test(x)
    ks <- if (length(x) > 4) lillie.test(x)$statistic else ks.test(x, "pnorm", mean(x), sd(x))$statistic
    rbind(v(paste0(prefix, "Shapiro-Wilk (AS R94)"), "statistic", w$statistic, section = section),
          v(paste0(prefix, "Shapiro-Wilk (AS R94)"), "critical / p", w$p.value, section = section),
          v(paste0(prefix, "Lilliefors K-S"), "statistic", ks, section = section),
          if (simulate) v(paste0(prefix, "Lilliefors K-S"), "critical / p", lilliefors_critical(length(x))[[2]], section = section))
  }
  r <- normal(d, "")
  if (all(d > 0)) {
    r <- rbind(r, normal(log(d), "lognormal "))
    if (!is.null(f <- gamma_fit(d))) {
      n <- length(d); o <- sort(d); i <- seq_len(n)
      a2 <- -n - mean((2 * i - 1) * (pgamma(o, f$k, scale = f$theta, log.p = TRUE) +
        rev(pgamma(o, f$k, scale = f$theta, lower.tail = FALSE, log.p = TRUE))))
      ks <- suppressWarnings(ks.test(d, "pgamma", f$k, scale = f$theta)$statistic)
      r <- rbind(r, v("Gamma A-D (SSI 2002)", "statistic", a2, section = section),
                 v("Gamma K-S (SSI 2002)", "statistic", ks, section = section))
      if (simulate) critical <- once(paste(n, f$k), function() gamma_critical(n, f$k))
      if (simulate) r <- rbind(r, v("Gamma A-D (SSI 2002)", "critical / p", critical[1], section = section),
                 v("Gamma K-S (SSI 2002)", "critical / p", critical[2], section = section))
    }
  }
  r
}
lillie.test <- nortest::lillie.test

# Critical values at 5%, simulated: OpenUCL takes them from tables.
memory <- new.env()
once <- function(key, work) { key <- as.character(key)
  if (is.null(memory[[key]])) memory[[key]] <- work()
  memory[[key]] }
sort_columns <- function(x) matrix(x[order(col(x), x, method = "radix")], nrow(x))
row_by_row <- function(x, f) { r <- x[1, ]; for (i in seq_len(nrow(x))[-1]) r <- f(r, x[i, ]); r }
distance <- function(p, n) row_by_row(matrix(pmax(seq_len(n) / n - p, p - (seq_len(n) - 1) / n), n), pmax)
lilliefors_critical <- function(n) once(n, function() { # at 10%, 5% and 1%
  x <- sort_columns(matrix(rnorm(n * RUNS), n)); m <- colMeans(x)
  z <- sweep(sweep(x, 2, m), 2, sqrt(colSums(sweep(x, 2, m)^2) / (n - 1)), "/")
  unname(quantile(distance(pnorm(z), n), c(.90, .95, .99)))
})
gamma_critical <- function(n, k) {
  x <- sort_columns(matrix(pmax(rgamma(n * RUNS / 2, k), 1e-300), n)); m <- colMeans(x); s <- log(m) - colMeans(log(x))
  f <- (3 - s + sqrt((s - 3)^2 + 24 * s)) / (12 * s)
  for (i in 1:6) f <- f - (log(f) - digamma(f) - s) / (1 / f - trigamma(f))
  shape <- rep(f, each = n); rate <- rep(f / m, each = n); i <- 2 * seq_len(n) - 1
  low <- matrix(pgamma(x, shape, rate, log.p = TRUE), n); high <- matrix(pgamma(x, shape, rate, lower.tail = FALSE, log.p = TRUE), n)
  a2 <- -n - colMeans(i * (low + high[n:1, , drop = FALSE]))
  unname(c(quantile(a2, .95), quantile(distance(exp(low), n), .95)))
}

gof <- function(s) {
  x <- s$x; nd <- s$nd; d <- x[!nd]
  if (length(d) < 3) return(NULL)
  sets <- list("detected observations" = d, "Detects only" = d)
  if (any(nd)) {
    sets[["Normal ROS"]] <- ros(x, nd)
    if (all(d > 0)) {
      sets[["Gamma ROS"]] <- tryCatch(gros(x, nd), error = function(e) NULL)
      sets[["Log ROS"]] <- lros(x, nd)
    }
    sets[["DL/2"]] <- ifelse(nd, x / 2, x); sets[["DL"]] <- x
  }
  line <- function(name, q, y) if (sd(y) > 0) {
    f <- coef(lm(y ~ q))
    rbind(v(name, "slope", f[2]), v(name, "intercept", f[1]), v(name, "R", cor(q, y)))
  }
  blom <- function(n) qnorm(ppoints(n, 3 / 8))
  r <- NULL
  for (name in names(sets)) {
    y <- sort(sets[[name]]); n <- length(y)
    if (name != "Detects only") r <- rbind(r, gof_tests(y, sprintf("goodness of fit (%s)", name)))
    if (name == "detected observations") next
    r <- rbind(r, line(paste0(name, ", Normal"), blom(n), y))
    if (all(y > 0)) {
      r <- rbind(r, line(paste0(name, ", Lognormal"), blom(n), log(y)))
      if (!is.null(f <- gamma_fit(y)))
        r <- rbind(r, line(paste0(name, ", Gamma"), qgamma((1:n - 0.5) / n, f$k_star, scale = f$theta_star), y))
    }
  }
  if (any(nd)) { # the censored plot, ours and with ProUCL's positions
    o <- order(x, !nd); x <- x[o]; nd <- nd[o]; n <- length(x); y <- x[!nd]; f <- if (all(y > 0)) gamma_fit(y)
    blom <- ppoints(n, 3 / 8)
    for (own in c(TRUE, if (max(abs(positions(x, nd, FALSE) - blom)) > 1e-12) FALSE)) {
      name <- if (own) "Censored plot, " else "Censored plot, as ProUCL 5.2, "
      p <- (if (own) positions(x, nd, FALSE) else blom)[!nd]
      g <- (if (own) positions(x, nd, TRUE) else (1:n - 0.5) / n)[!nd]
      r <- rbind(r, line(paste0(name, "Normal"), qnorm(p), y))
      if (all(y > 0)) r <- rbind(r, line(paste0(name, "Lognormal"), qnorm(p), log(y)))
      if (!is.null(f)) r <- rbind(r, line(paste0(name, "Gamma"), qgamma(g, f$k_star, scale = f$theta_star), y))
    }
  }
  r
}

limits <- function(mean, sd, n, k) {
  factor <- c("percentile" = qnorm(.95), "UPL1" = qt(.95, n - 1) * sqrt(1 + 1 / n),
    "UTL95-95" = qt(.95, n - 1, qnorm(.95) * sqrt(n)) / sqrt(n),
    "USL" = { t2 <- qt(1 - .05 / n, n - 2)^2; (n - 1) / sqrt(n) * sqrt(t2 / (n - 2 + t2)) })
  mean + factor * sd
}
np <- function(x, names) {
  n <- length(x); reach <- pbinom(0:(n - 1), n, .95)
  r <- which.min(abs(reach - .95)) # TG 3.4.4.1: the confidence closest to the target
  o <- sort(x)
  rbind(all_of("value", percentile = quantile(x, .95, type = 7), UPL1 = quantile(x, .95, type = 6), UTL = o[r],
               USL = o[n]), v("UTL", "order", r),
        v("UTL", "achieved", tolIntNparConfLevel(n, .95, n.plus.one.minus.utl.rank = n + 1 - r, ti.type = "upper"))) |>
    transform(row = names[match(row, c("percentile", "UPL1", "UTL", "USL"))])
}
btv <- function(s, k) {
  x <- s$x; nd <- s$nd; d <- x[!nd]; n <- length(x)
  if (length(d) < 3 || sd(d) == 0) return(NULL)
  bonferroni <- predIntNormK(n, k = k, pi.type = "upper"); of_mean <- predIntNormK(n, n.mean = k, pi.type = "upper")
  chebyshev <- sqrt(1 / .05 - 1) * sqrt(1 + 1 / n)
  half <- function(m, sd) list(b = m + bonferroni * sd, m = m + of_mean * sd, c = m + chebyshev * sd)
  kn <- sprintf("UPL%d", k)
  scales <- list(lognormal = list(log, exp), "gamma WH" = list(function(v) v^(1 / 3), function(v) pmax(v, 0)^3),
                 "gamma HW" = list(function(v) v^(1 / 4), function(v) pmax(v, 0)^4))
  r <- gof_tests(d, "")
  f <- if (all(d > 0)) gamma_fit(d)
  if (!any(nd)) {
    l <- limits(mean(x), sd(x), n, k); h <- half(mean(x), sd(x))
    r <- rbind(r, v(c("normal", "UPL1 normal", "UTL95-95 normal", "USL normal"), "value", l),
      v(sprintf("%s normal (Bonferroni)", kn), "value", h$b), v(sprintf("%s mean of k, normal", kn), "value", h$m),
      v("UPL1 Chebyshev", "value", h$c), v("tolerance factor K", "value", limits(0, 1, n, k)[3]),
      v("d2max (for USL)", "value", limits(0, 1, n, k)[4]),
      np(x, c("95% nonparametric", "UPL1 nonparametric", "UTL nonparametric", "USL nonparametric (max)")))
    if (!is.null(f)) {
      r <- rbind(r, v("gamma", "value", qgamma(.95, f$k_star, scale = f$theta_star)))
      for (scale in names(scales)) {
        y <- scales[[scale]][[1]](x); l <- scales[[scale]][[2]](limits(mean(y), sd(y), n, k))
        r <- rbind(r, v(paste(c("UPL1", "UTL95-95", "USL"), scale), "value", l[2:4]),
                   if (scale == "lognormal") v("lognormal", "value", l[1]))
      }
    }
    return(r)
  }
  e <- km(x, nd); l <- limits(e[["mean"]], e[["sd"]], n, k); h <- half(e[["mean"]], e[["sd"]])
  r <- rbind(r, v(c("KM mean", "KM sd"), "value", e[c("mean", "sd")]),
    v(c("percentile normal-KM", "UPL1 normal-KM", "UTL95-95 normal-KM", "USL normal-KM"), "value", l),
    v(sprintf("%s normal-KM (Bonferroni)", kn), "value", h$b), v(sprintf("%s mean of k, normal-KM", kn), "value", h$m),
    v("UPL1 Chebyshev-KM", "value", h$c), v("d2max (for USL)", "value", limits(0, 1, n, k)[4]),
    np(x, c("95% percentile", "UPL1", "UTL", "USL (max)")))
  if (all(x > 0)) {
    k_hat <- (e[["mean"]] / e[["sd"]])^2; star <- (n - 3) * k_hat / n + 2 / (3 * n)
    r <- rbind(r, v("percentile gamma-KM (chi-square)", "value", qchisq(.95, 2 * star) * e[["mean"]] / star / 2))
    for (scale in names(scales)) {
      e <- km(scales[[scale]][[1]](x), nd); l <- scales[[scale]][[2]](limits(e[["mean"]], e[["sd"]], n, k))
      r <- rbind(r, v(sprintf("%s %s-KM", c("percentile", "UPL1", "UTL95-95", "USL"), scale), "value", l))
    }
  }
  r
}

ucls <- function(x, names) { # the t, percentile bootstrap and gamma limits that ROS data share
  n <- length(x); f <- if (all(x > 0)) gamma_fit(x)
  boot <- sort(colMeans(resamples(x)))
  r <- rbind(v("t", "UCL", t.test(x, alternative = "less")$conf.int[2]), v("percentile", "UCL", ranked(boot, .95)))
  if (!is.null(f)) {
    nu <- 2 * n * f$k_star
    r <- rbind(r, v("gamma approximate", "UCL", nu * mean(x) / qchisq(.05, nu)),
               v("gamma adjusted", "UCL", nu * mean(x) / qchisq(beta_level(n), nu)))
  }
  transform(r, row = names[row])[!is.na(names[r$row]), ]
}

ucl <- function(s) {
  x <- s$x; nd <- s$nd; d <- x[!nd]; n <- length(d)
  if (n < 3 || (!any(nd) && sd(d) == 0)) return(NULL)
  r <- NULL
  if (sd(d) > 0) {
    m <- mean(d); sdev <- sd(d); se <- sdev / sqrt(n); g <- skew(d); z <- qnorm(.95)
    r <- rbind(gof_tests(d, ""), all_of("value", "mean (detected)" = m, "sd (detected)" = sdev, "skewness k3-hat" = g))
    t <- t.test(d, alternative = "less")$conf.int[2]
    r <- rbind(r, all_of("UCL", "Student's t" = t, jackknife = t, "modified-t (Johnson)" = t + g * sdev / (6 * n),
      CLT = m + z * se, "adjusted CLT (Chen)" = m + (z + g * (1 + 2 * z^2) / (6 * sqrt(n))) * se,
      "Chebyshev (mean, sd)" = m + sqrt(19) * se, "90% Chebyshev (mean, sd)" = m + 3 * se,
      "97.5% Chebyshev (mean, sd)" = m + sqrt(39) * se, "99% Chebyshev (mean, sd)" = m + sqrt(99) * se))
    b <- resamples(d)
    bm <- colMeans(b); c <- sweep(b, 2, bm); bs <- sqrt(colSums(c^2) / (n - 1))
    bs[bs < 1e-9 * sdev] <- 0
    b3 <- ifelse(bs > 0, n * colSums(c^3) / ((n - 1) * (n - 2)) / bs^3, 0)
    pivot <- sort(ifelse(bs > 0, sqrt(n) * (bm - m) / bs, 0)); sorted <- sort(bm); w <- ifelse(bs > 0, (bm - m) / bs, 0)
    q <- sort(w + b3 * w^2 / 3 + b3^2 * w^3 / 27 + b3 / (6 * n))
    cuberoot <- function(v) sign(v) * abs(v)^(1 / 3)
    hall <- function(q) if (abs(g) < 1e-9) m - q * sdev else
      m - 3 / g * (cuberoot(1 + g * (q - g / (6 * n))) - 1) * sdev
    r <- rbind(r, bca("BCA bootstrap", sorted, m, (sum(d) - d) / (n - 1)), all_of("UCL",
      "standard bootstrap" = m + z * sd(bm), "percentile bootstrap" = ranked(sorted, .95),
      "bootstrap-t" = m - ranked(pivot, .05) * se, "Hall's bootstrap" = hall(ranked(q, .05))))
    if (all(d > 0) && !is.null(f <- gamma_fit(d))) {
      nu <- 2 * n * f$k_star; b <- beta_level(n)
      r <- rbind(r, all_of("value", "k-hat (MLE)" = f$k, "k-star (bias corrected)" = f$k_star,
        "theta-hat (MLE)" = f$theta, "theta-star (bias corrected)" = f$theta_star, "chi-square (0.05)" = qchisq(.05, nu),
        "adjusted significance beta (0.05)" = b, "adjusted chi-square (beta)" = qchisq(b, nu)),
        all_of("UCL", "gamma approximate" = nu * m / qchisq(.05, nu), "gamma adjusted" = nu * m / qchisq(b, nu)))
    }
    if (all(d > 0) && sd(log(d)) > 0) {
      l <- mean(log(d)); s <- sd(log(d)); nu <- n - 1
      g1 <- g_finney(nu, s^2 / 2); g2 <- g_finney(nu, s^2 * (nu - 1) / nu)
      mvue <- exp(l) * g1; mse <- exp(l) * sqrt(g1^2 - g2)
      r <- rbind(r, v("sd of ln(detected)", "value", s), all_of("UCL", "MVUE mean (lognormal)" = mvue,
        "MVUE sd (lognormal)" = exp(l) * sqrt(g_finney(nu, 2 * s^2) - g2), "MVUE SE (lognormal)" = mse,
        "90% Chebyshev (MVUE)" = mvue + 3 * mse, "95% Chebyshev (MVUE)" = mvue + sqrt(19) * mse,
        "97.5% Chebyshev (MVUE)" = mvue + sqrt(39) * mse, "99% Chebyshev (MVUE)" = mvue + sqrt(99) * mse))
      if (n >= 4) {
        u <- land_ucl(l, s, n, .95)
        r <- rbind(r, v("Land H factor (95%)", "value", (u - l - s^2 / 2) * sqrt(nu) / s),
                   v("95% Land H-UCL", "value", exp(u)))
      }
    }
  }
  if (any(nd) && n >= 2) r <- rbind(r, ucl_nd(x, nd))
  chosen <- match(c(suggestion(x, nd, r), NA, NA)[1:2], METHODS, 0)
  rbind(r, v(c("suggested", "or suggested"), "method", chosen))
}

# The UCL of the flowcharts of TG Appendix C, by its name on the sheet.
METHODS <- c("Student's t", "gamma adjusted", "gamma approximate", "95% Land H-UCL", "KM (t)", "KM BCA bootstrap",
  "KM bootstrap-t", "KM H-UCL", "KM gamma adjusted", "KM gamma approximate", "GROS gamma adjusted", "GROS gamma approximate")
suggestion <- function(x, nd, r) {
  d <- x[!nd]; n <- length(x); nds <- any(nd)
  # Normal at 1%, gamma at 5%, lognormal at 10%: one of the two tests is enough.
  normal <- function(x, level, column) sd(x) > 0 && (shapiro.test(x)$p.value >= level ||
    unname(ks.test(x, "pnorm", mean(x), sd(x))$statistic) < lilliefors_critical(length(x))[[column]])
  statistic <- function(row, column) r$value[r$row == row & r$column == column]
  gamma <- any(r$row == "Gamma A-D (SSI 2002)") && any(sapply(c("Gamma A-D (SSI 2002)", "Gamma K-S (SSI 2002)"),
    function(row) statistic(row, "statistic") < statistic(row, "critical / p")))
  f <- if (all(d > 0)) gamma_fit(d); s <- if (all(d > 0)) sd(log(d))
  t <- if (nds) "KM (t)" else "Student's t"
  chosen <- suppressWarnings(
    if (normal(d, .01, 3)) t                                                               # C-1
    else if (n < 10) NULL
    else if (gamma && !nds) { if (f$k < 0.5 || n < 50) "gamma adjusted" else "gamma approximate" } # C-2
    else if (gamma && f$k_star > 1) paste(c("KM", "GROS"), if (n < 50) "gamma adjusted" else "gamma approximate") # C-4
    else if (gamma && n < 15) c("KM bootstrap-t", "KM H-UCL")
    else if (gamma) paste("KM", if (n < 50) "gamma adjusted" else "gamma approximate")
    else if (is.null(s) || !normal(log(d), .10, 1)) t                                      # C-1, no distribution
    else if (!nds) { if (n > 1001) NULL else if (n >= 28 || s < 1.5) "95% Land H-UCL" else t } # C-3
    else if (n >= 75) "KM H-UCL"                                                           # C-5
    else if (s < 1.5) c("KM (t)", "KM BCA bootstrap"))
  Filter(function(row) any(r$value[r$row == row & r$column %in% c("UCL", "value")] > 0 | row == t, na.rm = TRUE), chosen)
}

# Kaplan-Meier mean and standard error of many resamples at once.
km_boot <- function(x, nd) {
  n <- length(x); values <- sort(unique(x)); m <- length(values)
  draw <- draws(n) # a resample of nondetects alone has no estimate: the next one takes its place
  draw <- draw[, which(colSums(!matrix(nd[draw], n)) > 0)[seq_len(RUNS)]]
  at <- (rep(seq_len(RUNS), each = n) - 1) * m + match(x, values)[draw]
  D <- matrix(tabulate(at[!nd[draw]], m * RUNS), m); A <- matrix(tabulate(at, m * RUNS), m)
  R <- apply(A, 2, cumsum); step <- ifelse(R > 0, (R - D) / R, 1)
  F <- matrix(1, m, RUNS)
  if (m > 1) for (j in (m - 1):1) F[j, ] <- F[j + 1, ] * step[j + 1, ]
  F[R == 0] <- 0
  mean <- colSums(values * (F - rbind(0, F[-m, , drop = FALSE])))
  area <- rbind(0, apply(diff(values) * F[-m, , drop = FALSE], 2, cumsum))
  terms <- ifelse(D > 0 & R > D, area^2 * D / (R * (R - D)), 0); k <- colSums(D)
  list(mean = mean, se = ifelse(k > 1, sqrt(k / pmax(k - 1, 1) * colSums(terms)), 0))
}
ucl_nd <- function(x, nd) {
  n <- length(x); e <- km(x, nd); m <- e[["mean"]]; se <- e[["se"]]
  b <- km_boot(x, nd); means <- sort(b$mean); pivot <- sort(ifelse(b$se > 1e-9 * se, (b$mean - m) / b$se, 0))
  jack <- vapply(seq_len(n), function(i) km(x[-i], nd[-i])[["mean"]], 0)
  k <- (m / e[["sd"]])^2; star <- (n - 3) * k / n + 2 / (3 * n); nu <- 2 * n * star
  r <- rbind(all_of("UCL", "KM (t)" = m + qt(.95, n - 1) * se, "KM (z)" = m + qnorm(.95) * se,
    "KM (Chebyshev)" = m + sqrt(19) * se, "90% KM (Chebyshev)" = m + 3 * se,
    "97.5% KM (Chebyshev)" = m + sqrt(39) * se, "99% KM (Chebyshev)" = m + sqrt(99) * se, "k-hat (KM)" = k, "KM gamma approximate" = nu * m / qchisq(.05, nu),
    "KM gamma adjusted" = nu * m / qchisq(beta_level(n), nu), "KM percentile bootstrap" = ranked(means, .95),
    "KM bootstrap-t" = m - ranked(pivot, .05) * se), bca("KM BCA bootstrap", means, m, jack))
  if (all(x > 0)) {
    l <- km(log(x), nd)
    r <- rbind(r, v("KM H-UCL", "UCL", exp(land_ucl(l[["mean"]], l[["sd"]], n, .95))),
      ucls(lros(x, nd), c(t = "LROS (t)", percentile = "LROS percentile bootstrap")),
      tryCatch(ucls(gros(x, nd), c(t = "GROS (t)", "gamma approximate" = "GROS gamma approximate",
                                   "gamma adjusted" = "GROS gamma adjusted")), error = function(e) NULL))
  }
  r
}

estimates <- function(s) {
  x <- s$x; nd <- s$nd; e <- if (any(!nd)) km(x, nd) else rep(NA, 3)
  r <- all_of("value", n = length(x), nd = sum(nd), nd_pct = 100 * mean(nd), det_mean = mean(x[!nd]),
    det_sd = sd(x[!nd]), dl2_mean = mean(ifelse(nd, x / 2, x)), km_mean = e[[1]], km_sd = e[[2]], km_se = e[[3]])
  if (any(nd) && sum(!nd) > 1 && all(x > 0)) {
    a <- lros(x, nd); b <- tryCatch(gros(x, nd), error = function(e) NA)
    r <- rbind(r, all_of("value", lros_mean = mean(a), lros_sd = sd(a), gros_mean = mean(b), gros_sd = sd(b)))
  }
  r
}

outlier <- function(s, half) {
  x <- if (half) ifelse(s$nd, s$x / 2, s$x) else s$x[!s$nd]
  n <- length(x); r <- NULL
  if (n >= 25 && min(x) == max(x)) { # rosnerTest refuses them; its critical values depend on n alone
    m <- n - 0:2; critical <- function(alpha) { p <- qt(1 - alpha / 2 / m, m - 2); (m - 1) * p / sqrt((m - 2 + p^2) * m) }
    r <- rbind(v(1:3, "mean", x[1:3]), v(1:3, "sd", 0), v(1:3, "potential outlier", x[1:3]), v(1:3, "R", 0),
      v(1:3, "crit 5%", critical(.05)), v(1:3, "crit 1%", critical(.01)), v(1:3, "remaining", m))
  } else if (n >= 25) {
    k <- min(3, n - 2); a <- rosnerTest(x, k, .05, FALSE)$all.stats; b <- rosnerTest(x, k, .01, FALSE)$all.stats
    for (column in list(c("mean", "Mean.i"), c("sd", "SD.i"), c("potential outlier", "Value"), c("R", "R.i+1"),
                        c("crit 5%", "lambda.i+1")))
      r <- rbind(r, v(1:k, column[1], a[[column[2]]]))
    r <- rbind(r, v(1:k, "crit 1%", b[["lambda.i+1"]]), v(1:k, "remaining", n - 0:(k - 1)))
  }
  if (n >= 3 && n <= 25 && min(x) < max(x)) {
    o <- sort(x); j <- if (n <= 10) 1 else 2; i <- if (n <= 7) 0 else if (n <= 13) 1 else 2
    ratio <- function(o) if (o[1 + j] == o[1]) 0 else (o[1 + j] - o[1]) / (o[n - i] - o[1])
    r <- rbind(r, v(c("low", "high"), "observation", range(x)), v("low", "statistic", ratio(o)),
      v("high", "statistic", ratio(rev(-o))), v(c("low", "high"), "critical (10/5/1%)", dixon_critical[as.character(n)]))
  }
  r
}

# ---- tests ---------------------------------------------------------------------------------------

forms <- c(Greater = "greater", Less = "less", TwoSided = "two.sided")
tails <- function(side, less, greater) switch(side, greater = greater, less = less, min(1, 2 * min(less, greater)))
z_p <- function(side, z) tails(side, pnorm(z), pnorm(-z))
towards <- function(side, d) switch(side, greater = d - 0.5, less = d + 0.5, sign(d) * max(0, abs(d) - 0.5))
test <- function(row, side, statistic, p, extra = NULL) rbind(v(row, "statistic", statistic),
  v(row, if (side == "two.sided") "p (two-sided)" else "p (one-sided)", p), extra)

one_sample <- function(s, cs, p0, side) {
  x <- s$x; nd <- s$nd; r <- NULL
  if (sd(x[!nd]) > 0) { t <- t.test(x[!nd], mu = cs, alternative = side); r <- test("Student's t", side, t$statistic, t$p.value) }
  above <- sum(x > cs & !nd); below <- sum(x < cs)
  binomial <- function(k, n, p) tails(side, pbinom(k, n, p), pbinom(k - 1, n, p, FALSE))
  r <- rbind(r, test("sign (exact binomial)", side, if (side == "less") below else above, binomial(above, above + below, .5)))
  d <- signif(ifelse(nd, x / 2, x) - cs, 12); d <- d[abs(d) > 1e-12 * max(abs(x), cs)]
  k <- rank(signif(abs(d), 11)); t <- sum(k[d > 0]); n <- length(d)
  p <- 1; for (i in 2 * k) p <- (c(p, rep(0, i)) + c(rep(0, i), p)) / 2 # exact, with ties
  at <- 2 * t + 1
  r <- rbind(r, test("Wilcoxon signed-rank", side, t, tails(side, sum(p[1:at]), sum(p[at:length(p)]))))
  ties <- table(k); z <- towards(side, t - n * (n + 1) / 4) / sqrt(n * (n + 1) * (2 * n + 1) / 24 - sum(ties^3 - ties) / 48)
  r <- rbind(r, test("  normal approximation (z)", side, z, z_p(side, z)))
  if (!is.na(p0) && !any(nd & x > cs)) {
    n <- length(x); a <- sum(x > cs)
    approximate <- suppressWarnings(prop.test(a, n, p0, side)) # its correction goes towards the expected count
    z <- unname(sign(a - n * p0) * sqrt(approximate$statistic))
    r <- rbind(r, test("proportion (exact binomial)", side, a, binomial(a, n, p0)),
               if (min(n * p0, n - n * p0) >= 5) test("  normal approximation (z) #2", side, z, approximate$p.value))
  }
  r
}

censored_values <- function(x, nd) if (any(nd)) ifelse(nd | x < max(x[nd]), -Inf, x) else x
two_sample <- function(a, b, side, shift) {
  x <- a$x[!a$nd]; y <- b$x[!b$nd]; r <- NULL
  if (sd(x) + sd(y) > 0) for (equal in c(TRUE, FALSE)) {
    t <- t.test(x, y, alternative = side, mu = shift, var.equal = equal)
    name <- if (equal) "Student's t (pooled)" else "Satterthwaite t"
    r <- rbind(r, test(name, side, t$statistic, t$p.value, v(name, "df", t$parameter)))
  }
  if (sd(x) > 0 && sd(y) > 0) {
    f <- if (var(x) >= var(y)) var.test(x, y) else var.test(y, x)
    r <- rbind(r, v("F test (variances)", "statistic", f$statistic),
               v("F test (variances)", if (side == "two.sided") "p (two-sided)" else "p (one-sided)", f$p.value))
  }
  if (shift != 0) return(r)
  x <- c(a$x, b$x); nd <- c(a$nd, b$nd); first <- seq_along(a$x); n1 <- length(a$x); n2 <- length(b$x)
  k <- rank(censored_values(x, nd)); ties <- table(k); n <- n1 + n2
  u <- sum(k[first]) - n1 * (n1 + 1) / 2
  z <- towards(side, u - n1 * n2 / 2) / sqrt(n1 * n2 / 12 * (n + 1 - sum(ties^3 - ties) / (n * (n - 1))))
  r <- rbind(r, test("Wilcoxon-Mann-Whitney", side, z, wilcox.test(k[first], k[-first], alternative = side, exact = FALSE)$p.value))
  if (any(nd)) {
    lower <- outer(seq_len(n), seq_len(n), function(i, j) !nd[j] & (x[i] < x[j] | (nd[i] & x[i] == x[j])))
    score <- colSums(lower) - rowSums(lower)
    z <- sum(score[first]) / sqrt(n1 * n2 * sum(score^2) / (n * (n - 1)))
    r <- rbind(r, test("Gehan (with NDs)", side, z, z_p(side, z)))
    tw <- twoSampleLinearRankTestCensored(a$x, a$nd, b$x, b$nd, test = "tarone-ware", variance = "hypergeometric")
    z <- unname(tw$statistic["z"]); z <- abs(z) * sign(tw_sign(a, b))
    r <- rbind(r, test("Tarone-Ware (with NDs)", side, z, z_p(side, z)))
  }
  r
}
# The sign of the packaged statistic depends on its version: taken from its numerator.
tw_sign <- function(a, b) {
  x <- c(a$x, b$x); nd <- c(a$nd, b$nd); g <- rep(1:2, c(nrow(a), nrow(b)))
  sum(vapply(unique(x[!nd]), function(z) {
    risk <- x <= z; e <- x == z & !nd
    sqrt(sum(risk)) * (sum(e & g == 1) - sum(e) * sum(risk & g == 1) / sum(risk))
  }, 0))
}

anova_rows <- function(groups) {
  d <- do.call(rbind, lapply(names(groups), function(g) cbind(groups[[g]], g = g)))
  k <- d[!d$nd, ]; r <- NULL
  for (g in names(groups)) {
    s <- groups[[g]]
    r <- rbind(r, all_of("n", x = nrow(s)), all_of("ND", x = sum(s$nd)), all_of("mean", x = mean(s$x[!s$nd])),
               all_of("sd", x = sd(s$x[!s$nd]))) |> transform(row = ifelse(row == "x", g, row))
  }
  t <- anova(lm(x ~ factor(g), k))
  for (i in 1:2) {
    row <- c("between groups", "within groups")[i]
    r <- rbind(r, v(row, "SS", t[["Sum Sq"]][i]), v(row, "df", t$Df[i]), v(row, "MS", t[["Mean Sq"]][i]))
  }
  h <- kruskal.test(rank(censored_values(d$x, d$nd)), factor(d$g))
  rbind(r, v("between groups", "F", t[["F value"]][1]), v("between groups", "p (upper tail)", t[["Pr(>F)"]][1]),
        v("H (tie corrected)", "value", h$statistic), v("H (tie corrected)", "df", h$parameter),
        v("H (tie corrected)", "p (upper tail)", h$p.value))
}

trend <- function(s, dates, unit) {
  x <- s$x; t <- s$t; n <- length(x); per <- if (dates) 365.25 else 1
  if (n < 4) return(NULL)
  mk <- function(t, x) {
    s <- sum(sign(outer(x, x, "-")) * sign(outer(t, t, "-"))) / 2; n <- length(x)
    a <- table(x); b <- table(t); f <- function(k) sum(k * (k - 1) * (2 * k + 5))
    var <- (n * (n - 1) * (2 * n + 5) - f(a) - f(b)) / 18 + # Kendall (1970), ties in both
      sum(a * (a - 1) * (a - 2)) * sum(b * (b - 1) * (b - 2)) / (9 * n * (n - 1) * (n - 2)) +
      sum(a * (a - 1)) * sum(b * (b - 1)) / (2 * n * (n - 1))
    list(s = s, sd = sqrt(var), exact = !anyDuplicated(x) && !anyDuplicated(t))
  }
  m <- mk(t, x); z <- if (m$s == 0) 0 else (m$s - sign(m$s)) / m$sd
  r <- all_of("value", S = m$s, "sd of S" = m$sd, "z (continuity corrected)" = z,
              "p (one-sided, normal approximation)" = pnorm(-abs(z)))
  if (m$exact && n < 23) r <- rbind(r, v("p (one-sided, exact)", "value", cor.test(t, x, method = "kendall",
    exact = TRUE, alternative = if (m$s >= 0) "greater" else "less")$p.value))
  y <- tapply(x, t, mean); u <- as.numeric(sort(unique(t))); y <- as.numeric(y[order(as.numeric(names(y)))])
  slopes <- sort((outer(y, y, "-") / outer(u, u, "-"))[lower.tri(diag(length(u)))])
  if (length(u) >= 3) {
    e <- mk(u, y); k <- length(slopes); b <- median(slopes)
    at <- function(rank) approx(seq_len(k), slopes, min(max(rank, 1), k))$y * per
    r <- rbind(r, all_of("value", times = length(u), "replicates averaged" = n - length(u), slopes = k,
      "Mann-Kendall S of the averaged values" = e$s,
      "one-sided 95% lower limit of the slope" = at((k - qnorm(.95) * e$sd) / 2),
      "95% LCL of the slope" = at((k - qnorm(.975) * e$sd) / 2),
      "95% UCL of the slope" = at((k + qnorm(.975) * e$sd) / 2 + 1)),
      v(sprintf("slope per %s (median of the slopes)", unit), "value", b * per),
      if (!dates) v("intercept", "value", median(y) - b * median(u)))
  }
  f <- lm(x ~ t); c <- summary(f)$coefficients; a <- anova(f); q <- summary(f)
  slope <- sprintf("slope per %s", unit)
  for (i in if (dates) 2 else 1:2) r <- rbind(r, v(c("intercept", slope)[i], c("estimate", "standard error", "t", "p (two-sided)"),
                                 c[i, ] * c(if (i == 2) per else 1, if (i == 2) per else 1, 1, 1)))
  w <- if (sd(resid(f)) > 1e-12 * sd(x)) shapiro.test(resid(f))
  rbind(r, v(c("regression", "error", "total"), "sum of squares", c(a[["Sum Sq"]], sum(a[["Sum Sq"]]))),
    v(c("regression", "error", "total"), "df", c(a$Df, sum(a$Df))),
    v(c("regression", "error"), "mean square", a[["Mean Sq"]]), v("regression", "F", a[["F value"]][1]),
    all_of("value", "R-squared" = q$r.squared, "adjusted R-squared" = q$adj.r.squared,
           "scale (square root of the mean squared error)" = q$sigma),
    if (!is.null(w)) all_of("value", "Shapiro-Wilk W of the residuals" = w$statistic, "Shapiro-Wilk p of the residuals" = w$p.value))
}

# ---- sample sizes, from the options written by the export ----------------------------------------

size <- function(options) {
  get <- function(name) sub(sprintf(".*\\b%s: ([^,} ]+).*", name), "\\1", options)
  num <- function(name) as.numeric(get(name))
  up <- function(v) ceiling(v - 1e-9)
  key <- function(...) all_of("value", ..., section = "key results")
  if (startsWith(options, "Mean")) {
    f <- function(sd) { z <- qnorm((1 + num("confidence")) / 2); up((z * sd / num("margin"))^2 + z^2 / 2) }
    return(rbind(key("Samples needed" = f(num("sd"))), v(paste(num("sd") * c(.5, .75, 1, 1.25, 1.5, 2)), "Samples needed",
      f(num("sd") * c(.5, .75, 1, 1.25, 1.5, 2)))))
  }
  if (startsWith(options, "Lot")) {
    exact <- function(c) { n <- c + 1; while (pbinom(c, n, num("share")) > 1 - num("confidence")) n <- n + 1; n }
    chi <- function(c) up(c / 2 + qchisq(num("confidence"), 2 * c + 2) / 4 * (2 - num("share")) / num("share"))
    c <- num("allowed")
    return(rbind(key("Items to check" = exact(c), "Chi-square approximation" = chi(c)),
      v(c(0:3, 5), "Items to check", sapply(c(0:3, 5), exact)), v(c(0:3, 5), "Chi-square approximation", sapply(c(0:3, 5), chi))))
  }
  kind <- get("test"); side <- get("alternative"); a <- num("alpha"); b <- num("beta"); delta <- num("delta"); p0 <- num("p0")
  formula <- function(side, sd) {
    za <- qnorm(1 - if (side == "TwoSided") a / 2 else a); zb <- qnorm(1 - b); t <- ((za + zb) * sd / delta)^2
    prop <- function(p1) ((za * sqrt(p0 * (1 - p0)) + zb * sqrt(p1 * (1 - p1))) / delta)^2
    up(switch(kind, T = t + za^2 / 2, TwoSampleT = 2 * t + za^2 / 4, SignedRank = 1.16 * (t + za^2 / 2),
      Wmw = 1.16 * (2 * t + za^2 / 4), Sign = ((za + zb) / (2 * (pnorm(delta / sd) - .5)))^2,
      Proportion = switch(side, Greater = prop(p0 + delta), Less = prop(p0 - delta), max(prop(p0 + delta), prop(p0 - delta)))))
  }
  noether <- function(side) up((qnorm(1 - if (side == "TwoSided") a / 2 else a) + qnorm(1 - b))^2 /
    (3 * (pnorm(delta / (sqrt(2) * num("sd"))) - .5)^2))
  # The chance of the exact test at the formula's size; for the rank tests, of the t test with 16% fewer.
  chance <- function(n) {
    two <- side == "TwoSided"; one <- if (two) a / 2 else a; sd <- num("sd")
    if (kind %in% c("Sign", "Proportion")) {
      p <- if (kind == "Sign") .5 else p0
      ends <- if (kind == "Sign") pnorm(delta / sd) else c(if (side != "Less") p0 + delta, if (side != "Greater") p0 - delta)
      reject <- (if (side != "Less" || kind == "Sign") pbinom(0:n - 1, n, p, FALSE) <= one else FALSE) |
        (if (two || (side == "Less" && kind != "Sign")) pbinom(0:n, n, p) <= one else FALSE)
      return(100 * min(sapply(ends[ends >= 0 & ends <= 1], function(q) sum(dbinom(0:n, n, q)[reject]))))
    }
    pair <- kind %in% c("TwoSampleT", "Wmw"); df <- if (pair) 2 * n - 2 else n - 1; t <- qt(1 - one, df)
    away <- delta / sd * sqrt(n / (if (pair) 2 else 1) / (if (kind %in% c("SignedRank", "Wmw")) 1.16 else 1))
    100 * (pt(t, df, away, FALSE) + if (two) pt(-t, df, away) else 0)
  }
  # The number of samples from which the power of the exact test never falls below 1 - beta.
  exact <- function(side) {
    one <- if (side == "TwoSided") a / 2 else a
    power <- switch(kind,
      T = function(n) power.t.test(n, delta, num("sd"), one, type = "one.sample", alternative = "one.sided")$power,
      TwoSampleT = function(n) power.t.test(n, delta, num("sd"), one, alternative = "one.sided")$power,
      Sign = , Proportion = {
        p <- if (kind == "Sign") .5 else p0; q <- if (kind == "Sign") pnorm(delta / num("sd")) else NA
        up_power <- function(n, p, q) pbinom(qbinom(one, n, p, FALSE), n, q, FALSE)
        if (kind == "Sign") function(n) up_power(n, p, q)
        else function(n) min(if (side != "Less") up_power(n, p, p + delta), if (side != "Greater") up_power(n, 1 - p, 1 - p + delta))
      }, return(NULL))
    enough <- vapply(2:3000, power, 0) >= 1 - b
    max(which(!enough)) + 2
  }
  each <- if (kind %in% c("TwoSampleT", "Wmw")) "Samples needed, each" else "Samples needed"
  sd <- num("sd"); r <- key("Samples needed" = formula(side, sd), "With the exact test" = exact(side), "Chance to notice it" = chance(formula(side, sd)))
  if (kind == "Proportion") {
    rows <- c(Greater = "Is the share above P0?", Less = "Is the share below P0?", TwoSided = "Is the share different from P0?")
  } else {
    rows <- c(Greater = "One-sided (Form 1 or 2)", TwoSided = "Two-sided"); f <- c(.5, .75, 1, 1.25, 1.5, 2)
    r <- rbind(r, v(paste(sd * f), each, sapply(sd * f, function(s) formula(side, s))))
  }
  for (s in names(rows)) r <- rbind(r, v(rows[[s]], each, formula(s, sd)), v(rows[[s]], "With the exact test", exact(s)),
    if (kind == "Wmw") v(rows[[s]], "MARSSIM (Noether), in all", noether(s)))
  r
}

# ---- run -----------------------------------------------------------------------------------------

run <- function(case) {
  f <- c(strsplit(case, "\t")[[1]], rep("", 8)); f[is.na(f)] <- ""
  kind <- f[1]; file <- f[2]; table <- read_file(arguments[2], file)
  set.seed(1)
  out <- list()
  # `key`: the counts among the key results, which are not in the tables.
  add <- function(module, id, options, rows, key = NULL) if (!is.null(rows) && nrow(rows)) {
    if (!is.null(key)) rows <- rbind(rows, v(names(key), "value", key, section = "key results"))
    out[[length(out) + 1]] <<- cbind(module, file, case = id, options, rows)
  }
  id <- function(value, group, flag) paste0(value, "|", group, if (nzchar(flag)) "|ND")
  sides <- function(work) for (side in names(forms)) work(sprintf("%s S=0", side), forms[[side]], 0)
  if (kind == "series") {
    all <- series(table, f[3], f[4], f[5])
    for (j in seq_along(all)) {
      s <- all[[j]]; g <- names(all)[j]; i <- id(f[3], g, f[4]); n <- c(Values = nrow(s)); d <- sum(!s$nd)
      add("stats", i, "raw", stats(s, FALSE), n); add("stats", i, "log", stats(s, TRUE), n); add("gof", i, "", gof(s), n)
      add("ucl", i, "", ucl(s), n); for (k in c(1, 5)) add("btv", i, paste0("k=", k), btv(s, k), n)
      add("outlier", i, "detects", outlier(s, FALSE), c("Values tested" = d))
      add("outlier", i, "DL/2", outlier(s, TRUE), c("Values tested" = nrow(s)))
      add("ndstats", i, "", estimates(s))
    }
  } else if (kind == "one") {
    all <- series(table, f[3], f[4], f[5]); cs <- as.numeric(f[6]); at <- sprintf(" cs=%s p0=%s", f[6], f[7])
    for (j in seq_along(all)) {
      g <- names(all)[j]; s <- all[[j]]; n <- c(nrow(s), mean(s$x[!s$nd])); names(n) <- c("Values", if (any(s$nd)) "Mean of the detects" else "Mean")
      sides(function(name, side, shift) add("test1", id(f[3], g, f[4]), paste0(name, at), one_sample(all[[j]], cs, as.numeric(f[7]), side), n))
      add("test1", id(f[3], g, f[4]), paste0("Less S=", f[8], at), one_sample(all[[j]], cs + as.numeric(f[8]), NA, "less"), n)
    }
  } else if (kind %in% c("two", "groups")) {
    if (kind == "two") { a <- series(table, f[3], f[4])[[1]]; b <- series(table, f[5], f[6])[[1]]; names <- c(id(f[3], "", ""), id(f[5], "", "")); shift <- f[7] }
    else { all <- series(table, f[3], f[4], f[5]); a <- all[[f[6]]]; b <- all[[f[7]]]; names <- c(id(f[3], f[6], ""), id(f[3], f[7], "")); shift <- f[8] }
    at <- paste(names, collapse = " vs "); n <- c("Sample 1" = nrow(a), "Sample 2" = nrow(b))
    sides(function(name, side, shift) add("test2", at, name, two_sample(a, b, side, 0), n))
    add("test2", at, paste0("Less S=", shift), two_sample(a, b, "less", as.numeric(shift)), n)
  } else if (kind == "anova") add("anova", paste0(f[3], if (nzchar(f[4])) "|ND"), f[5], anova_rows(groups <- series(table, f[3], f[4], f[5])), c(Groups = length(groups)))
  else if (kind == "trend") {
    all <- series(table, f[3], "", f[5], f[6]); dates <- nzchar(f[6]) && all(is.na(number(table[[f[6]]])))
    unit <- if (dates) "year" else if (nzchar(f[6])) "unit of time" else "event"
    for (j in seq_along(all)) add("trend", id(f[3], names(all)[j], ""), f[6], trend(all[[j]], dates, unit), c(Values = nrow(all[[j]])))
  }
  do.call(rbind, out)
}

# Critical values of Dixon's ratios, simulated: OpenUCL integrates them.
dixon_simulated <- function(n) {
  set.seed(n); o <- sort_columns(matrix(rnorm(n * 2e5), n))
  j <- if (n <= 10) 1 else 2; i <- if (n <= 7) 0 else if (n <= 13) 1 else 2
  r <- c((o[1 + j, ] - o[1, ]) / (o[n - i, ] - o[1, ]), (o[n, ] - o[n - j, ]) / (o[n, ] - o[1 + i, ]))
  unname(quantile(r, .95))
}

results <- read.delim(arguments[1], quote = "", colClasses = "character", encoding = "UTF-8", na.strings = character())
cases <- readLines(file.path(here, "cases.tsv"), encoding = "UTF-8")
cluster <- makeCluster(max(1, min(detectCores() - 4, 20)))
arguments_lib <- .libPaths()
clusterExport(cluster, c("arguments_lib", "sort_columns"))
invisible(clusterEvalQ(cluster, { .libPaths(arguments_lib)
  suppressPackageStartupMessages({ library(EnvStats); library(NADA); library(survival) }) }))
sizes <- 3:25
dixon_critical <- setNames(parSapply(cluster, sizes, dixon_simulated), sizes)
clusterExport(cluster, setdiff(ls(), c("cluster", "results")))
expected <- parLapplyLB(cluster, cases, chunk.size = 1, fun = function(case) tryCatch(run(case), error = function(e)
  data.frame(module = "FAILED", file = case, case = conditionMessage(e), options = "", section = "", row = "", column = "", value = NA)))
plans <- unique(results[results$module == "size", c("case", "options")])
planned <- parLapplyLB(cluster, seq_len(nrow(plans)), function(i, plans) cbind(module = "size", file = "-", case = plans$case[i],
  options = plans$options[i], size(plans$options[i])), plans = plans)
stopCluster(cluster)
expected <- do.call(rbind, c(expected, planned))
failed <- expected[expected$module == "FAILED", ]
if (nrow(failed)) { print(failed[, 2:3]); stop("some cases failed in R") }

# ---- comparison ----------------------------------------------------------------------------------

order_row <- grepl("\\(order r = \\d+\\)", results$row)
extra <- results[order_row & results$column == "value", ]
extra <- transform(extra, text = sub(".*order r = (\\d+).*", "\\1", row), column = "order")
achieved <- transform(results[order_row & results$column == "reference", ], text = sub("achieved CC = ([0-9.E+-]+).*", "\\1", text), column = "achieved")
# The suggested methods as their place in METHODS, and the value beside each as one more number of its row.
advice <- results[results$section == "recommendation" & results$column == "rationale", ]
labels <- c("Student's t", "adjusted gamma", "approximate gamma", "H-UCL", "KM (t)", "KM BCA bootstrap", "KM bootstrap-t",
  "KM H-UCL", "KM adjusted gamma", "KM approximate gamma", "GROS adjusted gamma", "GROS approximate gamma")
advice$chosen <- match(sub("^or ", "", sub(" UCL = .*", "", advice$row)), labels, 0)
advice$text <- sub(".* = ", "", advice$row)
advice$row <- ifelse(startsWith(advice$row, "or "), "or suggested", "suggested"); advice$column <- "method"
beside <- transform(advice[advice$chosen > 0, ], section = "ucl", row = METHODS[chosen], column = ifelse(chosen == 4, "value", "UCL"))
second <- transform(advice[advice$row == "suggested", ], row = "or suggested", chosen = 0)
at <- function(d) paste(d$file, d$case, d$row, sep = "\t")
advice <- rbind(advice, second[!at(second) %in% at(advice), ])
advice$text <- as.character(advice$chosen)
results <- rbind(results, extra, achieved, advice[names(results)], beside[names(results)])
results$name <- sub(" \\(order r = \\d+\\)", "", sub(", n = \\d+\\)", ")", results$row))
counts <- c("Values", "Values tested", "Mean", "Mean of the detects", "Sample 1", "Sample 2", "Groups")
results$place <- ifelse(results$section == "key results" & (results$module == "size" | (results$row %in% counts & results$column == "value")), "key results",
                 ifelse(results$module == "gof" & startsWith(results$section, "goodness of fit ("), results$section, ""))
text <- sub("^(W|D|A2|p) = |^\u2248 ", "", sub(" ?\\(two-sided\\)$|%$", "", results$text))
text <- sub("^10% .*\\| 5% ([0-9.E+-]+) \\|.*", "\\1", sub("^(\\d+) \\+ \\d+$", "\\1", text))
results$bound <- text == "<1e-4"
results$number <- suppressWarnings(as.numeric(ifelse(results$bound, "1e-4", text)))
key <- function(d, place, row) paste(d$module, d$file, d$case, d$options, place, row, d$column, sep = "\t")
wanted <- key(expected, expected$section, expected$row)
if (anyDuplicated(wanted)) stop("two expected values for ", wanted[anyDuplicated(wanted)])
i <- match(key(results, results$place, results$name), wanted)
# The other key results repeat numbers of the tables below them.
skip <- results$section == "key results" & is.na(i)
sheet <- function(d) paste(d$module, d$file, d$case, d$options, d$number)
repeated <- skip & results$column == "value" & !is.na(results$number)
strangers <- results[repeated & !sheet(results) %in% sheet(results[!skip, ]), ]
results <- cbind(results, value = expected$value[i])
r <- results[!is.na(i), ]
r$difference <- with(r, ifelse(bound, 0, ifelse(number == value, 0, abs(number - value) / pmax(abs(value), 1e-12))))
tiny <- with(r, abs(number) < 1e-9 & abs(value) < 1e-9)
r$difference[tiny %in% TRUE] <- 0
r$difference[is.na(r$number) & is.na(r$value)] <- 0 # not defined in both
simulated <- r$column == "critical (10/5/1%)" | (r$column == "critical / p" & !grepl("Shapiro", r$row))
rounded <- r$row %in% c("% nondetects", "nd_pct", "Chance to notice it")
r$kind <- ifelse(simulated, "simulated", ifelse(rounded, "rounded", ifelse(grepl("bootstrap", r$row), "same resamples", "exact")))
r$ok <- with(r, ifelse(bound, value < 1.0001e-4, difference < c(simulated = 0.04, rounded = 7e-4, exact = 1e-9, "same resamples" = 1e-9)[kind])) %in% TRUE
dir.create(arguments[3], showWarnings = FALSE, recursive = TRUE)
write <- function(d, name) write.table(d, file.path(arguments[3], name), sep = "\t", quote = FALSE, row.names = FALSE, fileEncoding = "UTF-8")
columns <- c("module", "file", "case", "options", "section", "row", "column", "text", "value", "kind", "difference", "ok")
write(r[, columns], "compared.tsv"); write(r[!r$ok, columns], "different.tsv")
rest <- results[is.na(i) & !is.na(results$number) & !skip & !(results$column %in% c("order", "achieved")), ]
write(rest[, c("module", "file", "case", "options", "section", "row", "column", "text")], "unchecked.tsv")
missing <- expected[!(wanted %in% key(results, results$place, results$name)) & !is.na(expected$value), ]
write(missing, "missing.tsv")
cat(nrow(r), "numbers compared,", sum(!r$ok), "different,", nrow(rest), "numbers of the sheets not checked,", nrow(missing),
    "expected by R and not on the sheets\n")
print(table(r$module, ifelse(r$ok, paste(r$kind, "ok"), "DIFFERENT")))
cat(sum(repeated), "key results,", nrow(strangers), "not in the tables of their sheet\n")
if (nrow(strangers)) print(unique(strangers[, c("module", "row")]), row.names = FALSE)

# The random choices themselves: every value as likely as the others, and also after any other.
even <- function(counts) pchisq(sum((counts - mean(counts))^2) / mean(counts), length(counts) - 1, lower.tail = FALSE)
chances <- vapply(sort(as.integer(sub("\\.bin$", "", list.files(sub("\\.tsv$", ".draws", arguments[1]))))), function(n) {
  i <- draws(n); cells <- tabulate(i, n); pairs <- if (n <= 100) tabulate((i[-length(i)] - 1) * n + i[-1], n^2)
  c(even(cells), if (length(pairs)) even(pairs) else NA)
}, c(0, 0))
cat(sprintf("%d sizes of resamples: smallest p of the chi-square tests on the draws %.3f, %d tests\n", ncol(chances),
            min(chances, na.rm = TRUE), sum(!is.na(chances))))

# The matrix of docs/validation.md: numbers compared and largest difference of the exact ones.
modules <- setdiff(unique(r$module), "size")
cell <- function(d) {
  if (!nrow(d)) return("")
  exact <- d$difference[d$ok & d$kind == "exact"]
  largest <- if (length(exact) && max(exact) > 0) sprintf("%.0e", max(exact)) else "0"
  paste0(format(nrow(d), big.mark = " "), "<br>", largest, if (any(!d$ok)) paste0("<br>**", sum(!d$ok), " differ**"))
}
files <- sort(setdiff(unique(r$file), "-"))
matrix_rows <- vapply(files, function(f) paste0("| ", f, " | ", paste(vapply(modules, function(m)
  cell(r[r$file == f & r$module == m, ]), ""), collapse = " | "), " |"), "")
writeLines(c(paste0("| File | ", paste(modules, collapse = " | "), " |"), paste0("|---", strrep("|---", length(modules)), "|"),
             matrix_rows), file.path(arguments[3], "matrix.md"), useBytes = TRUE)
