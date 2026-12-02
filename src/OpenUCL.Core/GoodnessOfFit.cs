namespace OpenUCL.Core;

/// <summary>Result of the Shapiro-Wilk test (Royston 1995, algorithm AS R94) on a sample.</summary>
public sealed record ShapiroWilkResult(int N, double W, double PValue)
{
    /// <summary>
    /// Critical value of W at the given significance level (test rejects normality when W &lt; critical).
    /// Computed by inverting the Royston p-value formula, the same way the p-value is obtained.
    /// </summary>
    public double CriticalValue(double alpha)
    {
        if (N == 3)
        {
            // p = (6/pi) (asin(sqrt(W)) - asin(sqrt(3/4)))  =>  W = sin^2(asin(sqrt(3/4)) + alpha*pi/6)
            double s = Math.Asin(Math.Sqrt(3.0 / 4.0)) + alpha * Math.PI / 6.0;
            double w = Math.Pow(Math.Sin(s), 2.0);
            return Math.Clamp(w, 0.0, 1.0);
        }
        double z = NormalDistribution.Quantile(1.0 - alpha);
        if (N <= 11)
        {
            double mu = GoodnessOfFit.Poly(GoodnessOfFit.Eval3, N);
            double sigma = Math.Exp(GoodnessOfFit.Poly(GoodnessOfFit.Eval4, N));
            double yStar = mu + sigma * z;
            double gamma = -2.273 + 0.459 * N;
            return Math.Clamp(1.0 - Math.Exp(gamma - Math.Exp(-yStar)), 0.0, 1.0);
        }
        double u = Math.Log(N);
        double mu12 = GoodnessOfFit.Poly(GoodnessOfFit.Eval5, u);
        double sigma12 = Math.Exp(GoodnessOfFit.Poly(GoodnessOfFit.Eval6, u));
        return Math.Clamp(1.0 - Math.Exp(mu12 + sigma12 * z), 0.0, 1.0);
    }
}

/// <summary>Result of the Lilliefors-corrected Kolmogorov-Smirnov test for normality.</summary>
public sealed record LillieforsResult(int N, double D)
{
    /// <summary>
    /// Critical value at significance level alpha (test rejects when D &gt; critical).
    /// 4 &lt;= n &lt;= 50: the Monte Carlo table of Abdi and Molin (2007, Table 2; K = 100 000
    /// samples per n — same values as Molin and Abdi 1998), the source cited by TG 5.2
    /// §2.2.1.3. n &gt; 50 (and n = 3, below the table): the large-sample formula of the
    /// same paper, CV = Factor / ((0.83 + n)/sqrt(n) - 0.01), Factor = 1.035, 0.895,
    /// 0.819, 0.741 for alpha = 0.01, 0.05, 0.10, 0.20 — matched by ProUCL 5.2 live sheets
    /// to the 7th decimal at n = 55/56. Any other alpha uses the level of
    /// <see cref="TabulatedAlpha"/>.
    /// </summary>
    public double CriticalValue(double alpha)
    {
        double level = TabulatedAlpha(alpha);
        int col = level switch { 0.20 => 0, 0.10 => 2, 0.05 => 3, _ => 4 };
        if (N is >= 4 and <= 50) return MolinAbdi[N - 4, col];
        double factor = level switch
        {
            0.01 => 1.035,
            0.05 => 0.895,
            0.10 => 0.819,
            _ => 0.741,
        };
        return factor / ((0.83 + N) / Math.Sqrt(N) - 0.01);
    }

