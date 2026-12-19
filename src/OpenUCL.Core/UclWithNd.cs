namespace OpenUCL.Core;

/// <summary>
/// UCL/EPC methods for left-censored data sets (with nondetects), following
/// ProUCL Technical Guide 5.2 chapter 5: KM estimates plugged into the normal /
/// Chebyshev UCL equations, bootstrap over observation pairs with the KM mean as
/// statistic, and the full UCL suite applied to the LROS/GROS imputed data sets.
/// </summary>
public sealed record UclWithNdResult
{
    public required int N { get; init; }
    public required int Nondetects { get; init; }
    public required double ConfidenceCoefficient { get; init; }

    // Kaplan-Meier based (TG sections 4.4/4.6)
    public required double KmMean { get; init; }
    public required double KmSd { get; init; }
    public required double KmSe { get; init; }
    public double KmT { get; init; }              // KM mean + t(alpha, n-1) * KM SE
    public double KmZ { get; init; }              // KM mean + z(alpha) * KM SE
    public double KmChebyshev { get; init; }      // KM mean + sqrt(1/alpha - 1) * KM SE
    public double KmBootstrapT { get; init; }     // TG 4.7: bootstrap-t on KM mean/SE
    public double KmPercentileBootstrap { get; init; }
    public double KmBcaBootstrap { get; init; }

    // Gamma on KM estimates (TG 4.6.2): k-hat(KM) = KM mean² / KM variance, bias
    // corrected to k-star(KM) like the full-data gamma UCLs, nu = 2 n k-star, then
    // eq. 2-34 (approximate) and 2-35 (adjusted, beta of table 2-2). ProUCL 5.2
    // output uses k-star; TG Table 4-4 still shows the older k-hat UCLs.
    public double KmGammaK { get; init; } = double.NaN;
    public double KmGammaKStar { get; init; } = double.NaN;
    public double KmGammaNu { get; init; } = double.NaN;
    public double KmGammaApproximate { get; init; } = double.NaN;  // ProUCL: "use when n>=50"
    public double KmGammaAdjusted { get; init; } = double.NaN;     // ProUCL: "use when n<50"

    // Lognormal on KM estimates of the logged data (TG 4.6.3, EPA 2009 RCRA):
    // KM mean/sd of ln(x) — detects and NDs at their DL all logged — in the
    // H-UCL equation (TG eq. 2-36), H exact (Land 1975).
    public double KmLogMean { get; init; } = double.NaN;
    public double KmLogSd { get; init; } = double.NaN;
    public double KmH { get; init; } = double.NaN;
    public double KmHUcl { get; init; } = double.NaN;

    // ROS-based (full UCL suite on the imputed data set)
    public double LrosT { get; init; }
    public double LrosPercentileBootstrap { get; init; }
    public double GrosT { get; init; }
    public double GrosGammaAdjusted { get; init; } = double.NaN;     // gamma adjusted UCL on GROS data
    public double GrosGammaApproximate { get; init; } = double.NaN;
}

public static class UclWithNd
{
    /// <summary>Bootstrap-t UCL on the KM mean/SE (TG 4.7.1.2, eq. 4-12 via the
    /// chapter-2 eq. 2-62 convention): pivotal t*_b = (mean_b - xbar) / SE_b
    /// computed on the resamples, the alpha-quantile of t* applied as
    /// UCL = xbar - t*_alpha * SE. The resample arrays must be in RESAMPLE
    /// order: pairing sorted means with unsorted SEs scrambles the pivotal
    /// (fixed 2026-11-14; Oahu moved 1.214 -> 1.345 vs TG Table 4-4: 1.368).</summary>
    private static double KmBootstrapTCompute(double[] means, double[] ses,
        double pointMean, double pointSe, double alpha, int runs)
    {
        var tStats = new double[runs];
        for (int b = 0; b < runs; b++)
            tStats[b] = ses[b] > 0 ? (means[b] - pointMean) / ses[b] : 0.0;
        Array.Sort(tStats);
        double tLower = Ordered(tStats, alpha);
        return pointMean - tLower * pointSe;
    }

