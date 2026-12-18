using OpenUCL.Core;
using OpenUCL.Data;
using Xunit;

namespace OpenUCL.Tests;

/// <summary>
/// Regressions found by the 2026-12-18 stress probe (plan item 1.9): ties,
/// degenerate samples, large n and non-finite input tokens.
/// </summary>
public class StressRegressionTests
{
    [Fact]
    public void TheilSen_counts_zero_slopes_between_equal_values()
    {
        // TG 5.2 10.2.2.1: all n(n-1)/2 pairs. Slopes: six 0s, then 1/4, 1/3, 1/2, 1
        // -> median of 10 = 0. Dropping the zero slopes gave 0.4167.
        var t = Trend.Compute(new double[] { 1, 1, 1, 1, 2 });
        Assert.Equal(0.0, t.TheilSenSlope, 12);
    }

    [Fact]
    public void TheilSen_is_skipped_above_its_size_limit_while_mk_and_ols_still_run()
    {
        var x = Enumerable.Range(0, Trend.TheilSenMaxN + 1).Select(i => (double)i).ToArray();
        var t = Trend.Compute(x);
        Assert.True(double.IsNaN(t.TheilSenSlope));
        Assert.Equal("increasing", t.MkTrend);
        Assert.Equal(1.0, t.OlsSlope, 9);
    }

    [Fact]
    public void Wilcoxon_exact_matches_brute_force_with_ties()
    {
        // 16 nonzero differences with tied magnitudes -> average (half) ranks.
        double[] d = { 1, -1, 2, 2, -3, 4, 4, 4, -5, 6, 7, -7, 8, 9, 10, -11 };
        var w = OneSampleTests.WilcoxonSignedRank(d, 0.0, upperTail: true);

        var abs = d.Select(Math.Abs).ToArray();
        var sorted = abs.OrderBy(v => v).ToArray();
        double Rank(double v)
        {
            int first = Array.IndexOf(sorted, v), last = Array.LastIndexOf(sorted, v);
            return (first + last) / 2.0 + 1.0;
        }
        var ranks = abs.Select(Rank).ToArray();
        double wPlus = d.Select((v, i) => v > 0 ? ranks[i] : 0).Sum();
        Assert.Equal(wPlus, w.Statistic, 10);

        int atLeast = 0;
        for (int mask = 0; mask < 1 << 16; mask++)
        {
            double s = 0;
            for (int b = 0; b < 16; b++) if ((mask & (1 << b)) != 0) s += ranks[b];
            if (s >= wPlus - 1e-9) atLeast++;
        }
        Assert.Equal(atLeast / 65536.0, w.PValueOneSided, 12);
    }

    [Fact]
    public void Wilcoxon_large_samples_are_fast_finite_and_agree_across_the_switch()
    {
        // n = 1000 is the last exact size (counts 2^n would overflow past 1023);
        // n = 1001 uses the TG eq. 6-4 normal approximation.
        var rng = new SeededRng(11);
        double[] Sample(int n) => Enumerable.Range(0, n).Select(_ => rng.NextDouble() - 0.47).ToArray();
        var exact = OneSampleTests.WilcoxonSignedRank(Sample(OneSampleTests.WilcoxonExactMaxN), 0.0, upperTail: true);
        var approx = OneSampleTests.WilcoxonSignedRank(Sample(OneSampleTests.WilcoxonExactMaxN + 1), 0.0, upperTail: true);
        Assert.InRange(exact.PValueOneSided, 0.0, 1.0);
        Assert.InRange(approx.PValueOneSided, 0.0, 1.0);

        // the normal formula on the exact-sized sample lands on the exact p
        var x = Sample(400);
        var e400 = OneSampleTests.WilcoxonSignedRank(x, 0.0, upperTail: true);
        double n = 400, mean = n * (n + 1) / 4, sd = Math.Sqrt(n * (n + 1) * (2 * n + 1) / 24);
        double pNormal = 1.0 - NormalDistribution.Cdf((e400.Statistic - mean) / sd);
        Assert.Equal(pNormal, e400.PValueOneSided, 3);

        var big = Sample(5000);
        var sw = System.Diagnostics.Stopwatch.StartNew();
        var r = OneSampleTests.WilcoxonSignedRank(big, 0.0, upperTail: true);
        Assert.True(sw.Elapsed.TotalSeconds < 5, $"took {sw.Elapsed.TotalSeconds:F1}s");
        Assert.InRange(r.PValueOneSided, 0.0, 1.0);
    }

    [Fact]
    public void Wmw_with_all_values_equal_is_not_nan()
    {
        var r = TwoSampleTests.Wmw(new double[] { 3, 3, 3 }, new double[] { 3, 3 }, upperTail: true);
        Assert.Equal(0.0, r.Statistic, 12);
        Assert.Equal(0.5, r.PValueOneSided, 12);
    }

    [Fact]
    public void BtvNd_with_all_detects_equal_does_not_throw()
    {
        var obs = new List<ValueObservation>
        {
            ValueObservation.Nondetect(1), ValueObservation.Detect(1), ValueObservation.Detect(1),
            ValueObservation.Nondetect(2), ValueObservation.Detect(1), ValueObservation.Detect(1),
        };
        var r = BtvWithNd.Compute(obs);
        Assert.True(double.IsNaN(r.KmGammaK));
        Assert.True(double.IsNaN(r.PercentileGammaChi));
        Assert.False(double.IsNaN(r.UplNormal1));
    }

    [Fact]
    public void Long_table_treats_nan_and_infinity_cells_as_missing()
    {
        var path = Path.Combine(Path.GetTempPath(), $"openucl-nonfinite-{Guid.NewGuid():N}.csv");
        File.WriteAllText(path, "Well;TCE\nMW-1;1.5\nMW-1;NaN\nMW-1;Infinity\nMW-1;1e999\nMW-1;2.5\nMW-1;3,5\n");
        try
        {
            var table = LongTableReader.ReadTable(path);
            var s = LongTableReader.ToSeries(table,
                new SeriesSelection { ValueColumns = new[] { "TCE" }, GroupColumn = "Well" }).Single();
            Assert.Equal(new[] { 1.5, 2.5, 3.5 }, s.Observations.Select(o => o.Value));
            Assert.Equal(3, s.SkippedTokens);
        }
        finally { File.Delete(path); }
    }

    [Fact]
    public void Packed_rejects_infinite_tokens()
    {
        Assert.Throws<FormatException>(() => PackedSeriesReader.ParseRow(
            new[] { "P1", "Pb", "1.5|Infinity|2.0" }, new PackedSeriesReadOptions()));
        Assert.Throws<FormatException>(() => PackedSeriesReader.ParseRow(
            new[] { "P1", "Pb", "1.5|1e999|2.0" }, new PackedSeriesReadOptions()));
    }
}