    // Abdi & Molin (2007), Encyclopedia of Measurement and Statistics (Salkind, Sage),
    // Table 2; columns alpha = .20, .15, .10, .05, .01; rows N = 4..50.
    private static readonly double[,] MolinAbdi =
    {
        { 0.3027, 0.3216, 0.3456, 0.3754, 0.4129 }, // N = 4
        { 0.2893, 0.3027, 0.3188, 0.3427, 0.3959 }, // N = 5
        { 0.2694, 0.2816, 0.2982, 0.3245, 0.3728 }, // N = 6
        { 0.2521, 0.2641, 0.2802, 0.3041, 0.3504 }, // N = 7
        { 0.2387, 0.2502, 0.2649, 0.2875, 0.3331 }, // N = 8
        { 0.2273, 0.2382, 0.2522, 0.2744, 0.3162 }, // N = 9
        { 0.2171, 0.2273, 0.2410, 0.2616, 0.3037 }, // N = 10
        { 0.2080, 0.2179, 0.2306, 0.2506, 0.2905 }, // N = 11
        { 0.2004, 0.2101, 0.2228, 0.2426, 0.2812 }, // N = 12
        { 0.1932, 0.2025, 0.2147, 0.2337, 0.2714 }, // N = 13
        { 0.1869, 0.1959, 0.2077, 0.2257, 0.2627 }, // N = 14
        { 0.1811, 0.1899, 0.2016, 0.2196, 0.2545 }, // N = 15
        { 0.1758, 0.1843, 0.1956, 0.2128, 0.2477 }, // N = 16
        { 0.1711, 0.1794, 0.1902, 0.2071, 0.2408 }, // N = 17
        { 0.1666, 0.1747, 0.1852, 0.2018, 0.2345 }, // N = 18
        { 0.1624, 0.1700, 0.1803, 0.1965, 0.2285 }, // N = 19
        { 0.1589, 0.1666, 0.1764, 0.1920, 0.2226 }, // N = 20
        { 0.1553, 0.1629, 0.1726, 0.1881, 0.2190 }, // N = 21
        { 0.1517, 0.1592, 0.1690, 0.1840, 0.2141 }, // N = 22
        { 0.1484, 0.1555, 0.1650, 0.1798, 0.2090 }, // N = 23
        { 0.1458, 0.1527, 0.1619, 0.1766, 0.2053 }, // N = 24
        { 0.1429, 0.1498, 0.1589, 0.1726, 0.2010 }, // N = 25
        { 0.1406, 0.1472, 0.1562, 0.1699, 0.1985 }, // N = 26
        { 0.1381, 0.1448, 0.1533, 0.1665, 0.1941 }, // N = 27
        { 0.1358, 0.1423, 0.1509, 0.1641, 0.1911 }, // N = 28
        { 0.1334, 0.1398, 0.1483, 0.1614, 0.1886 }, // N = 29
        { 0.1315, 0.1378, 0.1460, 0.1590, 0.1848 }, // N = 30
        { 0.1291, 0.1353, 0.1432, 0.1559, 0.1820 }, // N = 31
        { 0.1274, 0.1336, 0.1415, 0.1542, 0.1798 }, // N = 32
        { 0.1254, 0.1314, 0.1392, 0.1518, 0.1770 }, // N = 33
        { 0.1236, 0.1295, 0.1373, 0.1497, 0.1747 }, // N = 34
        { 0.1220, 0.1278, 0.1356, 0.1478, 0.1720 }, // N = 35
        { 0.1203, 0.1260, 0.1336, 0.1454, 0.1695 }, // N = 36
        { 0.1188, 0.1245, 0.1320, 0.1436, 0.1677 }, // N = 37
        { 0.1174, 0.1230, 0.1303, 0.1421, 0.1653 }, // N = 38
        { 0.1159, 0.1214, 0.1288, 0.1402, 0.1634 }, // N = 39
        { 0.1147, 0.1204, 0.1275, 0.1386, 0.1616 }, // N = 40
        { 0.1131, 0.1186, 0.1258, 0.1373, 0.1599 }, // N = 41
        { 0.1119, 0.1172, 0.1244, 0.1353, 0.1573 }, // N = 42
        { 0.1106, 0.1159, 0.1228, 0.1339, 0.1556 }, // N = 43
        { 0.1095, 0.1148, 0.1216, 0.1322, 0.1542 }, // N = 44
        { 0.1083, 0.1134, 0.1204, 0.1309, 0.1525 }, // N = 45
        { 0.1071, 0.1123, 0.1189, 0.1293, 0.1512 }, // N = 46
        { 0.1062, 0.1113, 0.1180, 0.1282, 0.1499 }, // N = 47
        { 0.1047, 0.1098, 0.1165, 0.1269, 0.1476 }, // N = 48
        { 0.1040, 0.1089, 0.1153, 0.1256, 0.1463 }, // N = 49
        { 0.1030, 0.1079, 0.1142, 0.1246, 0.1457 }, // N = 50
    };

    /// <summary>
    /// The tabulated level (0.01, 0.05, 0.10, 0.20) whose factor
    /// <see cref="CriticalValue"/> uses for the requested alpha. The comparison
    /// tolerates the 1 - cc rounding: 1 - 0.95 = 0.050000000000000044 must select
    /// the 0.05 factor (before decision #83 the ucl sheet used the 0.10 factor at
    /// 95% and the 0.05 factor at 99%).
    /// </summary>
    public static double TabulatedAlpha(double alpha) =>
        alpha <= 0.01 + 1e-9 ? 0.01
        : alpha <= 0.05 + 1e-9 ? 0.05
        : alpha <= 0.10 + 1e-9 ? 0.10
        : 0.20;
}