    /// <summary>
    /// Computes the UCL suite for a left-censored data set at confidence coefficient cc.
    /// bootstrapRuns/seed control the resampling methods (deterministic per seed).
    /// Requires at least 3 observations, at least 2 detects, and not-all-ND data.
    /// </summary>
    public static UclWithNdResult Compute(IReadOnlyList<ValueObservation> observations,
        double cc = 0.95, int bootstrapRuns = Ucl.DefaultBootstrapRuns, ulong seed = Ucl.DefaultBootstrapSeed)
    {
        int n = observations.Count;
        if (n < 3) throw new ArgumentException("UCL computation requires at least 3 observations.", nameof(observations));
        if (cc is < 0.5 or >= 1.0) throw new ArgumentOutOfRangeException(nameof(cc));
        double alpha = 1.0 - cc;
        int nd = observations.Count(o => o.IsNondetect);
        if (nd == n) throw new ArgumentException("All observations are nondetects.", nameof(observations));
        if (n - nd < 2) throw new ArgumentException("ROS/KM UCLs require at least 2 detected observations.", nameof(observations));

        var km = Censored.KaplanMeier(observations);
        double z = NormalDistribution.Quantile(cc);
        double t = StudentT.Quantile(cc, n - 1);
        double chebFactor = Math.Sqrt(1.0 / alpha - 1.0);

        // KM bootstrap: resample (value, flag) pairs; statistic = KM mean of the sample.
        var pool = observations.ToArray();
        var rng = new SeededRng(seed);
        var kmMeans = new double[bootstrapRuns];
        var kmSes = new double[bootstrapRuns];   // bootstrap-t: KM SE of each resample
        for (int b = 0; b < bootstrapRuns; b++)
        {
            // A resample made only of NDs has no KM estimate (TG 4.7.1: the number
            // of NDs per resample ranges 0..n). It is redrawn — with >= 2 detects in
            // the pool P(all ND) <= ((n-2)/n)^n < e^-2, so the loop ends fast. Before
            // decision #85 one such resample threw and dropped every ND-aware UCL of
            // the series (small n with many NDs: e.g. 2 NDs of 6 -> ~2.7 per 2000 runs).
            ValueObservation[] sample;
            int attempts = 0;
            do
            {
                sample = new ValueObservation[n];
                for (int i = 0; i < n; i++) sample[i] = pool[rng.NextIndex(n)];
            }
            while (sample.All(o => o.IsNondetect) && ++attempts < 10_000);
            var kmR = Censored.KaplanMeier(sample);
            kmMeans[b] = kmR.Mean;
            kmSes[b] = kmR.StandardErrorOfMean;
        }
        // bootstrap-t BEFORE the sort: the pivotal pairs means[i] with ses[i]
        // from the same resample (sorting first scrambles the pairing).
        double kmBootstrapT = KmBootstrapTCompute(kmMeans, kmSes, km.Mean,
            km.StandardErrorOfMean, alpha, bootstrapRuns);
        Array.Sort(kmMeans);

        // BCA pieces for the KM mean: bias z0 and jackknife acceleration.
        int less = 0;
        foreach (var m in kmMeans) if (m < km.Mean) less++;
        double z0 = less == 0 ? -6.0 : less == bootstrapRuns ? 6.0
            : NormalDistribution.Quantile(less / (double)bootstrapRuns);
        double jackSum = 0, jackSq = 0;
        for (int i = 0; i < n; i++)
        {
            var reduced = new List<ValueObservation>(n - 1);
            for (int j = 0; j < n; j++) if (j != i) reduced.Add(pool[j]);
            double mj = reduced.All(o => o.IsNondetect) ? double.NaN : Censored.KaplanMeier(reduced).Mean;
            if (!double.IsNaN(mj)) { jackSum += mj; jackSq += mj * mj; }
        }
        double jackMean = jackSum / n;
        double acc3 = 0, acc2 = 0;
        for (int i = 0; i < n; i++)
        {
            var reduced = new List<ValueObservation>(n - 1);
            for (int j = 0; j < n; j++) if (j != i) reduced.Add(pool[j]);
            if (reduced.All(o => o.IsNondetect)) continue;
            double d = jackMean - Censored.KaplanMeier(reduced).Mean;
            acc3 += d * d * d;
            acc2 += d * d;
        }
        double aHat = acc2 > 0 ? acc3 / (6.0 * Math.Pow(acc2, 1.5)) : 0.0;
        double z1 = NormalDistribution.Quantile(1.0 - alpha);
        double alpha2 = NormalDistribution.Cdf(z0 + (z0 + z1) / (1.0 - aHat * (z0 + z1)));

        var result = new UclWithNdResult
        {
            N = n, Nondetects = nd, ConfidenceCoefficient = cc,
            KmMean = km.Mean, KmSd = km.Sd, KmSe = km.StandardErrorOfMean,
            KmT = km.Mean + t * km.StandardErrorOfMean,
            KmZ = km.Mean + z * km.StandardErrorOfMean,
            KmChebyshev = km.Mean + chebFactor * km.StandardErrorOfMean,
            KmBootstrapT = kmBootstrapT,
            KmPercentileBootstrap = Ordered(kmMeans, 1.0 - alpha),
            KmBcaBootstrap = Ordered(kmMeans, Math.Clamp(alpha2, 1.0 / bootstrapRuns, 1.0 - 1.0 / bootstrapRuns)),
        };

        // Gamma UCLs on KM estimates (TG 4.6.2). The KM method does not
        // need positive data: the requirement is a positive k (TG note in 4.6.2).
        if (km.Mean > 0 && km.Sd > 0)
        {
            double kKm = km.Mean * km.Mean / (km.Sd * km.Sd);
            double kStarKm = GammaDistribution.BiasCorrectedShape(kKm, n);
            double nuKm = 2.0 * n * kStarKm;
            double approx = nuKm * km.Mean / GammaDistribution.Quantile(alpha, nuKm / 2.0, 2.0);
            double beta = Ucl.AdjustedSignificance(alpha, n);
            double adjusted = beta > 0
                ? nuKm * km.Mean / GammaDistribution.Quantile(beta, nuKm / 2.0, 2.0)
                : double.NaN;
            result = result with
            {
                KmGammaK = kKm, KmGammaKStar = kStarKm, KmGammaNu = nuKm,
                KmGammaApproximate = approx, KmGammaAdjusted = adjusted,
            };
        }

        // H-UCL on KM estimates of the logged data (TG 4.6.3; Oahu Table 4-4:
        // KM sd (logged) 0.547, H 2.023, H-UCL 1.155).
        if (n >= 4 && observations.All(o => o.Value > 0))
        {
            var kmLog = BtvWithNd.KmTransformed(observations, Math.Log);
            if (!double.IsNaN(kmLog.Mean) && kmLog.Sd > 0)
            {
                try
                {
                    double h = LandExact.LandCriticalH(n, kmLog.Sd, cc);
                    result = result with
                    {
                        KmLogMean = kmLog.Mean, KmLogSd = kmLog.Sd, KmH = h,
                        KmHUcl = Math.Exp(kmLog.Mean + kmLog.Sd * kmLog.Sd / 2.0 + h * kmLog.Sd / Math.Sqrt(n - 1.0)),
                    };
                }
                catch (Exception ex) when (ex is ArgumentException or InvalidOperationException)
                {
                    result = result with { KmLogMean = kmLog.Mean, KmLogSd = kmLog.Sd };
                }
            }
        }

        // ROS-based UCLs: the full uncensored suite on the imputed data sets.
        try
        {
            var lros = Censored.RosLognormal(observations);
            var uL = Ucl.Compute(lros.FullData, cc, bootstrapRuns, seed);
            result = result with { LrosT = uL.StudentT, LrosPercentileBootstrap = uL.PercentileBootstrap };
        }
        catch (ArgumentException) { /* degenerate on the log scale: skip */ }

        try
        {
            var gros = Censored.RosGamma(observations);
            var uG = Ucl.Compute(gros.FullData, cc, bootstrapRuns, seed);
            result = result with
            {
                GrosT = uG.StudentT,
                GrosGammaApproximate = uG.GammaApproximate,
                GrosGammaAdjusted = uG.GammaAdjusted,
            };
        }
        catch (ArgumentException) { /* e.g. non-positive imputed values: skip */ }

        return result;
    }

    /// <summary>The ceil(p*N)-th ordered statistic (ProUCL convention).</summary>
    private static double Ordered(double[] sorted, double p)
    {
        int idx = Math.Clamp((int)Math.Ceiling(p * sorted.Length) - 1, 0, sorted.Length - 1);
        return sorted[idx];
    }
}
