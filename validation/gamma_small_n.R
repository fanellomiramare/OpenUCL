# Critical values of the gamma goodness-of-fit tests with 3 and 4 observations, which the published tables lack.
# n = 5 is simulated too, to be compared with the published row.
#
#   Rscript validation/gamma_small_n.R
#
# Prints the rows for crates/openucl-core/src/gamma_gof_tables.rs. Two minutes on 8 threads.

library(parallel)
shapes <- c(0.025, 0.05, 0.1, 0.2, 0.5, 1, 2, 5, 10, 20, 50)
levels <- c(0.10, 0.05, 0.01)

simulate <- function(cell, runs = 2e6) {
  n <- cell$n; k <- cell$k
  # ln X = ln G(k + 1) + ln(U) / k: with small k the values themselves can underflow
  lx <- matrix(log(rgamma(runs * n, k + 1)) + log(runif(runs * n)) / k, runs)
  lx <- lx - do.call(pmax, as.data.frame(lx))
  lx <- lx - log(rowMeans(exp(lx))) # divided by the mean
  s <- -rowMeans(lx)
  K <- (3 - s + sqrt((s - 3)^2 + 24 * s)) / (12 * s)
  for (i in 1:6) K <- 1 / (1 / K + (log(K) - digamma(K) - s) / (K^2 * (1 / K - trigamma(K))))
  # one column per order statistic, without sorting two million rows one by one
  row <- rep(seq_len(runs), n)
  lx <- matrix(lx[order(row, lx)], runs, byrow = TRUE)
  x <- K * exp(lx)
  low <- pgamma(x, K, log.p = TRUE)
  tiny <- lx < -650
  low[tiny] <- (K * (lx + log(K)) - lgamma(K + 1))[tiny]
  high <- pgamma(x, K, lower.tail = FALSE, log.p = TRUE)
  i <- seq_len(n)
  a2 <- -n - rowSums(sapply(i, function(j) (2 * j - 1) * (low[, j] + high[, n + 1 - j]))) / n
  p <- exp(low)
  d <- do.call(pmax, as.data.frame(cbind(sapply(i, function(j) j / n - p[, j]), sapply(i, function(j) p[, j] - (j - 1) / n))))
  c(quantile(a2, 1 - levels), quantile(d, 1 - levels))
}

cells <- expand.grid(k = shapes, n = 3:5)
cluster <- makeCluster(8)
clusterSetRNGStream(cluster, 20261223)
clusterExport(cluster, "levels")
r <- parSapplyLB(cluster, split(cells, seq_len(nrow(cells))), simulate)
stopCluster(cluster)
stopifnot(!anyNA(r))
for (t in 1:6) {
  cat(c("AD010", "AD005", "AD001", "KS010", "KS005", "KS001")[t], "\n")
  for (n in 3:5) cat(sprintf("    [%s], // n = %d\n", paste(sprintf("%.4f", r[t, cells$n == n]), collapse = ", "), n))
}