/// <summary>Combined ProUCL-style conclusion for normality/lognormality of one sample.</summary>
public enum GofConclusion
{
    Normal,
    ApproximatelyNormal,   // the two tests disagree: one accepts, one rejects
    NotNormal,
}

public static class GoodnessOfFit
{
    /// <summary>
    /// Largest sample on which ProUCL performs the Shapiro-Wilk test (TG 5.2
    /// §2.2.1.2: "ProUCL performs this test for samples of size up to 2000");
    /// larger samples are judged by the Lilliefors test alone.
    /// </summary>
    public const int ShapiroWilkProUclMaxN = 2000;

    /// <summary>
    /// Shapiro-Wilk test of normality following Royston (1995), algorithm AS R94,
    /// valid for n from 3 to 5000 (ProUCL applies it for n &lt;= 2000).
    /// </summary>
    public static ShapiroWilkResult ShapiroWilk(ReadOnlySpan<double> data)
    {
        int n = data.Length;
        if (n < 3) throw new ArgumentException("Shapiro-Wilk requires at least 3 observations.", nameof(data));
        if (n > 5000) throw new ArgumentException("Shapiro-Wilk (AS R94) supports at most 5000 observations.", nameof(data));

        double[] x = data.ToArray();
        Array.Sort(x);
        // AS R94 / R swilk ifault 6: the statistic is undefined on a zero range.
        if (!(x[n - 1] - x[0] > 1e-19))
            throw new ArgumentException("Shapiro-Wilk is not defined when all values are identical.", nameof(data));
        double mean = 0;
        foreach (double v in x) mean += v;
        mean /= n;

        double ss = 0;
        foreach (double v in x) { double d = v - mean; ss += d * d; }

        if (n == 3)
        {
            double b = Math.Sqrt(0.5) * (x[2] - x[0]);
            double w3 = ClampW(b * b / ss);
            return new ShapiroWilkResult(n, w3, PValue(w3, n));
        }

        // Blom normal scores and symmetric weights (AS R94).
        int n2 = n / 2;
        double m = n + 0.25;
        double[] a = new double[n2];
        double summ2 = 0;
        for (int i = 0; i < n2; i++)
        {
            a[i] = NormalDistribution.Quantile((i + 1 - 0.375) / m);
            summ2 += 2.0 * a[i] * a[i];
        }
        double ssumm2 = Math.Sqrt(summ2);
        double rsn = 1.0 / Math.Sqrt(n);

        // AS R94 correction: the fac normalization subtracts the ORIGINAL
        // Blom weights from summ2 (Royston's own swilk implementation), while
        // the denominator uses the NEW poly-adjusted a1/a2 — the weights are
        // overwritten only after fac is computed. (2026-11-16 fix: the
        // previous code subtracted the new weights, giving W off by up to
        // 0.024 vs the canonical R/scipy implementation on real data.)
        double a0Old = a[0], a1Old = a[1];
        double a0New = Poly(Eval1, rsn) - a0Old / ssumm2;

        if (n > 5)
        {
            double a1New = -a1Old / ssumm2 + Poly(Eval2, rsn);
            double fac = Math.Sqrt((summ2 - 2.0 * (a0Old * a0Old + a1Old * a1Old))
                / (1.0 - 2.0 * a0New * a0New - 2.0 * a1New * a1New));
            a[0] = a0New;
            a[1] = a1New;
            for (int i = 2; i < n2; i++) a[i] = -a[i] / fac;
        }
        else
        {
            double fac = Math.Sqrt((summ2 - 2.0 * a0Old * a0Old)
                / (1.0 - 2.0 * a0New * a0New));
            a[0] = a0New;
            for (int i = 1; i < n2; i++) a[i] = -a[i] / fac;
        }

        // Numerator: sum of a_i (x_(n+1-i) - x_(i)) over the lower half (a_i > 0).
        // W is the squared correlation between the signed weight vector and the centered
        // data (Royston/R formulation): the weights are normalized by their squared norm,
        // which differs appreciably from 1 at small n.
        double ssa = 0;
        for (int i = 0; i < n2; i++) ssa += 2.0 * a[i] * a[i];
        double cross = 0;
        for (int i = 0; i < n2; i++) cross += a[i] * (x[n - 1 - i] - x[i]);
        double w = ClampW(cross * cross / (ssa * ss));
        return new ShapiroWilkResult(n, w, PValue(w, n));
    }

