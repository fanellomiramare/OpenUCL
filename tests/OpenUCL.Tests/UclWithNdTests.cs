using OpenUCL.Core;
using Xunit;

namespace OpenUCL.Tests;

public class UclWithNdTests
{
    private static ValueObservation D(double v) => ValueObservation.Detect(v);
    private static ValueObservation Nd(double dl) => ValueObservation.Nondetect(dl);

    [Fact]
    public void Km_t_ucl_consistent_with_km_estimates()
    {
        // Oahu data (embedded): KM(t) = KM mean + t(0.95, 23) * KM SE.
        var obs = OahuObservations();

        var un = UclWithNd.Compute(obs, 0.95, 2000, 381);
        var km = Censored.KaplanMeier(obs);
        double t = StudentT.Quantile(0.95, 23);

        Assert.Equal(km.Mean, un.KmMean, 12);
        Assert.Equal(km.Mean + t * km.StandardErrorOfMean, un.KmT, 12);
        Assert.Equal(km.Mean + Math.Sqrt(1.0 / 0.05 - 1.0) * km.StandardErrorOfMean, un.KmChebyshev, 12);

        // Bootstrap: reproducible with the same seed, KM mean near the estimate.
        var again = UclWithNd.Compute(obs, 0.95, 2000, 381);
        Assert.Equal(un.KmPercentileBootstrap, again.KmPercentileBootstrap, 12);
        Assert.InRange(un.KmPercentileBootstrap, 0.5 * km.Mean, 1.5 * km.Mean);
    }

    /// <summary>
    /// TG Example 4-4 (Oahu continued): "ProUCL suggests using GROS UCL of 1.27" —
    /// the gamma adjusted UCL computed on the GROS-imputed data set.
    /// </summary>
    [Fact]
    public void Oahu_gros_gamma_ucl_near_TG_value()
    {
        var obs = OahuObservations();

        var un = UclWithNd.Compute(obs, 0.95, 2000, 381);
        Assert.False(double.IsNaN(un.GrosGammaAdjusted), "GROS gamma adjusted UCL should be computable on Oahu");
        Assert.InRange(un.GrosGammaAdjusted, 1.05, 1.50);   // TG suggestion: 1.27
    }

    [Fact]
    public void All_nondetects_throws()
    {
        Assert.Throws<ArgumentException>(
            () => UclWithNd.Compute(new List<ValueObservation> { Nd(1), Nd(2), Nd(3) }));
    }

    private static IReadOnlyList<ValueObservation> OahuObservations() =>
        KaplanMeierTests.Oahu();

    // ProUCL 5.2 example files TRS-Real-data-with-NDs.xls (A-DL) and Blood_PB.xls (bloodPb).
    private const string Trs =
        "<4.5 <4.2 <112 <4.3 <3.8 <5.6 <4.3 <3.8 <124 <4.9 83 4490 17400 588 10900 1760 2130 144 191 236 " +
        "4150 33.8 3560 15.3 154 17300 94.2 76900 555 34100 2820 4630 37 73900 6.2 32100 16300 79000 " +
        "8110 24000 10.9 916 6280 5.2 8950 6930 1550 26200 28.2 1040 7.6 182 1940 151 5150";

    private const string BloodPb =
        "0.018644068 0.033962264 0.106060606 0.174074074 0.023529412 0.01372549 0.268965517 0.049152542 " +
        "0.015517241 0.024528302 0.17704918 0.014285714 <0.02 <0.02 <0.02 <0.02 <0.02 <0.02 <0.02 <0.02 " +
        "<0.02 <0.02 <0.02 <0.02 <0.02 <0.02 <0.02";

    private static List<ValueObservation> Parse(string data) => data.Split(' ')
        .Select(t => t[0] == '<' ? Nd(Number(t[1..])) : D(Number(t))).ToList();

    private static double Number(string t) => double.Parse(t, System.Globalization.CultureInfo.InvariantCulture);

    private static void Same(double proucl, double ours, double tolerance = 5e-6) =>
        Assert.True(Math.Abs(ours / proucl - 1) < tolerance, $"ProUCL {proucl}, OpenUCL {ours}");

    /// <summary>
    /// Deterministic ND results against live ProUCL 5.2 runs of 2026-12-19 (full
    /// precision). Oahu has detects below some detection limits (plotting positions);
    /// TRS has nondetects below every detect (lowest KM step) and GROS values floored
    /// at 0.01; Blood_PB lists its detects unsorted (ROS regression). The gamma UCLs get
    /// a wider tolerance: ProUCL's chi-square quantile is approximate (TRS, 24.64 df:
    /// 14.339237; R qchisq and ours 14.339026).
    /// </summary>
    [Theory]
    [InlineData("oahu", 0.9489583, 0.7130160, 0.1646888, 1.2312137, 1.2677704, 1.2942238, 2.4307336, 1.2236545, 1.2473984, 1.2712959)]
    [InlineData(Trs, 8638.1470, 18245.776, 2488.0604, 12802.077, 14845.717, 15068.726, 43161.772, 12793.211, 15896.196, 16166.677)]
    [InlineData(BloodPb, 0.0426904, 0.0624845, 0.0125752, 0.0641390, 0.0742420, 0.0770018, 0.1716343, 0.0640970, 0.0620195, 0.0636016)]
    public void Nd_results_match_live_ProUCL(string data, double mean, double sd, double se, double kmT,
        double kmGammaApprox, double kmGammaAdjusted, double kmGammaP95, double lrosT, double grosApprox, double grosAdjusted)
    {
        var obs = data == "oahu" ? OahuObservations() : Parse(data);
        var un = UclWithNd.Compute(obs, 0.95, 200, 381);
        Same(mean, un.KmMean);
        Same(sd, un.KmSd);
        Same(se, un.KmSe);
        Same(kmT, un.KmT);
        Same(kmGammaApprox, un.KmGammaApproximate, 4e-5);
        Same(kmGammaAdjusted, un.KmGammaAdjusted, 4e-5);
        Same(kmGammaP95, BtvWithNd.Compute(obs).PercentileGammaChi);
        Same(lrosT, un.LrosT);
        Same(grosApprox, un.GrosGammaApproximate, 4e-5);
        Same(grosAdjusted, un.GrosGammaAdjusted, 4e-5);
    }

    /// <summary>ProUCL 5.2 live, TRS: KM on the logged data, NDs below every detect.</summary>
    [Fact]
    public void Km_of_logged_data_matches_live_ProUCL()
    {
        var un = UclWithNd.Compute(Parse(Trs), 0.95, 200, 381);
        Same(6.0296404, un.KmLogMean);
        Same(3.2856575, un.KmLogSd);
    }

    /// <summary>The GROS floor of 0.01 must not lift an imputed value above its own detection limit.</summary>
    [Fact]
    public void Gros_floor_never_exceeds_the_detection_limit()
    {
        var gros = Censored.RosGamma(Parse("<0.002 <0.002 <0.002 <0.002 0.003 0.004 0.005 0.3 1.2"));
        Assert.True(gros.NegativeImputations);
        Assert.All(gros.ImputedValues, v => Assert.InRange(v, 0.002, 0.002));
    }
}
