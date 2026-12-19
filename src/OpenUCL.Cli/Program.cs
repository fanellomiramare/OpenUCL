using System.Globalization;
using System.Reflection;
using OpenUCL.Core;
using OpenUCL.Data;

namespace OpenUCL.Cli;

internal static class Program
{
    // Version comes from the build: the release workflow passes -p:Version=<tag
    // without 'v'>, local builds fall back to 0.0.0-dev (Directory.Build.props).
    // The SDK appends the commit hash (+sha) to the informational version; the
    // sheets report the bare version only.
    private static readonly string Version = (
        Assembly.GetEntryAssembly()?.GetCustomAttribute<AssemblyInformationalVersionAttribute>()
            ?.InformationalVersion ?? "0.0.0-dev").Split('+')[0];

    public static int Main(string[] args)
    {
        if (args.Length == 0 || args[0] is "-h" or "--help")
        {
            PrintUsage();
            return 0;
        }
        if (args[0] is "--version")
        {
            Console.WriteLine($"openucl {Version}");
            return 0;
        }

        try
        {
            return args[0] switch
            {
                "summary" => RunSummary(args[1..]),
                "gof" => RunGof(args[1..]),
                "ndstats" => RunNdStats(args[1..]),
                "ucl" => RunUcl(args[1..]),
                "btv" => RunBtv(args[1..]),
                "outlier" => RunOutlier(args[1..]),
                "test1" => RunTest1(args[1..]),
                "test2" => RunTest2(args[1..]),
                "anova" => RunAnova(args[1..]),
                "trend" => RunTrend(args[1..]),
                "dump" => RunDump(args[1..]),
                _ => UnknownCommand(args[0]),
            };
        }
        catch (Exception ex) when (ex is FileNotFoundException or DirectoryNotFoundException or FormatException)
        {
            Console.Error.WriteLine($"error: {ex.Message}");
            return 3;
        }
    }

    private static int UnknownCommand(string cmd)
    {
        Console.Error.WriteLine($"error: unknown command '{cmd}'.");
        PrintUsage();
        return 2;
    }

    // ---- input specification shared by all commands ----

    private sealed class InputSpec
    {
        public string File = "";
        public bool LongFormat;
        public char? ColumnSep;
        public char? ValueSep;
        public bool NoHeader;
        public List<string> ValueColumns = new();
        public string? GroupColumn;
        public string? NdFlagColumn;
        public string? NdFlagValue;
        public string? DlColumn;

        public static InputSpec Parse(string[] args)
        {
            var spec = new InputSpec();
            for (int i = 0; i < args.Length; i++)
            {
                switch (args[i])
                {
                    case "--col-sep" when i + 1 < args.Length:
                        spec.ColumnSep = ParseSeparator(args[++i], "--col-sep"); break;
                    case "--value-sep" when i + 1 < args.Length:
                        spec.ValueSep = ParseSeparator(args[++i], "--value-sep"); break;
                    case "--no-header":
                        spec.NoHeader = true; break;
                    case "--long":
                        spec.LongFormat = true; break;
                    case "--value-col" when i + 1 < args.Length:
                        spec.ValueColumns.Add(args[++i]); break;
                    case "--group-col" when i + 1 < args.Length:
                        spec.GroupColumn = args[++i]; break;
                    case "--nd-flag-col" when i + 1 < args.Length:
                        spec.NdFlagColumn = args[++i]; break;
                    case "--nd-flag-value" when i + 1 < args.Length:
                        spec.NdFlagValue = args[++i]; break;
                    case "--dl-col" when i + 1 < args.Length:
                        spec.DlColumn = args[++i]; break;
                    default:
                        if (spec.File.Length == 0) spec.File = args[i];
                        else throw new FormatException($"unexpected argument '{args[i]}'");
                        break;
                }
            }
            if (spec.File.Length == 0) throw new FormatException("no input file given");
            return spec;
        }

        public IEnumerable<SeriesRecord> ReadSeries()
        {
            bool isSpreadsheet = Path.GetExtension(File).ToLowerInvariant() is ".xlsx" or ".xlsm" or ".xls";
            if (!LongFormat && !isSpreadsheet)
            {
                var packedOptions = new PackedSeriesReadOptions
                {
                    ColumnSeparator = ColumnSep,
                    ValueSeparator = ValueSep,
                    HasHeader = !NoHeader,
                };
                return PackedSeriesReader.ReadFile(File, packedOptions);
            }

            var tableOptions = new LongTableReadOptions
            {
                ColumnSeparator = ColumnSep,
                HasHeader = !NoHeader,
                NdFlagColumn = NdFlagColumn,
                NdFlagValue = NdFlagValue,
                DetectionLimitColumn = DlColumn,
            };
            var table = LongTableReader.ReadTable(File, tableOptions);
            var excluded = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            if (NdFlagColumn is not null) excluded.Add(NdFlagColumn);
            if (DlColumn is not null) excluded.Add(DlColumn);
            var valueColumns = ValueColumns.Count > 0
                ? ValueColumns
                : table.Columns.Where(c => !excluded.Contains(c) && IsNumericColumn(table, c)).ToList();
            if (valueColumns.Count == 0)
                throw new FormatException("no numeric value column found; use --value-col to select one");
            return LongTableReader.ToSeries(table,
                new SeriesSelection { ValueColumns = valueColumns, GroupColumn = GroupColumn },
                tableOptions);
        }

        private static bool IsNumericColumn(LongTable table, string column)
        {
            int col = table.ColumnIndex(column);
            int checked_ = 0;
            for (int row = 0; row < table.RowCount && checked_ < 100; row++)
            {
                if (table.GetDouble(row, col) is not null) return true;
                if (table.GetString(row, col).Trim().Length > 0) checked_++;
            }
            return false;
        }
    }

    private static char ParseSeparator(string value, string optionName)
    {
        return value switch
        {
            "\\t" or "tab" => '\t',
            _ => value.Length == 1 ? value[0]
                : throw new FormatException($"{optionName} must be a single character, got '{value}'"),
        };
    }

    // ---- commands ----

    private static int RunSummary(string[] args)
    {
        var spec = InputSpec.Parse(args);
        Console.WriteLine($"{"point",-12} {"parameter",-10} {"N",6} {"ND",6} {"min",12} {"mean",12} {"max",12} {"sd",12}");
        Console.WriteLine(new string('-', 88));

        int series = 0, observations = 0;
        foreach (var s in spec.ReadSeries())
        {
            double[] detected = s.DetectedValues();
            SampleSummary? stats = detected.Length > 0 ? Descriptive.Compute(detected) : null;
            string Min = F(stats?.Min), Mean = F(stats?.Mean), Max = F(stats?.Max);
            string Sd = stats is { N: > 1 } ? F(stats.StandardDeviation) : "-";
            Console.WriteLine($"{Truncate(s.PointId, 12),-12} {Truncate(s.Parameter, 10),-10} {s.N,6} {s.NondetectCount,6} {Min,12} {Mean,12} {Max,12} {Sd,12}");
            series++;
            observations += s.N;
        }

        Console.WriteLine(new string('-', 88));
        Console.WriteLine($"{series} series, {observations} observations (nondetects included in N; stats on detected values only).");
        return 0;
    }

    private static int RunGof(string[] args)
    {
        double alpha = 0.05;
        bool lognormal = false, gamma = false;
        string? outDir = null;
        bool bundle = false;
        var rest = new List<string>();
        for (int i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--alpha" when i + 1 < args.Length:
                    alpha = double.Parse(args[++i], CultureInfo.InvariantCulture); break;
                case "--lognormal":
                    lognormal = true; break;
                case "--gamma":
                    gamma = true; break;
                case "--out" or "-o" when i + 1 < args.Length:
                    outDir = args[++i]; break;
                case "--bundle":
                    bundle = true; break;
                default:
                    rest.Add(args[i]); break;
            }
        }
        if (gamma && lognormal)
            throw new FormatException("--gamma and --lognormal are mutually exclusive");
        if (alpha is < 0.005 or > 0.495)
            throw new FormatException("--alpha must be in (0.005, 0.495)");
        if (bundle && outDir is null)
            throw new FormatException("--bundle requires --out");