    private static double ClampW(double w) => Math.Clamp(w, 0.0, 1.0);

    // Royston p-value polynomial coefficient arrays (constant term first).
    internal static readonly double[] Eval1 = { 0, 0.221157, -0.147981, -2.07119, 4.434685, -2.706056 };
    internal static readonly double[] Eval2 = { 0, 0.042981, -0.293762, -1.752461, 5.682633, -3.582633 };
    internal static readonly double[] Eval3 = { 0.544, -0.39978, 0.025054, -0.0006714 };
    internal static readonly double[] Eval4 = { 1.3822, -0.77857, 0.062767, -0.0020322 };
    internal static readonly double[] Eval5 = { -1.5861, -0.31082, -0.083751, 0.0038915 };
    internal static readonly double[] Eval6 = { -0.4803, -0.082676, 0.0030302 };

    internal static double Poly(double[] coefficients, double x)
    {
        double result = 0;
        for (int i = coefficients.Length - 1; i >= 0; i--) result = result * x + coefficients[i];
        return result;
    }

    private static double PValue(double w, int n)
    {
        if (n == 3)
        {
            // Exact small-case formula (Royston 1995).
            double p = (6.0 / Math.PI) * (Math.Asin(Math.Sqrt(w)) - Math.Asin(Math.Sqrt(0.75)));
            return Math.Max(p, 0.0);
        }
        double w1 = Math.Max(1.0 - w, double.Epsilon);
        if (n <= 11)
        {
            double gamma = -2.273 + 0.459 * n;
            double y = Math.Log(w1);
            if (y >= gamma) return 1e-99;
            y = -Math.Log(gamma - y);
            double mu = Poly(Eval3, n);
            double sigma = Math.Exp(Poly(Eval4, n));
            return Math.Clamp(1.0 - NormalDistribution.Cdf((y - mu) / sigma), 0.0, 1.0);
        }
        double u = Math.Log(n);
        double mu12 = Poly(Eval5, u);
        double sigma12 = Math.Exp(Poly(Eval6, u));
        double y12 = Math.Log(w1);
        return Math.Clamp(1.0 - NormalDistribution.Cdf((y12 - mu12) / sigma12), 0.0, 1.0);
    }

    /// <summary>
    /// Lilliefors-corrected Kolmogorov-Smirnov statistic for normality with estimated
    /// mean and standard deviation (sample sd, n-1 denominator).
    /// </summary>
    public static LillieforsResult Lilliefors(ReadOnlySpan<double> data)
    {
        int n = data.Length;
        if (n < 3) throw new ArgumentException("Lilliefors test requires at least 3 observations.", nameof(data));

        double[] x = data.ToArray();
        Array.Sort(x);
        double mean = 0;
        foreach (double v in x) mean += v;
        mean /= n;
        double ss = 0;
        foreach (double v in x) { double d = v - mean; ss += d * d; }
        double sd = Math.Sqrt(ss / (n - 1));
        if (sd == 0) throw new ArgumentException("Lilliefors test requires a nonzero standard deviation.", nameof(data));

        double dPlus = 0, dMinus = 0;
        for (int i = 0; i < n; i++)
        {
            double z = (x[i] - mean) / sd;
            double phi = NormalDistribution.Cdf(z);
            dPlus = Math.Max(dPlus, (i + 1.0) / n - phi);
            dMinus = Math.Max(dMinus, phi - i / (double)n);
        }
        return new LillieforsResult(n, Math.Max(dPlus, dMinus));
    }

    /// <summary>
    /// ProUCL-style combination: the data set is concluded (approximately) normal when at
    /// least one of the two tests accepts normality at the given alpha (ProUCL Technical
    /// Guide 5.2, section 2.2.1). A null Shapiro-Wilk result (sample above
    /// <see cref="ShapiroWilkProUclMaxN"/>) leaves the decision to Lilliefors alone.
    /// </summary>
    public static GofConclusion Conclude(ShapiroWilkResult? sw, LillieforsResult lf, double alpha)
    {
        bool lfPass = lf.D <= lf.CriticalValue(alpha);
        if (sw is null) return lfPass ? GofConclusion.Normal : GofConclusion.NotNormal;
        bool swPass = sw.W >= sw.CriticalValue(alpha);
        return (swPass, lfPass) switch
        {
            (true, true) => GofConclusion.Normal,
            (false, false) => GofConclusion.NotNormal,
            _ => GofConclusion.ApproximatelyNormal,
        };
    }
}