        return gamma
            ? RunGammaGof(rest.ToArray(), alpha, outDir, bundle)
            : RunNormalGof(rest.ToArray(), alpha, lognormal, outDir, bundle);
    }

    private static int RunNormalGof(string[] args, double alpha, bool lognormal, string? outDir, bool bundle)
    {
        string distribution = lognormal ? "lognormal" : "normal";
        Console.WriteLine($"goodness-of-fit, {distribution} distribution, alpha = {alpha}");
        Console.WriteLine($"{"point",-10} {"parameter",-8} {"N",5} {"ND",4} {"S-W W",8} {"p",8} {"W-crit",8} {"Lill D",8} {"D-crit",8} conclusion");
        Console.WriteLine(new string('-', 92));

        var spec = InputSpec.Parse(args);
        BatchRun? batch = outDir is null ? null : new BatchRun(outDir, "gof", spec.File, bundle);
        batch?.SetHeader("point", "parameter", "n", "nd", "sw_w", "sw_p", "sw_w_crit",
            "lillifors_d", "d_crit", "conclusion", "warnings");

        int series = 0;
        bool largeN = false;
        foreach (var s in spec.ReadSeries())
        {
            var warns = new List<string>();
            double[] detected = s.DetectedValues();
            if (lognormal)
            {
                int nonPositive = detected.Count(v => v <= 0);
                if (nonPositive > 0)
                {
                    warns.Add($"{nonPositive} non-positive values excluded from lognormal GOF");
                    Console.Error.WriteLine($"warning: {s.PointId}/{s.Parameter}: {warns[0]}.");
                }
                detected = detected.Where(v => v > 0).Select(v => Math.Log(v)).ToArray();
            }

            string w = "-", p = "-", wc = "-", d = "-", dc = "-";
            string conclusionText = "n/a";
            if (detected.Length < 3)
            {
                warns.Add("fewer than 3 values, GOF not computed");
            }
            else if (detected.Min() == detected.Max())
            {
                warns.Add("all values are identical, GOF not defined");
                Console.Error.WriteLine($"warning: {s.PointId}/{s.Parameter}: {warns[^1]}.");
            }
            else
            {
                // ProUCL performs S-W up to n = 2000 (TG 2.2.1.2): beyond, Lilliefors alone.
                ShapiroWilkResult? sw = detected.Length <= GoodnessOfFit.ShapiroWilkProUclMaxN
                    ? GoodnessOfFit.ShapiroWilk(detected) : null;
                var lf = GoodnessOfFit.Lilliefors(detected);
                var conclusion = GoodnessOfFit.Conclude(sw, lf, alpha);
                if (sw is not null)
                {
                    w = F(sw.W);
                    p = sw.PValue switch { < 1e-4 => "<1e-4", _ => F(sw.PValue) };
                    wc = F(sw.CriticalValue(alpha));
                }
                else largeN = true;
                d = F(lf.D);
                dc = F(lf.CriticalValue(alpha));
                conclusionText = conclusion switch
                {
                    GofConclusion.Normal => $"{distribution}",
                    GofConclusion.ApproximatelyNormal => $"approx. {distribution}",
                    _ => $"not {distribution}",
                };
            }
            Console.WriteLine($"{Truncate(s.PointId, 10),-10} {Truncate(s.Parameter, 8),-8} {detected.Length,5} {s.NondetectCount,4} {w,8} {p,8} {wc,8} {d,8} {dc,8} {conclusionText}");
            batch?.AddRow(s.PointId, s.Parameter, detected.Length.ToString(CultureInfo.InvariantCulture),
                s.NondetectCount.ToString(CultureInfo.InvariantCulture), w, p, wc, d, dc, conclusionText,
                warns.Count == 0 ? "" : $"{warns.Count}: {warns[0]}");
            series++;
        }
        Console.WriteLine(new string('-', 92));
        Console.WriteLine($"{series} series. S-W = Shapiro-Wilk (Royston AS R94); Lill = Lilliefors K-S");
        Console.WriteLine("(D-crit: Abdi-Molin 2007 table for n<=50, their large-sample formula above n=50.)");
        if (largeN)
            Console.WriteLine("(S-W is performed for n <= 2000, the ProUCL range — TG 2.2.1.2; larger series are judged by Lilliefors alone.)");
        double lfAlpha = LillieforsResult.TabulatedAlpha(alpha);
        if (Math.Abs(lfAlpha - alpha) > 1e-9)
            Console.WriteLine($"note: Lilliefors D-crit at the tabulated level {lfAlpha:G2} (factors exist for 0.01/0.05/0.10/0.20); S-W W-crit at {alpha:G2}.");
        if (batch is not null)
        {
            batch.Flush($"gof {string.Join(" ", args)} --{distribution}", series);
            Console.WriteLine($"(summary: {batch.SummaryPath})");
        }
        return 0;
    }

    private static int RunGammaGof(string[] args, double requestedAlpha, string? outDir, bool bundle)
    {
        // Gamma critical values are tabulated only at 0.10, 0.05, 0.01 (as in ProUCL).
        double alpha = requestedAlpha <= 0.02 ? 0.01 : requestedAlpha <= 0.075 ? 0.05 : 0.10;
        if (alpha != requestedAlpha)
            Console.WriteLine($"note: gamma critical values are tabulated at 0.10/0.05/0.01; using alpha = {alpha}.");

        Console.WriteLine($"goodness-of-fit, gamma distribution, alpha = {alpha}");
        Console.WriteLine($"{"point",-10} {"parameter",-8} {"N",5} {"ND",4} {"k-hat",8} {"theta",8} {"A-D A2",8} {"A2-crit",8} {"KS D",8} {"D-crit",8} conclusion");
        Console.WriteLine(new string('-', 104));

        var spec = InputSpec.Parse(args);
        BatchRun? batch = outDir is null ? null : new BatchRun(outDir, "gof", spec.File, bundle);
        batch?.SetHeader("point", "parameter", "n", "nd", "k_hat", "theta", "ad_a2", "ad_crit",
            "ks_d", "ks_crit", "conclusion", "warnings");

        int series = 0;
        foreach (var s in spec.ReadSeries())
        {
            var warns = new List<string>();
            double[] detected = s.DetectedValues();
            string kh = "-", th = "-", a2 = "-", ac = "-", d = "-", dc = "-";
            string conclusionText = "n/a";
            bool acceptAd = false, acceptKs = false;
            if (detected.Length >= 3 && detected.All(v => v > 0))
            {
                try
                {
                    var g = GammaGof.Compute(detected);
                    var adCrit = g.CriticalValue(GammaGofTest.AndersonDarling, alpha);
                    var ksCrit = g.CriticalValue(GammaGofTest.KolmogorovSmirnov, alpha);
                    acceptAd = g.AD_A2 <= adCrit;
                    acceptKs = g.KS_D <= ksCrit;
                    kh = F(g.KHat);
                    th = F(g.ThetaHat);
                    a2 = F(g.AD_A2);
                    ac = F(adCrit);
                    d = F(g.KS_D);
                    dc = F(ksCrit);
                    conclusionText = (acceptAd, acceptKs) switch
                    {
                        (true, true) => "gamma",
                        (false, false) => "not gamma",
                        _ => "approx. gamma",
                    };
                }
                catch (ArgumentException ex)
                {
                    warns.Add(ex.Message);
                    Console.Error.WriteLine($"warning: {s.PointId}/{s.Parameter}: {ex.Message}");
                }
            }
            else if (detected.Length >= 3)
            {
                warns.Add("non-positive values present, gamma GOF not applicable");
                Console.Error.WriteLine($"warning: {s.PointId}/{s.Parameter}: {warns[0]}.");
            }

            Console.WriteLine($"{Truncate(s.PointId, 10),-10} {Truncate(s.Parameter, 8),-8} {detected.Length,5} {s.NondetectCount,4} {kh,8} {th,8} {a2,8} {ac,8} {d,8} {dc,8} {conclusionText}");
            batch?.AddRow(s.PointId, s.Parameter, detected.Length.ToString(CultureInfo.InvariantCulture),
                s.NondetectCount.ToString(CultureInfo.InvariantCulture), kh, th, a2, ac, d, dc, conclusionText,
                warns.Count == 0 ? "" : $"{warns.Count}: {warns[0]}");
            series++;
        }
        Console.WriteLine(new string('-', 104));
        Console.WriteLine($"{series} series. Critical values: Singh, Singh and Iaci (2002), ProUCL 5.2 Technical Guide Appendix A.");
        if (batch is not null)
        {
            batch.Flush($"gof --gamma {string.Join(" ", args)}", series);
            Console.WriteLine($"(summary: {batch.SummaryPath})");
        }
        return 0;
    }

    private static int RunNdStats(string[] args)
    {
        string? outDir = null;
        bool bundle = false;
        var rest = new List<string>();
        for (int i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--out" or "-o" when i + 1 < args.Length:
                    outDir = args[++i]; break;
                case "--bundle":
                    bundle = true; break;
                default:
                    rest.Add(args[i]); break;
            }
        }

        Console.WriteLine($"{"point",-9} {"parameter",-8} {"N",4} {"ND",4} {"%ND",6} {"det.mean",10} {"det.sd",10} {"DL/2 mean",10} {"KM mean",10} {"KM SE",10} {"KM sd",10} {"LROS mean",10} {"LROS sd",10} {"GROS mean",10} {"GROS sd",10}");
        Console.WriteLine(new string('-', 154));

        var spec = InputSpec.Parse(rest.ToArray());
        BatchRun? batch = outDir is null ? null : new BatchRun(outDir, "ndstats", spec.File, bundle);
        batch?.SetHeader("point", "parameter", "n", "nd", "nd_pct",
            "det_mean", "det_sd", "dl2_mean", "km_mean", "km_se", "km_sd",
            "lros_mean", "lros_sd", "gros_mean", "gros_sd", "warnings");

        int series = 0;
        foreach (var s in spec.ReadSeries())
        {
            var warns = new List<string>();
            string dl2m = "-", km = "-", kmse = "-", kmsd = "-", lm = "-", ls = "-", gm = "-", gs = "-";
            try
            {
                var dl2 = Descriptive.Compute(Censored.DlHalf(s.Observations));
                dl2m = F(dl2.Mean);
            }
            catch (ArgumentException) { }

            if (s.Observations.Count > 0)
            {
                try
                {
                    var km2 = Censored.KaplanMeier(s.Observations);
                    km = F(km2.Mean);
                    kmse = double.IsNaN(km2.StandardErrorOfMean) ? "-" : F(km2.StandardErrorOfMean);
                    kmsd = F(km2.Sd);
                }
                catch (ArgumentException) { }

                if (s.NondetectCount > 0)
                {
                    try
                    {
                        var lros = Censored.RosLognormal(s.Observations);
                        var st = Descriptive.Compute(lros.FullData);
                        lm = F(st.Mean);
                        ls = F(st.StandardDeviation);
                    }
                    catch (ArgumentException ex)
                    {
                        warns.Add($"LROS: {ex.Message}");
                        Console.Error.WriteLine($"warning: {s.PointId}/{s.Parameter}: {warns[^1]}");
                    }

                    try
                    {
                        var gros = Censored.RosGamma(s.Observations);
                        var st = Descriptive.Compute(gros.FullData);
                        gm = F(st.Mean);
                        gs = F(st.StandardDeviation);
                        if (gros.NegativeImputations)
                        {
                            warns.Add("GROS produced non-positive imputed NDs (documented limitation; prefer KM or LROS)");
                            Console.Error.WriteLine($"warning: {s.PointId}/{s.Parameter}: {warns[^1]}.");
                        }
                    }
                    catch (ArgumentException ex)
                    {
                        warns.Add($"GROS: {ex.Message}");
                        Console.Error.WriteLine($"warning: {s.PointId}/{s.Parameter}: {warns[^1]}");
                    }
                }
            }

            double[] detected = s.DetectedValues();
            SampleSummary? det = detected.Length > 0 ? Descriptive.Compute(detected) : null;
            string detSd = det is { N: > 1 } ? F(det.StandardDeviation) : "-";
            double pctNd = s.N > 0 ? 100.0 * s.NondetectCount / s.N : 0;

            Console.WriteLine($"{Truncate(s.PointId, 9),-9} {Truncate(s.Parameter, 8),-8} {s.N,4} {s.NondetectCount,4} {pctNd,5:G4}% {F(det?.Mean),10} {detSd,10} {dl2m,10} {km,10} {kmse,10} {kmsd,10} {lm,10} {ls,10} {gm,10} {gs,10}");
            string Cell(string x) => x == "-" ? "" : x;
            batch?.AddRow(s.PointId, s.Parameter, s.N.ToString(CultureInfo.InvariantCulture),
                s.NondetectCount.ToString(CultureInfo.InvariantCulture),
                pctNd.ToString("G4", CultureInfo.InvariantCulture),
                Cell(F(det?.Mean)), Cell(detSd), Cell(dl2m), Cell(km), Cell(kmse), Cell(kmsd),
                Cell(lm), Cell(ls), Cell(gm), Cell(gs),
                warns.Count == 0 ? "" : $"{warns.Count}: {warns[0]}");
            series++;
        }
        Console.WriteLine(new string('-', 154));
        Console.WriteLine($"{series} series. KM = Kaplan-Meier (TG eq. 4-1..4-3); LROS/GROS = robust ROS (TG section 4.5); DL/2 substitution.");
        if (batch is not null)
        {
            batch.Flush($"ndstats {string.Join(" ", args)}", series);
            Console.WriteLine($"(summary: {batch.SummaryPath})");
        }
        return 0;
    }

    private static int RunDump(string[] args)
    {
        var spec = InputSpec.Parse(args);
        bool isSpreadsheet = Path.GetExtension(spec.File).ToLowerInvariant() is ".xlsx" or ".xlsm" or ".xls";
        var tableOptions = new LongTableReadOptions
        {
            ColumnSeparator = spec.ColumnSep,
            HasHeader = !spec.NoHeader,
        };
        var table = isSpreadsheet || spec.LongFormat
            ? LongTableReader.ReadTable(spec.File, tableOptions)
            : throw new FormatException("dump reads long-format tables (csv/tsv/xlsx/xls)");

        Console.WriteLine($"columns ({table.Columns.Count}): {string.Join(" | ", table.Columns)}");
        Console.WriteLine($"rows: {table.RowCount}");
        for (int r = 0; r < table.RowCount; r++)
        {
            var cells = new string[table.Columns.Count];
            for (int c = 0; c < table.Columns.Count; c++)
            {
                var d = table.GetDouble(r, c);
                cells[c] = d is not null ? d.Value.ToString("G6", CultureInfo.InvariantCulture)
                                         : $"'{table.GetString(r, c)}'";
            }
            Console.WriteLine($"{r + 1,4}: {string.Join(" | ", cells)}");
        }
        return 0;
    }

    private static int RunUcl(string[] args)
    {
        double cc = 0.95;
        int boot = Ucl.DefaultBootstrapRuns;
        ulong seed = Ucl.DefaultBootstrapSeed;
        string? outDir = null;
        bool bundle = false;
        var rest = new List<string>();
        for (int i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--alpha" when i + 1 < args.Length:
                    cc = 1.0 - double.Parse(args[++i], CultureInfo.InvariantCulture); break;
                case "--boot" when i + 1 < args.Length:
                    boot = int.Parse(args[++i], CultureInfo.InvariantCulture); break;
                case "--seed" when i + 1 < args.Length:
                    seed = ulong.Parse(args[++i], CultureInfo.InvariantCulture); break;
                case "--out" or "-o" when i + 1 < args.Length:
                    outDir = args[++i]; break;
                case "--bundle":
                    bundle = true; break;
                default:
                    rest.Add(args[i]); break;
            }
        }
        if (cc is < 0.505 or > 0.995) throw new FormatException("--alpha must be in (0.005, 0.495)");
        if (boot < 100) throw new FormatException("--boot must be at least 100");
        var spec = InputSpec.Parse(rest.ToArray());
        string fileHash = ShortHash(spec.File);

        BatchRun? batch = outDir is null ? null : new BatchRun(outDir, "ucl", spec.File, bundle);
        batch?.SetHeader("point", "parameter", "n", "nd", "nd_pct", "min", "max", "median", "mean", "sd",
            "km_mean", "km_sd", "gof", "recommended_method", "recommended_ucl",
            "ucl_student_t", "ucl_gamma_adjusted", "ucl_km_t", "warnings");

        int series = 0;
        foreach (var s in spec.ReadSeries())
        {
            var warns = new List<string>();
            void Warn(string message)
            {
                warns.Add(message);
                Console.Error.WriteLine($"warning: {s.PointId}/{s.Parameter}: {message}");
            }
            string WarningsCell() => warns.Count == 0 ? "" : $"{warns.Count}: {warns[0]}";
            string nCell = s.N.ToString(CultureInfo.InvariantCulture);
            string ndCell = s.NondetectCount.ToString(CultureInfo.InvariantCulture);
            string ndPct = s.N > 0 ? (100.0 * s.NondetectCount / s.N).ToString("G4", CultureInfo.InvariantCulture) : "0";

            double[] detected = s.DetectedValues();
            if (detected.Length < 3)
            {
                Warn("fewer than 3 detects, UCLs skipped");
                batch?.AddFailureRow(WarningsCell(), s.PointId, s.Parameter, nCell, ndCell, ndPct);
                continue;
            }

            // One degenerate series must never stop the batch (audit 2026-11-18 [E1]):
            // the failure becomes a summary row with the reason in "warnings".
            ReportSheet sheet;
            string[] summary;
            try
            {
                (sheet, summary) = BuildUclSheet(s, detected, cc, boot, seed, spec.File, fileHash, Warn);
            }
            catch (Exception ex) when (ex is ArgumentException or ArithmeticException or InvalidOperationException)
            {
                Warn($"series skipped: {ex.Message}");
                batch?.AddFailureRow(WarningsCell(), s.PointId, s.Parameter, nCell, ndCell, ndPct);
                continue;
            }

            if (batch is null) Console.Write(sheet.RenderText());
            else
            {
                batch.WriteSheet(s.PointId, s.Parameter, sheet.RenderText());
                batch.AddRow(summary.Append(WarningsCell()).ToArray());
            }
            series++;
        }
        if (batch is null)
        {
            Console.WriteLine($"({series} series processed.)");
        }
        else
        {
            batch.Flush($"ucl {string.Join(" ", args)}", series);
            Console.WriteLine($"({series} series processed; sheets: {batch.SheetsDir}; summary: {batch.SummaryPath})");
        }
        return 0;
    }

    /// <summary>
    /// Builds the UCL sheet of one series and its summary cells (without the
    /// trailing warnings cell). The recommendation follows the ProUCL 5.2
    /// decision flowcharts (TG Appendix C, <see cref="UclDecision"/>); the GOF
    /// section shows the tests at the user's alpha, the decision uses the fixed
    /// levels of the flowcharts (normal 0.01, gamma 0.05, lognormal 0.10).
    /// </summary>
    private static (ReportSheet Sheet, string[] Summary) BuildUclSheet(SeriesRecord s, double[] detected,
        double cc, int boot, ulong seed, string file, string fileHash, Action<string> warn)
    {
        double alpha = 1.0 - cc;
        bool hasNd = s.NondetectCount > 0;
        bool identical = detected.Min() == detected.Max();
        bool positive = detected.All(v => v > 0);

        // Full-data suite on the detected values. Without NDs a degenerate data set
        // fails the whole series; with NDs only this part is dropped (KM still works).
        UclResult? u = null;
        try { u = Ucl.Compute(detected, cc, boot, seed); }
        catch (ArgumentException ex) when (hasNd) { warn($"detected-data UCLs: {ex.Message}"); }

        UclWithNdResult? un = null;
        if (hasNd)
        {
            try { un = UclWithNd.Compute(s.Observations, cc, boot, seed); }
            catch (ArgumentException ex) { warn($"ND UCLs: {ex.Message}"); }
        }

        // Lognormal quantities of the detected data (historical methods, H-UCL).
        double[]? logs = positive && !identical ? detected.Select(v => Math.Log(v)).ToArray() : null;
        double meanLog = double.NaN, sdLog = double.NaN, hLand = double.NaN, landUcl = double.NaN;
        if (logs is not null)
        {
            meanLog = logs.Average();
            double ml = meanLog;
            sdLog = Math.Sqrt(logs.Sum(v => (v - ml) * (v - ml)) / (logs.Length - 1));
            if (detected.Length >= 4 && sdLog > 0)
            {
                try
                {
                    hLand = LandExact.LandCriticalH(detected.Length, sdLog, cc);
                    landUcl = LandExact.LandUcl(meanLog, sdLog, detected.Length, cc);
                }
                catch (Exception ex) when (ex is ArgumentException or InvalidOperationException)
                {
                    warn($"Land H-UCL: {ex.Message}");
                }
            }
        }

        // ---- ProUCL 5.2 decision (TG Appendix C) ----
        var decisionGof = UclDecision.EvaluateGof(detected);
        var rec = UclDecision.Recommend(cc, s.N, hasNd, decisionGof, new UclCandidates
        {
            StudentT = u?.StudentT ?? double.NaN,
            AdjustedGamma = u?.GammaAdjusted ?? double.NaN,
            ApproximateGamma = u?.GammaApproximate ?? double.NaN,
            HUcl = landUcl,
            KmT = un?.KmT ?? double.NaN,
            KmBca = un?.KmBcaBootstrap ?? double.NaN,
            KmBootstrapT = un?.KmBootstrapT ?? double.NaN,
            KmHUcl = un?.KmHUcl ?? double.NaN,
            KmAdjustedGamma = un?.KmGammaAdjusted ?? double.NaN,
            KmApproximateGamma = un?.KmGammaApproximate ?? double.NaN,
            GrosAdjustedGamma = un?.GrosGammaAdjusted ?? double.NaN,
            GrosApproximateGamma = un?.GrosGammaApproximate ?? double.NaN,
        });
        var suggested = rec.Suggestions.Select(x => x.Method).ToHashSet();
        void Row(ReportSheet.Section sec, UclMethod? method, params string[] cells)
        {
            if (method is UclMethod m && suggested.Contains(m)) sec.AddRowHighlighted(cells);
            else sec.AddRow(cells);
        }

        var sheet = new ReportSheet($"OpenUCL {Version} — UCL / EPC ESTIMATION ({cc * 100:G4}% confidence)");
        sheet.Header.Add(("input", $"{file} (sha256 {fileHash})"));
        sheet.Header.Add(("series", $"{s.PointId} / {s.Parameter}    n = {s.N}    detects = {detected.Length}    ND = {s.NondetectCount}{(s.N > 0 ? $" ({100.0 * s.NondetectCount / s.N:G4}%)" : "")}"));
        sheet.Header.Add(("options", $"bootstrap runs = {boot}, seed = {seed}"));
        sheet.Header.Add(("generated", DateTime.UtcNow.ToString("yyyy-MM-dd HH:mm 'UTC'", CultureInfo.InvariantCulture)));

        var sum = sheet.AddSection("summary statistics");
        sum.ColumnsAre("statistic", "value");
        if (u is not null)
        {
            sum.AddRow("mean (detected)", F(u.Mean));
            sum.AddRow("sd (detected)", F(u.StandardDeviation));
            sum.AddRow("skewness k3-hat", F(u.Skewness));
        }
        else
        {
            sum.AddRow("mean (detected)", F(detected.Average()));
            sum.AddNote("all detected values are identical: the UCLs of the detected data are not defined; " +
                        "the nondetect-aware UCLs below are computed on the full data set.");
        }
        if (logs is not null) sum.AddRow("sd of ln(detected)", F(sdLog));

        // ---- GOF at the user's alpha (display) ----
        var gof = sheet.AddSection("goodness of fit (detected observations)");
        gof.ColumnsAre("test", "statistic", "critical / p", "conclusion");
        GammaGofResult? gg = null;
        double gofGammaAlpha = SnapAlpha(alpha);
        if (identical)
        {
            gof.AddNote("all detected values are identical: goodness-of-fit tests are not defined.");
        }
        else
        {
            var normalC = GofRows(gof, detected, alpha, "");
            string lognC = "not applicable (non-positive values)";
            if (logs is not null) lognC = ConclusionText(GofRows(gof, logs, alpha, "lognormal "));
            string gammaC = "not applicable";
            if (u is { GammaApplicable: true })
            {
                try
                {
                    gg = GammaGof.Compute(detected);
                    double adCrit = gg.CriticalValue(GammaGofTest.AndersonDarling, gofGammaAlpha);
                    double ksCrit = gg.CriticalValue(GammaGofTest.KolmogorovSmirnov, gofGammaAlpha);
                    bool ad = gg.AD_A2 <= adCrit, ks = gg.KS_D <= ksCrit;
                    gof.AddRow("Gamma A-D (SSI 2002)", $"A2 = {F(gg.AD_A2)}", F(adCrit), ad ? "pass" : "fail");
                    gof.AddRow("Gamma K-S (SSI 2002)", $"D = {F(gg.KS_D)}", F(ksCrit), ks ? "pass" : "fail");
                    gammaC = (ad, ks) switch { (true, true) => "yes", (false, false) => "no", _ => "approximate (one of two tests)" };
                }
                catch (ArgumentException ex) { warn($"gamma GOF: {ex.Message}"); gg = null; }
            }
            gof.AddNote($"at alpha {alpha:G2}: normal {ConclusionText(normalC)}; lognormal {lognC}; gamma {gammaC} " +
                        "(one passing test of two = approximate, ProUCL 5.2).");
            double lfAlpha = LillieforsResult.TabulatedAlpha(alpha);
            if (Math.Abs(lfAlpha - alpha) > 1e-9)
                gof.AddNote($"Lilliefors critical values at the tabulated level {lfAlpha:G2} (factors exist for 0.01/0.05/0.10/0.20).");
            if (gg is not null && Math.Abs(gofGammaAlpha - alpha) > 1e-9)
                gof.AddNote($"gamma critical values at the tabulated level {gofGammaAlpha:G2} (TG Appendix A: 0.10/0.05/0.01).");
        }

        if (gg is not null && u is not null)
        {
            var gam = sheet.AddSection("gamma parameters (MLE on detected data)");
            gam.ColumnsAre("parameter", "value");
            gam.AddRow("k-hat (MLE)", F(u.KHat));
            gam.AddRow("k-star (bias corrected)", F(u.KStar));
            gam.AddRow("theta-hat (MLE)", F(u.ThetaHat));
            gam.AddRow("theta-star (bias corrected)", F(u.ThetaStar));
            gam.AddRow($"chi-square ({alpha:G2})", F(u.ChiSquareApprox));
            if (Ucl.AdjustedGammaSupported(alpha))
            {
                gam.AddRow($"adjusted significance beta ({alpha:G2})", F(u.BetaAdjusted));
                gam.AddRow("adjusted chi-square (beta)", F(u.ChiSquareAdjusted));
            }
            else
            {
                gam.AddNote($"adjusted gamma UCL not available at {cc * 100:G4}% confidence: ProUCL supports it " +
                            "at 90%, 95% and 99% only (TG section 2.4, table 2-2).");
            }
        }

        if (u is not null)
        {
            var ucls = sheet.AddSection($"ucls / epcs ({cc * 100:G4}% confidence)");
            ucls.ColumnsAre("method", "UCL", "reference");
            Row(ucls, UclMethod.StudentT, "Student's t", F(u.StudentT), "TG eq. 2-32");
            Row(ucls, null, "modified-t (Johnson)", F(u.ModifiedT), "TG eq. 2-37");
            Row(ucls, null, "jackknife", F(u.Jackknife), "equals the t-UCL for a mean");
            Row(ucls, null, "CLT", F(u.Clt), "TG eq. 2-40");
            Row(ucls, null, "adjusted CLT (Chen)", F(u.AdjustedClt), "TG eq. 2-42");
            Row(ucls, null, "Chebyshev (mean, sd)", F(u.ChebyshevMeanSd), "TG eq. 2-46; not recommended by ProUCL 5.2");
            if (gg is not null && !double.IsNaN(u.GammaApproximate))
            {
                Row(ucls, UclMethod.ApproximateGamma, "gamma approximate", F(u.GammaApproximate), "TG eq. 2-34 (use when n>=50)");
                if (!double.IsNaN(u.GammaAdjusted))
                    Row(ucls, UclMethod.AdjustedGamma, "gamma adjusted", F(u.GammaAdjusted), "TG eq. 2-35 (use when n<50)");
            }
            Row(ucls, null, "standard bootstrap", F(u.StandardBootstrap), $"TG eq. 2-56 (seed {seed})");
            Row(ucls, null, "percentile bootstrap", F(u.PercentileBootstrap), "TG eq. 2-57");
            Row(ucls, null, "BCA bootstrap", F(u.BcaBootstrap), "TG eq. 2-58..2-61");
            Row(ucls, null, "bootstrap-t", F(u.BootstrapT), "TG eq. 2-62");
            Row(ucls, null, "Hall's bootstrap", F(LognormalHistorical.HallBootstrap(detected, cc, boot, seed)), "TG eq. 2-63..2-64");

            if (logs is not null)
            {
                try
                {
                    var (mvueMean, mvueSd) = LognormalHistorical.Mvue(meanLog, sdLog, detected.Length);
                    double mvueSe = LognormalHistorical.MvueSe(meanLog, sdLog, detected.Length);
                    Row(ucls, null, "MVUE mean (lognormal)", F(mvueMean), "TG eq. 2-14 (Finney/Bradu-Mundlak)");
                    Row(ucls, null, "MVUE sd (lognormal)", F(mvueSd), "TG eq. 2-15");
                    Row(ucls, null, "MVUE SE (lognormal)", F(mvueSe), "TG eq. 2-16 (SE of the MVUE mean)");
                    var mv = sheet.AddSection("chebyshev on mvue (lognormal, historical)");
                    mv.ColumnsAre("confidence", "UCL", "reference");
                    foreach (var level in new[] { 0.90, 0.95, 0.975, 0.99 })
                        mv.AddRow($"{level * 100:G4}% Chebyshev (MVUE)",
                            F(LognormalHistorical.ChebyshevMvueUcl(mvueMean, mvueSe, level)),
                            "TG eq. 2-47 (MVUE mean + SE); not recommended by ProUCL 5.2");
                }
                catch (Exception ex) when (ex is ArgumentException or OverflowException)
                {
                    warn($"MVUE lognormal: {ex.Message}");
                }

                // Land's H-UCL (TG eq. 2-36): H exact by polar integration of the
                // conditional-t density; ProUCL interpolates Land's (1975) tables
                // (90%/95% only), +3.6%/+5.3% on silver n = 55/56 (decision #45).
                var land = sheet.AddSection("land h-ucl (lognormal)");
                land.ColumnsAre("quantity", "value", "reference");
                land.AddRow($"Land H factor ({cc * 100:G4}%)", F(hLand),
                    "exact (Land 1975; polar integration of the conditional t)");
                Row(land, UclMethod.HUcl, $"{cc * 100:G4}% Land H-UCL", F(landUcl), "TG eq. 2-36");
            }
            else
            {
                ucls.AddNote("lognormal methods (MVUE, Chebyshev-MVUE, H-UCL) not applicable: non-positive detected values.");
            }
        }

        var recSec = sheet.AddSection("recommendation");
        recSec.ColumnsAre("recommended UCL", "rationale");
        if (rec.Primary is null) recSec.AddRow("none", rec.Rationale);
        else
        {
            recSec.AddRow($"{rec.Primary.Label} UCL = {F(rec.Primary.Value)}", rec.Rationale);
            foreach (var alt in rec.Suggestions.Skip(1))
                recSec.AddRow($"or {alt.Label} UCL = {F(alt.Value)}", "alternative suggested by the same flowchart branch");
        }
        recSec.AddNote($"decision GOF on the detected data at the flowchart levels (TG Appendix C): " +
                       $"normal at 0.01 {YesNo(decisionGof.Normal)}, gamma at 0.05 {YesNo(decisionGof.Gamma)}, " +
                       $"lognormal at 0.10 {YesNo(decisionGof.Lognormal)}; n = {s.N}" +
                       $"{(double.IsNaN(decisionGof.KHat) ? "" : $", k-hat = {F(decisionGof.KHat)}, k* = {F(decisionGof.KStar)}")}" +
                       $"{(double.IsNaN(decisionGof.SdLog) ? "" : $", sd(log) = {F(decisionGof.SdLog)}")}.");

        if (un is not null)
        {
            var ndSec = sheet.AddSection("ucls accounting for nondetects");
            ndSec.ColumnsAre("method", "UCL", "reference");
            Row(ndSec, UclMethod.KmT, "KM (t)", F(un.KmT), "KM mean + t * SE (TG eq. 4-1..4-2)");
            Row(ndSec, null, "KM (z)", F(un.KmZ), "KM mean + z * SE");
            Row(ndSec, null, "KM (Chebyshev)", F(un.KmChebyshev), "TG eq. 2-46 on KM estimates; not recommended by ProUCL 5.2");
            Row(ndSec, null, "KM percentile bootstrap", F(un.KmPercentileBootstrap), "bootstrap of observation pairs, seed " + seed);
            Row(ndSec, UclMethod.KmBca, "KM BCA bootstrap", F(un.KmBcaBootstrap), "TG eq. 2-58..2-61 on KM means");
            Row(ndSec, UclMethod.KmBootstrapT, "KM bootstrap-t", F(un.KmBootstrapT), "TG 4.7 bootstrap-t on KM mean/SE");
            if (!double.IsNaN(un.KmGammaApproximate))
            {
                Row(ndSec, null, "k-hat (KM)", F(un.KmGammaK), $"KM mean^2 / KM variance (TG 4.6.2); bias-corrected k-star = {F(un.KmGammaKStar)}, nu-star = {F(un.KmGammaNu)}");
                Row(ndSec, UclMethod.KmApproximateGamma, "KM gamma approximate", F(un.KmGammaApproximate), "TG eq. 2-34 on KM estimates (use when n>=50)");
                if (!double.IsNaN(un.KmGammaAdjusted))
                    Row(ndSec, UclMethod.KmAdjustedGamma, "KM gamma adjusted", F(un.KmGammaAdjusted), "TG eq. 2-35 on KM estimates (use when n<50)");
            }
            if (!double.IsNaN(un.KmHUcl))
                Row(ndSec, UclMethod.KmHUcl, "KM H-UCL", F(un.KmHUcl),
                    $"TG eq. 2-36 on KM of ln(x): mean {F(un.KmLogMean)}, sd {F(un.KmLogSd)}, H exact {F(un.KmH)}");
            if (un.LrosT > 0)
            {
                Row(ndSec, null, "LROS (t)", F(un.LrosT), "t-UCL on LROS-imputed data set");
                Row(ndSec, null, "LROS percentile bootstrap", F(un.LrosPercentileBootstrap), "percentile bootstrap on LROS data");
            }
            if (un.GrosT > 0)
            {
                Row(ndSec, null, "GROS (t)", F(un.GrosT), "t-UCL on GROS-imputed data set");
                if (!double.IsNaN(un.GrosGammaApproximate))
                    Row(ndSec, UclMethod.GrosApproximateGamma, "GROS gamma approximate", F(un.GrosGammaApproximate), "TG eq. 2-34 on GROS data (use when n>=50)");
                if (!double.IsNaN(un.GrosGammaAdjusted))
                    Row(ndSec, UclMethod.GrosAdjustedGamma, "GROS gamma adjusted", F(un.GrosGammaAdjusted), "TG eq. 2-35 on GROS data (use when n<50)");
            }
            ndSec.AddNote("ProUCL 5.2 decision logic with NDs (TG Appendix C): normal detects -> KM (t); gamma -> KM/GROS gamma " +
                          "UCLs by k* and n (Figure C-4); lognormal -> KM H-UCL or KM (t)/KM BCA (Figure C-5); otherwise KM (t). " +
                          "DL/2-based UCLs are not recommended (TG section 4.2.3).");
        }

        var st = Descriptive.Compute(detected);
        var summary = new[]
        {
            s.PointId, s.Parameter, s.N.ToString(CultureInfo.InvariantCulture),
            s.NondetectCount.ToString(CultureInfo.InvariantCulture),
            s.N > 0 ? (100.0 * s.NondetectCount / s.N).ToString("G4", CultureInfo.InvariantCulture) : "0",
            BatchRun.Num(st.Min), BatchRun.Num(st.Max), BatchRun.Num(st.Median),
            BatchRun.Num(st.Mean), BatchRun.Num(st.N > 1 ? st.StandardDeviation : double.NaN),
            BatchRun.Num(un?.KmMean), BatchRun.Num(un?.KmSd),
            rec.Distribution, rec.Primary?.Label ?? "", BatchRun.Num(rec.Primary?.Value),
            BatchRun.Num(u?.StudentT), BatchRun.Num(u?.GammaAdjusted), BatchRun.Num(un?.KmT),
        };
        return (sheet, summary);
    }

    /// <summary>Shapiro-Wilk (n &lt;= 2000, ProUCL range) and Lilliefors rows on one scale.</summary>
    private static GofConclusion GofRows(ReportSheet.Section gof, double[] data, double alpha, string prefix)
    {
        ShapiroWilkResult? sw = null;
        if (data.Length <= GoodnessOfFit.ShapiroWilkProUclMaxN)
        {
            sw = GoodnessOfFit.ShapiroWilk(data);
            gof.AddRow($"{prefix}Shapiro-Wilk (AS R94)", $"W = {F(sw.W)}",
                $"p = {(sw.PValue < 1e-4 ? "<1e-4" : F(sw.PValue))}", sw.W >= sw.CriticalValue(alpha) ? "pass" : "fail");
        }
        else
        {
            gof.AddRow($"{prefix}Shapiro-Wilk (AS R94)", "-", "-", "not performed for n > 2000 (ProUCL, TG 2.2.1.2)");
        }
        var lf = GoodnessOfFit.Lilliefors(data);
        gof.AddRow($"{prefix}Lilliefors K-S", $"D = {F(lf.D)}", F(lf.CriticalValue(alpha)),
            lf.D <= lf.CriticalValue(alpha) ? "pass" : "fail");
        return GoodnessOfFit.Conclude(sw, lf, alpha);
    }

    private static string ConclusionText(GofConclusion c) => c switch
    {
        GofConclusion.Normal => "yes",
        GofConclusion.ApproximatelyNormal => "approximate (one of two tests)",
        _ => "no",
    };

    private static string YesNo(bool b) => b ? "yes" : "no";

    private static double SnapAlpha(double alpha) =>
        alpha <= 0.02 ? 0.01 : alpha <= 0.075 ? 0.05 : 0.10;

    private static string ShortHash(string path)
    {
        using var sha = System.Security.Cryptography.SHA256.Create();
        using var stream = File.OpenRead(path);
        var hash = sha.ComputeHash(stream);
        var sb = new System.Text.StringBuilder();
        for (int i = 0; i < 4; i++) sb.Append(hash[i].ToString("x2", CultureInfo.InvariantCulture));
        return sb.ToString() + "…";
    }

    private static int RunBtv(string[] args)
    {
        double cc = 0.95, coverage = 0.95;
        int k = 5;
        string? outDir = null;
        bool bundle = false;
        var rest = new List<string>();
        for (int i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--alpha" when i + 1 < args.Length:
                    cc = 1.0 - double.Parse(args[++i], CultureInfo.InvariantCulture); break;
                case "--coverage" when i + 1 < args.Length:
                    coverage = double.Parse(args[++i], CultureInfo.InvariantCulture); break;
                case "--k" when i + 1 < args.Length:
                    k = int.Parse(args[++i], CultureInfo.InvariantCulture); break;
                case "--out" or "-o" when i + 1 < args.Length:
                    outDir = args[++i]; break;
                case "--bundle":
                    bundle = true; break;
                default:
                    rest.Add(args[i]); break;
            }
        }
        if (cc is < 0.5 or >= 1.0) throw new FormatException("--alpha must be in (0, 0.5]");
        if (coverage is <= 0.0 or >= 1.0) throw new FormatException("--coverage must be in (0, 1)");
        if (k < 1) throw new FormatException("--k must be at least 1");
        var spec = InputSpec.Parse(rest.ToArray());
        string fileHash = ShortHash(spec.File);

        BatchRun? batch = outDir is null ? null : new BatchRun(outDir, "btv", spec.File, bundle);
        batch?.SetHeader("point", "parameter", "n", "nd", "nd_pct", "min", "max", "median", "mean", "sd",
            "km_mean", "km_sd", "upl1_normal", "utl_normal", "usl_normal", "utl_nonparam_cc", "warnings");

        int series = 0;
        foreach (var s in spec.ReadSeries())
        {
            var warns = new List<string>();
            void Warn(string message)
            {
                warns.Add(message);
                Console.Error.WriteLine($"warning: {s.PointId}/{s.Parameter}: {message}");
            }
            string WarningsCell() => warns.Count == 0 ? "" : $"{warns.Count}: {warns[0]}";

            double[] values = s.DetectedValues();
            if (values.Length < 3)
            {
                Warn("fewer than 3 detects, BTVs skipped");
                batch?.AddFailureRow(WarningsCell(), s.PointId, s.Parameter, s.N.ToString(CultureInfo.InvariantCulture),
                    s.NondetectCount.ToString(CultureInfo.InvariantCulture),
                    s.N > 0 ? (100.0 * s.NondetectCount / s.N).ToString("G4", CultureInfo.InvariantCulture) : "0");
                continue;
            }
            // One degenerate series must never stop the batch (audit 2026-11-18 [E1]).
            try
            {
                var b = Btv.Compute(values, cc, coverage, k);
                var sheet = new ReportSheet($"OpenUCL {Version} — BACKGROUND THRESHOLD VALUES ({cc * 100:G4}% confidence, {coverage * 100:G4}% coverage)");
                sheet.Header.Add(("input", $"{spec.File} (sha256 {fileHash})"));
                sheet.Header.Add(("series", $"{s.PointId} / {s.Parameter}    n = {s.N}    detects = {values.Length}    ND = {s.NondetectCount}"));
                sheet.Header.Add(("options", $"future k = {k} (Bonferroni UPLk)"));
                sheet.Header.Add(("generated", DateTime.UtcNow.ToString("yyyy-MM-dd HH:mm 'UTC'", CultureInfo.InvariantCulture)));

                var pct = sheet.AddSection("upper percentiles");
                pct.ColumnsAre("percentile", "value", "reference");
                pct.AddRow($"{coverage * 100:G4}% nonparametric", F(b.PercentileNonparametric), "TG eq. 3-1 (p*n, Excel-style)");
                pct.AddRow("normal", F(b.PercentileNormal), "TG eq. 3-2");
                if (b.LognormalApplicable) pct.AddRow("lognormal", F(b.PercentileLognormal), "TG eq. 3-3");
                if (b.GammaApplicable) pct.AddRow("gamma (MLE)", F(b.PercentileGamma), "TG eq. 3-5");

                var upl = sheet.AddSection("upper prediction limits");
                upl.ColumnsAre("limit", "value", "reference");
                upl.AddRow($"UPL1 normal", F(b.UplNormal1), "TG eq. 3-13");
                upl.AddRow($"UPL{b.FutureK} normal (Bonferroni)", F(b.UplNormalK), "TG eq. 3-18");
                upl.AddRow($"UPL{b.FutureK} mean of k, normal", F(b.UplNormalKMean), "t(1-a) * s * sqrt(1/k + 1/n)");
                if (b.LognormalApplicable) upl.AddRow("UPL1 lognormal", F(b.UplLognormal1), "TG eq. 3-14");
                if (b.GammaApplicable)
                {
                    upl.AddRow("UPL1 gamma WH", F(b.UplGammaWh), "TG eq. 3-15 (cube-root scale)");
                    upl.AddRow("UPL1 gamma HW", F(b.UplGammaHw), "TG eq. 3-16 (fourth-root scale)");
                }
                upl.AddRow("UPL1 nonparametric", F(b.UplNonparametric), "TG eq. 3-17");
                upl.AddRow("UPL1 Chebyshev", F(b.UplChebyshev), "TG section 3.5.4.1; conservative");

                var utl = sheet.AddSection("upper tolerance limits");
                utl.ColumnsAre("limit", "value", "reference");
                utl.AddRow("tolerance factor K", F(b.ToleranceFactorK), "exact noncentral-t (computed, not tabled)");
                utl.AddRow($"UTL{cc * 100:G4}-{coverage * 100:G4} normal", F(b.UtlNormal), "TG eq. 3-6");
                if (b.LognormalApplicable) utl.AddRow($"UTL{cc * 100:G4}-{coverage * 100:G4} lognormal", F(b.UtlLognormal), "TG eq. 3-7");
                if (b.GammaApplicable)
                {
                    utl.AddRow($"UTL gamma WH", F(b.UtlGammaWh), "TG section 3.4.3 (cube-root scale)");
                    utl.AddRow($"UTL gamma HW", F(b.UtlGammaHw), "TG section 3.4.3 (fourth-root scale)");
                }
                utl.AddRow($"UTL nonparametric (order r = {b.UtlNonparametricOrder})", F(b.UtlNonparametric),
                    $"achieved CC = {F(b.UtlAchievedCC)} (TG eq. binomial coverage)");

                var usl = sheet.AddSection("upper simultaneous limits");
                usl.ColumnsAre("limit", "value", "reference");
                usl.AddRow("d2max (for USL)", F(b.D2Max), "Singh (1993) max-MD critical, closed form (Grubbs 1950)");
                usl.AddRow("USL normal", F(b.UslNormal), "TG eq. 3-20");
                if (b.LognormalApplicable) usl.AddRow("USL lognormal", F(b.UslLognormal), "TG eq. 3-21");
                if (b.GammaApplicable)
                {
                    usl.AddRow("USL gamma WH", F(b.UslGammaWh), "TG section 3.6 (cube-root scale)");
                    usl.AddRow("USL gamma HW", F(b.UslGammaHw), "TG section 3.6 (fourth-root scale)");
                }
                usl.AddRow("USL nonparametric (max)", F(b.UslNonparametric), "TG section 3.6; use only on outlier-free single populations");

                BtvNdResult? bn = null;
                if (s.NondetectCount > 0)
                {
                    try
                    {
                        bn = BtvWithNd.Compute(s.Observations, cc, coverage, k);
                        var ndSec = sheet.AddSection("btvs accounting for nondetects (KM estimates)");
                        ndSec.ColumnsAre("limit", "value", "reference");
                        ndSec.AddRow("KM mean / sd", F(bn.KmMean), "TG eq. 4-1..4-3");
                        ndSec.AddRow($"UPL1 normal-KM", F(bn.UplNormal1), "TG eq. 5-1");
                        ndSec.AddRow($"UPL{b.FutureK} normal-KM (Bonferroni)", F(bn.UplNormalK), "TG 3.5.5 on KM estimates");
                        ndSec.AddRow($"UPL{b.FutureK} mean of k, normal-KM", F(bn.UplNormalKMean), "t(1-a) * KM sd * sqrt(1/k + 1/n)");
                        ndSec.AddRow("UPL1 Chebyshev-KM", F(bn.UplChebyshev), "TG eq. 5-2; conservative");
                        if (b.LognormalApplicable)
                        {
                            ndSec.AddRow("percentile normal-KM", F(bn.PercentileNormal), "TG eq. 5-3");
                            ndSec.AddRow("percentile lognormal-KM", F(bn.PercentileLognormal), "TG 5.3.2.2");
                            ndSec.AddRow("UTL95-95 normal-KM", F(bn.UtlNormal), "TG eq. 5-4");
                            ndSec.AddRow("UTL95-95 lognormal-KM", F(bn.UtlLognormal), "TG 5.3.3.2");
                        }
                        if (b.GammaApplicable)
                        {
                            ndSec.AddRow("percentile gamma-KM (chi-square)", F(bn.PercentileGammaChi), "TG 5.3.2.3 chi-square route (what ProUCL prints)");
                            ndSec.AddRow("percentile gamma WH-KM", F(bn.PercentileGammaWh), "WH approximation (cube-root scale)");
                            ndSec.AddRow("percentile gamma HW-KM", F(bn.PercentileGammaHw), "HW approximation (fourth-root scale)");
                            ndSec.AddRow("UTL gamma WH-KM", F(bn.UtlGammaWh), "TG 5.3.3.3 (cube-root scale)");
                            ndSec.AddRow("UTL gamma HW-KM", F(bn.UtlGammaHw), "TG 5.3.3.3 (fourth-root scale)");
                        }
                        ndSec.AddRow($"d2max (for USL, n = {bn.N})", F(bn.D2Max), "Singh (1993) max-MD critical, closed form (Grubbs 1950)");
                        ndSec.AddRow("USL normal-KM", F(bn.UslNormal), "TG 5.3.4.1");
                        if (bn.LognormalApplicable) ndSec.AddRow("USL lognormal-KM", F(bn.UslLognormal), "TG 5.3.4.2");
                        if (bn.GammaApplicable)
                        {
                            ndSec.AddRow("USL gamma WH-KM", F(bn.UslGammaWh), "TG 5.3.4.3 (cube-root scale)");
                            ndSec.AddRow("USL gamma HW-KM", F(bn.UslGammaHw), "TG 5.3.4.3 (fourth-root scale)");
                        }
                        ndSec.AddRow("USL nonparametric (max)", F(bn.UslNonparametric), "TG 5.3.4.4; use only on outlier-free single populations");
                        ndSec.AddNote("KM on transformed scale: detects and NDs (at their DL) are all transformed before the KM (TG 5.3.x). " +
                                      "gamma-KM percentile: chi-square route (TG 5.3.2.3) - ProUCL-consistent within 0.5% (k-hat estimation detail).");
                    }
                    catch (ArgumentException ex) { Warn($"BTV-ND: {ex.Message}"); }
                }

                if (batch is null) Console.Write(sheet.RenderText());
                else batch.WriteSheet(s.PointId, s.Parameter, sheet.RenderText());

                if (batch is not null)
                {
                    var st = Descriptive.Compute(values);
                    string ndPct = s.N > 0 ? (100.0 * s.NondetectCount / s.N).ToString("G4", CultureInfo.InvariantCulture) : "0";
                    batch.AddRow(s.PointId, s.Parameter, s.N.ToString(CultureInfo.InvariantCulture),
                        s.NondetectCount.ToString(CultureInfo.InvariantCulture), ndPct,
                        BatchRun.Num(st.Min), BatchRun.Num(st.Max), BatchRun.Num(st.Median),
                        BatchRun.Num(st.Mean), BatchRun.Num(st.StandardDeviation),
                        BatchRun.Num(bn?.KmMean), BatchRun.Num(bn?.KmSd),
                        BatchRun.Num(b.UplNormal1), BatchRun.Num(b.UtlNormal), BatchRun.Num(b.UslNormal),
                        BatchRun.Num(b.UtlAchievedCC), WarningsCell());
                }
            }
            catch (Exception ex) when (ex is ArgumentException or ArithmeticException or InvalidOperationException)
            {
                Warn($"series skipped: {ex.Message}");
                batch?.AddFailureRow(WarningsCell(), s.PointId, s.Parameter, s.N.ToString(CultureInfo.InvariantCulture),
                    s.NondetectCount.ToString(CultureInfo.InvariantCulture),
                    s.N > 0 ? (100.0 * s.NondetectCount / s.N).ToString("G4", CultureInfo.InvariantCulture) : "0");
                continue;
            }
            series++;
        }
        if (batch is null)
        {
            Console.WriteLine($"({series} series processed.)");
        }
        else
        {
            batch.Flush($"btv {string.Join(" ", args)}", series);
            Console.WriteLine($"({series} series processed; sheets: {batch.SheetsDir}; summary: {batch.SummaryPath})");
        }
        return 0;
    }

    private static int RunOutlier(string[] args)
    {
        double alpha = 0.05;
        int r0 = Outliers.RosnerMaxOutliers;
        string? outDir = null;
        bool bundle = false;
        var rest = new List<string>();
        for (int i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--alpha" when i + 1 < args.Length:
                    alpha = double.Parse(args[++i], CultureInfo.InvariantCulture); break;
                case "--max-outliers" when i + 1 < args.Length:
                    r0 = int.Parse(args[++i], CultureInfo.InvariantCulture); break;
                case "--out" or "-o" when i + 1 < args.Length:
                    outDir = args[++i]; break;
                case "--bundle":
                    bundle = true; break;
                default:
                    rest.Add(args[i]); break;
            }
        }
        var spec = InputSpec.Parse(rest.ToArray());

        BatchRun? batch = outDir is null ? null : new BatchRun(outDir, "outlier", spec.File, bundle);
        batch?.SetHeader("point", "parameter", "n_detects",
            "dixon_low_statistic", "dixon_low_outlier", "dixon_high_statistic", "dixon_high_outlier",
            "rosner_outliers_5pct", "rosner_outliers_1pct", "rosner_first_outlier", "warnings");

        int series = 0;
        foreach (var s in spec.ReadSeries())
        {
            var warns = new List<string>();
            double[] detected = s.DetectedValues();
            var (sheet, summary, buildWarns) =
                OpenUCL.Reports.OutlierSheets.Build(detected, alpha, r0, Version, s.PointId, s.Parameter, s.NondetectCount);
            foreach (string w in buildWarns)
            {
                warns.Add(w);
                Console.Error.WriteLine($"warning: {s.PointId}/{s.Parameter}: {w}");
            }

            if (batch is null) Console.Write(sheet.RenderText());
            else batch.WriteSheet(s.PointId, s.Parameter, sheet.RenderText());

            batch?.AddRow(s.PointId, s.Parameter, detected.Length.ToString(CultureInfo.InvariantCulture),
                summary["dixon_low_statistic"], summary["dixon_low_outlier"],
                summary["dixon_high_statistic"], summary["dixon_high_outlier"],
                summary["rosner_outliers_5pct"], summary["rosner_outliers_1pct"],
                summary["rosner_first_outlier"],
                warns.Count == 0 ? "" : $"{warns.Count}: {warns[0]}");
            series++;
        }
        if (batch is null)
        {
            Console.WriteLine($"({series} series processed.)");
        }
        else
        {
            batch.Flush($"outlier {string.Join(" ", args)}", series);
            Console.WriteLine($"({series} series processed; sheets: {batch.SheetsDir}; summary: {batch.SummaryPath})");
        }
        return 0;
    }

    private static int RunTest1(string[] args)
    {
        double cs = double.NaN, alpha = 0.05;
        bool lowerTail = false;
        string? outDir = null;
        bool bundle = false;
        var rest = new List<string>();
        for (int i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--cs" when i + 1 < args.Length:
                    cs = double.Parse(args[++i], CultureInfo.InvariantCulture); break;
                case "--alpha" when i + 1 < args.Length:
                    alpha = double.Parse(args[++i], CultureInfo.InvariantCulture); break;
                case "--lower":
                    lowerTail = true; break;
                case "--out" or "-o" when i + 1 < args.Length:
                    outDir = args[++i]; break;
                case "--bundle":
                    bundle = true; break;
                default:
                    rest.Add(args[i]); break;
            }
        }
        if (double.IsNaN(cs)) throw new FormatException("--cs <value> (comparison value) is required");
        var spec = InputSpec.Parse(rest.ToArray());

        BatchRun? batch = outDir is null ? null : new BatchRun(outDir, "test1", spec.File, bundle);
        batch?.SetHeader("point", "parameter", "n", "nd", "cs",
            "t_statistic", "t_p_one_sided", "t_reject",
            "sign_statistic", "sign_p_one_sided", "sign_reject",
            "wilcoxon_statistic", "wilcoxon_p_one_sided", "wilcoxon_reject", "warnings");

        int series = 0;
        foreach (var s in spec.ReadSeries())
        {
            var warns = new List<string>();
            double[] detected = s.DetectedValues();
            var sheet = new ReportSheet($"OpenUCL {Version} — ONE-SAMPLE HYPOTHESIS TESTS (alpha = {alpha:G2}, Cs = {cs.ToString("G6", CultureInfo.InvariantCulture)})");
            sheet.Header.Add(("series", $"{s.PointId} / {s.Parameter}    n (detects) = {detected.Length}    ND = {s.NondetectCount}"));
            sheet.Header.Add(("generated", DateTime.UtcNow.ToString("yyyy-MM-dd HH:mm 'UTC'", CultureInfo.InvariantCulture)));

            string tS = "", tP = "", tR = "", sgS = "", sgP = "", sgR = "", wS = "", wP = "", wR = "";
            var sec = sheet.AddSection("one-sample tests");
            sec.ColumnsAre("test", "form", "statistic", "p (one-sided)", "reject H0");
            try
            {
                var t = OneSampleTests.TTest(detected, cs, !lowerTail, alpha);
                sec.AddRow("Student's t", t.TestForm, F(t.Statistic), F(t.PValueOneSided), t.RejectNull ? "yes" : "no");
                tS = F(t.Statistic); tP = F(t.PValueOneSided); tR = t.RejectNull ? "yes" : "no";
            }
            catch (ArgumentException ex) { sec.AddRow("Student's t", "-", "-", "-", $"n/a: {ex.Message}"); warns.Add($"t: {ex.Message}"); }
            try
            {
                var sg = OneSampleTests.SignTest(detected, cs, !lowerTail, alpha);
                sec.AddRow("sign (exact binomial)", sg.TestForm, sg.Statistic.ToString(CultureInfo.InvariantCulture), F(sg.PValueOneSided), sg.RejectNull ? "yes" : "no");
                sgS = sg.Statistic.ToString(CultureInfo.InvariantCulture); sgP = F(sg.PValueOneSided); sgR = sg.RejectNull ? "yes" : "no";
            }
            catch (ArgumentException ex) { sec.AddRow("sign (exact binomial)", "-", "-", "-", $"n/a: {ex.Message}"); warns.Add($"sign: {ex.Message}"); }
            try
            {
                var w = OneSampleTests.WilcoxonSignedRank(detected, cs, !lowerTail, alpha);
                sec.AddRow(w.N <= OneSampleTests.WilcoxonExactMaxN ? "Wilcoxon signed-rank (exact)" : "Wilcoxon signed-rank (normal approx.)", w.TestForm, F(w.Statistic), F(w.PValueOneSided), w.RejectNull ? "yes" : "no");
                wS = F(w.Statistic); wP = F(w.PValueOneSided); wR = w.RejectNull ? "yes" : "no";
            }
            catch (ArgumentException ex) { sec.AddRow("Wilcoxon signed-rank (exact)", "-", "-", "-", $"n/a: {ex.Message}"); warns.Add($"wilcoxon: {ex.Message}"); }
            sec.AddNote($"form 1: HA mean < Cs; form 2: HA mean > Cs. Selected: {(lowerTail ? "form 1" : "form 2")}.");

            if (batch is null) Console.Write(sheet.RenderText());
            else batch.WriteSheet(s.PointId, s.Parameter, sheet.RenderText());

            batch?.AddRow(s.PointId, s.Parameter, detected.Length.ToString(CultureInfo.InvariantCulture),
                s.NondetectCount.ToString(CultureInfo.InvariantCulture), cs.ToString("G6", CultureInfo.InvariantCulture),
                tS, tP, tR, sgS, sgP, sgR, wS, wP, wR,
                warns.Count == 0 ? "" : $"{warns.Count}: {warns[0]}");
            series++;
        }
        if (batch is null)
        {
            Console.WriteLine($"({series} series processed.)");
        }
        else
        {
            batch.Flush($"test1 {string.Join(" ", args)}", series);
            Console.WriteLine($"({series} series processed; sheets: {batch.SheetsDir}; summary: {batch.SummaryPath})");
        }
        return 0;
    }

    private static int RunTest2(string[] args)
    {
        double alpha = 0.05;
        string? groupA = null, groupB = null;
        bool lowerTail = false;
        string? outDir = null;
        bool bundle = false;
        var rest = new List<string>();
        var inputOptionArgs = new List<string>();
        for (int i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--alpha" when i + 1 < args.Length:
                    alpha = double.Parse(args[++i], System.Globalization.CultureInfo.InvariantCulture); break;
                case "--group-a" when i + 1 < args.Length:
                    groupA = args[++i]; break;
                case "--group-b" when i + 1 < args.Length:
                    groupB = args[++i]; break;
                case "--lower":
                    lowerTail = true; break;
                case "--out" or "-o" when i + 1 < args.Length:
                    outDir = args[++i]; break;
                case "--bundle":
                    bundle = true; break;
                // input options: keep option+value pair for InputSpec.Parse (consume the value)
                case "--col-sep" or "--value-sep" or "--value-col" or "--group-col"
                     or "--nd-flag-col" or "--nd-flag-value" or "--dl-col" when i + 1 < args.Length:
                    inputOptionArgs.Add(args[i]); inputOptionArgs.Add(args[++i]); break;
                default:
                    rest.Add(args[i]); break;
            }
        }
        if (rest.Count == 0) throw new FormatException("no input file given");
        var files = rest.Where(a => !a.StartsWith("--")).ToList();
        if (files.Count == 0) throw new FormatException("no input file given");
        if (files.Count > 1 && (groupA is not null || groupB is not null))
            throw new FormatException("provide either one file with --group-col/--group-a/--group-b, or two files without them");
        var optionArgs = rest.Where(a => a.StartsWith("--")).Concat(inputOptionArgs).ToArray();
        BatchRun? batch = outDir is null ? null : new BatchRun(outDir, "test2", files[0], bundle);
        batch?.SetHeader("comparison", "n1", "n2",
            "t_statistic", "t_df", "t_p_one_sided", "t_reject",
            "satterthwaite_df", "satterthwaite_p_one_sided",
            "wmw_z", "wmw_p_one_sided",
            "gehan_z", "gehan_p_one_sided", "tarone_ware_z", "tarone_ware_p_one_sided",
            "f_statistic", "f_p_two_sided", "warnings");

        List<ValueObservation> obsA, obsB;
        string description;
        if (files.Count == 1)
        {
            var spec = InputSpec.Parse(optionArgs.Append(files[0]).ToArray());
            if (spec.GroupColumn is null && spec.ValueColumns.Count == 2 && groupA is null && groupB is null)
            {
                // two-column paired mode: the first selected column vs the second
                var tableOptions = new LongTableReadOptions
                {
                    ColumnSeparator = spec.ColumnSep,
                    HasHeader = !spec.NoHeader,
                    NdFlagColumn = spec.NdFlagColumn,
                    NdFlagValue = spec.NdFlagValue,
                    DetectionLimitColumn = spec.DlColumn,
                };
                var table = LongTableReader.ReadTable(spec.File, tableOptions);
                foreach (string col in spec.ValueColumns)
                    if (table.ColumnIndex(col) < 0)
                        throw new FormatException($"column '{col}' not found in {spec.File}");
                obsA = LongTableReader.ToSeries(table,
                        new SeriesSelection { ValueColumns = new[] { spec.ValueColumns[0] } }, tableOptions)
                    .SelectMany(s => s.Observations).ToList();
                obsB = LongTableReader.ToSeries(table,
                        new SeriesSelection { ValueColumns = new[] { spec.ValueColumns[1] } }, tableOptions)
                    .SelectMany(s => s.Observations).ToList();
                description = $"{spec.File}: column '{spec.ValueColumns[0]}' (n={obsA.Count}) vs " +
                              $"column '{spec.ValueColumns[1]}' (n={obsB.Count})";
            }
            else if (spec.GroupColumn is null || groupA is null || groupB is null)
                throw new FormatException(
                    "single-file modes: --group-col/--group-a/--group-b (grouped two samples), " +
                    "or exactly two --value-col columns (column A vs column B), or two input files");
            else
            {
                var tableOptions = new LongTableReadOptions
            {
                ColumnSeparator = spec.ColumnSep,
                HasHeader = !spec.NoHeader,
                NdFlagColumn = spec.NdFlagColumn,
                NdFlagValue = spec.NdFlagValue,
                DetectionLimitColumn = spec.DlColumn,
            };
            var table = LongTableReader.ReadTable(spec.File, tableOptions);
            var excluded = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            if (spec.NdFlagColumn is not null) excluded.Add(spec.NdFlagColumn);
            if (spec.DlColumn is not null) excluded.Add(spec.DlColumn);
            var valueColumns = spec.ValueColumns.Count > 0 ? spec.ValueColumns
                : table.Columns.Where(c => !excluded.Contains(c) && IsNumericColumn(table, c)).ToList();
            if (valueColumns.Count == 0)
                throw new FormatException("no numeric value column found; use --value-col to select one");
            if (valueColumns.Count > 1)
                throw new FormatException($"multiple value columns ({string.Join(", ", valueColumns)}): use --value-col to select one");

            var series = LongTableReader.ToSeries(table,
                new SeriesSelection
                {
                    ValueColumns = valueColumns,
                    GroupColumn = spec.GroupColumn,
                }, tableOptions).ToList();

            obsA = series.Where(s => string.Equals(s.PointId, groupA, StringComparison.OrdinalIgnoreCase))
                .SelectMany(s => s.Observations).ToList();
            obsB = series.Where(s => string.Equals(s.PointId, groupB, StringComparison.OrdinalIgnoreCase))
                .SelectMany(s => s.Observations).ToList();
            description = $"{spec.File}: {spec.GroupColumn} '{groupA}' (n={obsA.Count}) vs '{groupB}' (n={obsB.Count}), column '{valueColumns[0]}'";
            }
        }
        else
        {
            var fileA = InputSpec.Parse(optionArgs.Append(files[0]).ToArray());
            var fileB = InputSpec.Parse(optionArgs.Append(files[1]).ToArray());
            obsA = fileA.ReadSeries().SelectMany(s => s.Observations).ToList();
            obsB = fileB.ReadSeries().SelectMany(s => s.Observations).ToList();
            description = $"{files[0]} (n={obsA.Count}) vs {files[1]} (n={obsB.Count})";
        }

        double[] sampleA = obsA.Where(o => !o.IsNondetect).Select(o => o.Value).ToArray();
        double[] sampleB = obsB.Where(o => !o.IsNondetect).Select(o => o.Value).ToArray();
        if (sampleA.Length < 2 || sampleB.Length < 2)
            throw new FormatException("each sample needs at least 2 observations");

        var sheet = new ReportSheet($"OpenUCL {Version} — TWO-SAMPLE HYPOTHESIS TESTS (alpha = {alpha:G2})");
        sheet.Header.Add(("samples", description));
        sheet.Header.Add(("generated", DateTime.UtcNow.ToString("yyyy-MM-dd HH:mm 'UTC'", CultureInfo.InvariantCulture)));

        var sec = sheet.AddSection("two-sample tests");
        sec.ColumnsAre("test", "form", "statistic", "df", "p (one-sided)", "reject H0");
        var te = TwoSampleTests.TTestEqualVariance(sampleA, sampleB, !lowerTail, alpha);
        sec.AddRow("Student's t (pooled)", te.TestForm, F(te.Statistic), F(te.DegreesOfFreedom), F(te.PValueOneSided), te.RejectNull ? "yes" : "no");
        var ts = TwoSampleTests.TTestSatterthwaite(sampleA, sampleB, !lowerTail, alpha);
        sec.AddRow("Satterthwaite t", ts.TestForm, F(ts.Statistic), F(ts.DegreesOfFreedom), F(ts.PValueOneSided), ts.RejectNull ? "yes" : "no");
        var w = TwoSampleTests.Wmw(sampleA, sampleB, !lowerTail, alpha);
        sec.AddRow("Wilcoxon-Mann-Whitney", w.TestForm, F(w.Statistic), "normal approx.", F(w.PValueOneSided), w.RejectNull ? "yes" : "no");
        double? gehanZ = null, gehanP = null, twZ = null, twP = null;
        if (obsA.Count(o => o.IsNondetect) > 0 || obsB.Count(o => o.IsNondetect) > 0)
        {
            var ge = CensoredTwoSample.Gehan(obsA, obsB, !lowerTail, alpha);
            sec.AddRow("Gehan (with NDs)", ge.TestForm, F(ge.Statistic), "normal approx.", F(ge.PValueOneSided), ge.RejectNull ? "yes" : "no");
            gehanZ = ge.Statistic; gehanP = ge.PValueOneSided;
            var tw = CensoredTwoSample.TaroneWare(obsA, obsB, !lowerTail, alpha);
            sec.AddRow("Tarone-Ware (with NDs)", tw.TestForm, F(tw.Statistic), "normal approx.", F(tw.PValueOneSided), tw.RejectNull ? "yes" : "no");
            twZ = tw.Statistic; twP = tw.PValueOneSided;
            sec.AddNote("Gehan and Tarone-Ware include the nondetects at their detection limits (TG sections 6.9.2-6.9.3); the normal approximation is unreliable below 10 observations per sample.");
        }
        string fCell = "", fPCell = "";
        try
        {
            var (f, p2, rej, df1, df2) = TwoSampleTests.FTest(sampleA, sampleB, alpha);
            sec.AddRow("F test (variances)", $"HA: variances differ", F(f), $"{df1},{df2}", F(p2), rej ? "yes" : "no");
            fCell = F(f); fPCell = F(p2);
        }
        catch (ArgumentException ex) { sec.AddRow("F test (variances)", "-", "-", "-", $"n/a: {ex.Message}"); }
        sec.AddNote($"form 1: HA sample1 < sample2; form 2: HA sample1 > sample2. Selected: {(lowerTail ? "form 1" : "form 2")}. " +
                    "WMW uses the normal approximation with continuity and tie corrections.");

        if (batch is null) Console.Write(sheet.RenderText());
        else batch.WriteSheet("sample1_vs_sample2", "tests", sheet.RenderText());

        batch?.AddRow(description, sampleA.Length.ToString(CultureInfo.InvariantCulture),
            sampleB.Length.ToString(CultureInfo.InvariantCulture),
            BatchRun.Num(te.Statistic), F(te.DegreesOfFreedom), BatchRun.Num(te.PValueOneSided), te.RejectNull ? "yes" : "no",
            F(ts.DegreesOfFreedom), BatchRun.Num(ts.PValueOneSided),
            BatchRun.Num(w.Statistic), BatchRun.Num(w.PValueOneSided),
            BatchRun.Num(gehanZ), BatchRun.Num(gehanP), BatchRun.Num(twZ), BatchRun.Num(twP),
            fCell, fPCell, "");
        if (batch is not null)
        {
            batch.Flush($"test2 {string.Join(" ", args)}", 1);
            Console.WriteLine($"(1 comparison processed; sheet: {batch.SheetsDir}; summary: {batch.SummaryPath})");
        }
        return 0;
    }

    private static bool IsNumericColumn(LongTable table, string column)
    {
        int col = table.ColumnIndex(column);
        int checked_ = 0;
        for (int row = 0; row < table.RowCount && checked_ < 100; row++)
        {
            if (table.GetDouble(row, col) is not null) return true;
            if (table.GetString(row, col).Trim().Length > 0) checked_++;
        }
        return false;
    }

    private static int RunAnova(string[] args)
    {
        double alpha = 0.05;
        string? groupCol = null, valueCol = null;
        string? outDir = null;
        bool bundle = false;
        var rest = new List<string>();
        for (int i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--alpha" when i + 1 < args.Length:
                    alpha = double.Parse(args[++i], CultureInfo.InvariantCulture); break;
                case "--group-col" when i + 1 < args.Length:
                    groupCol = args[++i]; break;
                case "--value-col" when i + 1 < args.Length:
                    valueCol = args[++i]; break;
                case "--out" or "-o" when i + 1 < args.Length:
                    outDir = args[++i]; break;
                case "--bundle":
                    bundle = true; break;
                default:
                    rest.Add(args[i]); break;
            }
        }
        if (rest.Count == 0) throw new FormatException("no input file given");
        if (groupCol is null) throw new FormatException("--group-col <name> is required for ANOVA");
        var spec = InputSpec.Parse(rest.ToArray());
        var tableOptions = new LongTableReadOptions
        {
            ColumnSeparator = spec.ColumnSep,
            HasHeader = !spec.NoHeader,
            NdFlagColumn = spec.NdFlagColumn,
            NdFlagValue = spec.NdFlagValue,
            DetectionLimitColumn = spec.DlColumn,
        };
        var table = LongTableReader.ReadTable(spec.File, tableOptions);
        var excluded = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        if (spec.NdFlagColumn is not null) excluded.Add(spec.NdFlagColumn);
        if (spec.DlColumn is not null) excluded.Add(spec.DlColumn);
        var valueColumns = spec.ValueColumns.Count > 0 ? spec.ValueColumns
            : table.Columns.Where(c => !excluded.Contains(c) && IsNumericColumn(table, c)).ToList();
        var useCols = valueCol is not null ? new[] { valueCol } : valueColumns.ToArray();

        var groupsData = new List<(string Group, double[] Values)>();
        foreach (var colName in useCols)
        {
            var series = LongTableReader.ToSeries(table,
                new SeriesSelection { ValueColumns = new[] { colName }, GroupColumn = groupCol },
                tableOptions).ToList();
            foreach (var grp in series.GroupBy(s => s.PointId))
            {
                var values = grp.SelectMany(s => s.DetectedValues()).ToArray();
                if (values.Length >= 2)
                    groupsData.Add(($"{grp.Key}", values));
            }
        }
        if (groupsData.Count < 2)
            throw new FormatException("ANOVA requires at least 2 groups with >= 2 detects each");

        var a = Anova.Compute(groupsData.Select(g => g.Values).ToArray(), 1.0 - alpha);
        var sheet = new ReportSheet($"OpenUCL {Version} — ONE-WAY ANOVA / KRUSKAL-WALLIS (alpha = {alpha:G2})");
        sheet.Header.Add(("input", $"{spec.File} — {groupsData.Count} groups, {a.N} observations"));
        sheet.Header.Add(("column(s)", string.Join(", ", useCols)));
        sheet.Header.Add(("generated", DateTime.UtcNow.ToString("yyyy-MM-dd HH:mm 'UTC'", CultureInfo.InvariantCulture)));

        var gs = sheet.AddSection("groups");
        gs.ColumnsAre("group", "n", "mean", "sd");
        foreach (var (g, values) in groupsData)
        {
            double mean = values.Average();
            double sd = Math.Sqrt(values.Sum(v => (v - mean) * (v - mean)) / (values.Length - 1));
            gs.AddRow(Truncate(g, 28), values.Length.ToString(CultureInfo.InvariantCulture),
                F(mean), F(sd));
        }

        var av = sheet.AddSection("one-way anova (classical)");
        av.ColumnsAre("source", "SS", "df", "MS", "F", "p (upper tail)");
        av.AddRow("between groups", F(a.SSBetween), F(a.DfBetween), F(a.SSBetween / a.DfBetween), F(a.F), F(a.PValue));
        av.AddRow("within groups", F(a.SSWithin), F(a.DfWithin), F(a.SSWithin / a.DfWithin), "", "");
        av.AddNote($"H0: all group means are equal; {(a.RejectNull ? $"REJECTED at {alpha:G2} (group means differ)" : $"not rejected at {alpha:G2}")}.");

        var kw = sheet.AddSection("kruskal-wallis (nonparametric)");
        kw.ColumnsAre("statistic", "df", "p (upper tail)", "tie corrected");
        kw.AddRow("H", F(a.KwH), F(a.DfBetween), F(a.KwPValue), "yes");
        kw.AddNote($"H0: all group locations are equal; {(a.KwRejectNull ? $"REJECTED at {alpha:G2}" : $"not rejected at {alpha:G2}")}.");

        BatchRun? batch = outDir is null ? null : new BatchRun(outDir, "anova", spec.File, bundle);
        if (batch is null)
        {
            Console.Write(sheet.RenderText());
        }
        else
        {
            batch.SetHeader("groups", "n_observations", "f", "p_anova", "anova_reject",
                "kw_h", "kw_p", "kw_reject", "warnings");
            batch.WriteSheet(Path.GetFileNameWithoutExtension(spec.File), "anova", sheet.RenderText());
            batch.AddRow(groupsData.Count.ToString(CultureInfo.InvariantCulture),
                a.N.ToString(CultureInfo.InvariantCulture),
                BatchRun.Num(a.F), BatchRun.Num(a.PValue), a.RejectNull ? "yes" : "no",
                BatchRun.Num(a.KwH), BatchRun.Num(a.KwPValue), a.KwRejectNull ? "yes" : "no", "");
            batch.Flush($"anova {string.Join(" ", args)}", 1);
            Console.WriteLine($"(sheet: {batch.SheetsDir}; summary: {batch.SummaryPath})");
        }
        return 0;
    }

    private static int RunTrend(string[] args)
    {
        string? outDir = null;
        bool bundle = false;
        var rest = new List<string>();
        for (int i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--out" or "-o" when i + 1 < args.Length:
                    outDir = args[++i]; break;
                case "--bundle":
                    bundle = true; break;
                default:
                    rest.Add(args[i]); break;
            }
        }

        var spec = InputSpec.Parse(rest.ToArray());
        BatchRun? batch = outDir is null ? null : new BatchRun(outDir, "trend", spec.File, bundle);
        batch?.SetHeader("point", "parameter", "n", "mk_s", "mk_z", "mk_p_two_sided", "trend",
            "theil_sen_slope", "ols_slope", "ols_intercept", "ols_r2", "warnings");

        int series = 0;
        foreach (var s in spec.ReadSeries())
        {
            var warns = new List<string>();
            if (s.N < 4)
            {
                warns.Add("fewer than 4 observations, trend skipped");
                Console.Error.WriteLine($"warning: {s.PointId}/{s.Parameter}: {warns[0]}.");
                batch?.AddRow(s.PointId, s.Parameter, s.N.ToString(CultureInfo.InvariantCulture),
                    "", "", "", "", "", "", "", "", $"{warns.Count}: {warns[0]}");
                continue;
            }
            double[] values = s.Observations.Select(o => o.Value).ToArray();
            var t = Trend.Compute(values);
            var sheet = new ReportSheet($"OpenUCL {Version} — TREND ANALYSIS");
            sheet.Header.Add(("series", $"{s.PointId} / {s.Parameter}    n = {s.N}"));
            sheet.Header.Add(("generated", DateTime.UtcNow.ToString("yyyy-MM-dd HH:mm 'UTC'", CultureInfo.InvariantCulture)));
            sheet.AddSection("notes")
                .AddNote("series order = time order; nondetects enter with their detection limit value.");

            var mk = sheet.AddSection("mann-kendall trend test");
            mk.ColumnsAre("statistic", "value");
            mk.AddRow("S", F(t.MkS));
            mk.AddRow("z (continuity corrected)", F(t.MkZ));
            mk.AddRow("p (two-sided)", F(t.MkPValueTwoSided));
            mk.AddRow("trend", t.MkTrend);

            var slopes = sheet.AddSection("slopes");
            slopes.ColumnsAre("method", "slope", "extra");
            bool senSkipped = double.IsNaN(t.TheilSenSlope);
            if (senSkipped) warns.Add($"Theil-Sen not computed above n = {Trend.TheilSenMaxN}");
            slopes.AddRow("Theil-Sen", F(t.TheilSenSlope),
                senSkipped ? $"not computed above n = {Trend.TheilSenMaxN}" : "median of all pairwise slopes");
            slopes.AddRow("OLS slope", F(t.OlsSlope), $"intercept {F(t.OlsIntercept)}");
            slopes.AddRow("OLS R-squared", F(t.OlsR2), $"slope p (two-sided) = {F(t.OlsSlopePValue)}");

            if (batch is null) Console.Write(sheet.RenderText());
            else batch.WriteSheet(s.PointId, s.Parameter, sheet.RenderText());

            batch?.AddRow(s.PointId, s.Parameter, s.N.ToString(CultureInfo.InvariantCulture),
                BatchRun.Num(t.MkS), BatchRun.Num(t.MkZ), BatchRun.Num(t.MkPValueTwoSided), t.MkTrend,
                BatchRun.Num(t.TheilSenSlope), BatchRun.Num(t.OlsSlope), BatchRun.Num(t.OlsIntercept),
                BatchRun.Num(t.OlsR2), warns.Count == 0 ? "" : $"{warns.Count}: {warns[0]}");
            series++;
        }
        if (batch is null)
        {
            Console.WriteLine($"({series} series processed.)");
        }
        else
        {
            batch.Flush($"trend {string.Join(" ", args)}", series);
            Console.WriteLine($"({series} series processed; sheets: {batch.SheetsDir}; summary: {batch.SummaryPath})");
        }
        return 0;
    }

    private static string F(double? v) => v is double d && !double.IsNaN(d)
        ? d.ToString("G6", CultureInfo.InvariantCulture) : "-";

    private static string Truncate(string s, int max) => s.Length <= max ? s : s[..(max - 1)] + "~";

    private static void PrintUsage()
    {
        Console.WriteLine($"""
            openucl {Version} - open-source reimplementation of ProUCL 5.2 statistical methods
            (not affiliated with or endorsed by the U.S. EPA)

            usage: openucl <command> [arguments] [options]

            commands:
              summary <file>        descriptive statistics for every series
              gof <file>            goodness-of-fit for every series (default: Shapiro-Wilk +
                                    Lilliefors; --gamma for the gamma EDF tests)
              ndstats <file>        estimates with nondetects: DL/2, Kaplan-Meier, LROS, GROS
              ucl <file>            UCL/EPC suite per series with recommendation sheet
              btv <file>            background threshold values (percentiles, UPL, UTL, USL;
                                    adds ND-BTV via KM when nondetects are present)
              outlier <file>        Dixon (n<=25) and Rosner (n>=25) outlier tests
              test1 <file>          one-sample tests vs Cs (t, sign, Wilcoxon), --cs required
              test2 <file>          two-sample tests (t, Satterthwaite, WMW, F): two files, one
                                    file with --group-col/--group-a/--group-b, or one long
                                    file with exactly two --value-col columns (A vs B); adds
                                    Gehan and Tarone-Ware when nondetects are present
              trend <file>          Mann-Kendall, Theil-Sen and OLS trend per series
              anova <file>          one-way ANOVA + Kruskal-Wallis across groups

            input formats:
              packed (default)      one series per row: point, parameter, "v1;v2;..."
              long / xlsx           ProUCL layout: one observation per row (--long, or .xlsx file)

            options:
              --col-sep <char>      column separator (default: auto-detect ';' ',' tab)
              --value-sep <char>    packed value separator (default: auto-detect ';' '|' ',' tab)
              --no-header           the file has no header row
              --long                read the file in long format
              --value-col <name>    long format: value column (repeatable; default: all numeric columns)
              --group-col <name>    long format: group column (one series per group)
              --nd-flag-col <name>  long format: nondetect flag column
              --nd-flag-value <s>   long format: flag value marking nondetects (default ND;
                                    0 for a ProUCL D_ column holding 0/1)
              --dl-col <name>       long format: detection limit column (default: value column holds DL)
              --alpha <x>           gof/ucl: significance level (default 0.05)
              --out <dir>, -o <dir> batch mode for ucl/btv/gof/ndstats/test1/test2/outlier/
                                    trend/anova: per-series sheets in <dir>/<command>/ +
                                    summary CSV and XLSX (<input>_<command>_summary.csv/.xlsx
                                    with run-info header; one row per series or comparison)
              --bundle              with --out: one combined sheet file instead of per-series files
              --boot <n>            ucl: bootstrap runs (default 2000)
              --seed <n>            ucl: bootstrap seed (default 381, printed on sheets)
              --lognormal           gof: test the log-transformed data
              --gamma               gof: gamma EDF tests (A-D and K-S, Appendix A critical values)
              -h, --help            show this help

            examples:
              openucl summary wells.csv --value-sep |
              openucl summary data.xlsx --group-col Well --nd-flag-col C
              openucl gof data.xlsx --value-col TCE --group-col Well --alpha 0.05
            """);
    }
}
