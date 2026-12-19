using OpenUCL.Data;
using Xunit;

namespace OpenUCL.Tests;

public class LongTableReaderTests
{
    private static string TestData(string name) =>
        Path.Combine(AppContext.BaseDirectory, "TestData", name);

    [Fact]
    public void Reads_long_csv_with_group_and_nd_flag()
    {
        var table = LongTableReader.ReadTable(TestData("long-sample.csv"));
        Assert.Equal(5, table.Columns.Count);
        Assert.Equal(9, table.RowCount);

        var series = LongTableReader.ToSeries(table,
            new SeriesSelection { ValueColumns = new[] { "TCE" }, GroupColumn = "Well" },
            new LongTableReadOptions { NdFlagColumn = "C" }).ToList();

        Assert.Equal(2, series.Count);
        var mw1 = series[0];
        Assert.Equal("MW-1", mw1.PointId);
        Assert.Equal("TCE", mw1.Parameter);
        Assert.Equal(5, mw1.N);
        Assert.Equal(1, mw1.NondetectCount);
        Assert.True(mw1.Observations[1].IsNondetect);
        Assert.Equal(0.5, mw1.Observations[1].Value, 12); // ProUCL convention: value column holds DL
    }

    [Fact]
    public void Detection_limit_column_overrides_value_column_for_nds()
    {
        var table = LongTableReader.ReadTable(TestData("long-sample.csv"));
        var options = new LongTableReadOptions { NdFlagColumn = "C", DetectionLimitColumn = "DL" };
        var series = LongTableReader.ToSeries(table,
            new SeriesSelection { ValueColumns = new[] { "TCE" }, GroupColumn = "Well" }, options).ToList();

        var mw1 = series[0];
        Assert.True(mw1.Observations[1].IsNondetect);
        Assert.Equal(0.25, mw1.Observations[1].Value, 12); // explicit DL column wins
    }

    [Fact]
    public void Multiple_value_columns_and_missing_cells()
    {
        var table = LongTableReader.ReadTable(TestData("long-sample.csv"));
        var series = LongTableReader.ToSeries(table,
            new SeriesSelection { ValueColumns = new[] { "TCE", "PCE" }, GroupColumn = "Well" },
            new LongTableReadOptions { NdFlagColumn = "C" }).ToList();

        Assert.Equal(4, series.Count);
        var pce = series.Single(s => s.Parameter == "PCE" && s.PointId == "MW-1");
        Assert.Equal(4, pce.N);       // one empty PCE cell is missing
        Assert.Equal(1, pce.SkippedTokens);
    }

    [Fact]
    public void Reads_xlsx_built_at_runtime()
    {
        string path = Path.Combine(Path.GetTempPath(), $"openucl-test-{Guid.NewGuid():N}.xlsx");
        try
        {
            var rows = new List<dynamic>
            {
                new Dictionary<string, object> { ["Well"] = "MW-1", ["TCE"] = 1.2, ["C"] = "" },
                new Dictionary<string, object> { ["Well"] = "MW-1", ["TCE"] = 0.5, ["C"] = "ND" },
                new Dictionary<string, object> { ["Well"] = "MW-2", ["TCE"] = 2.5, ["C"] = "" },
            };
            MiniExcelLibs.MiniExcel.SaveAs(path, rows);

            var table = LongTableReader.ReadTable(path);
            Assert.Equal(new[] { "Well", "TCE", "C" }, table.Columns.ToArray());
            var series = LongTableReader.ToSeries(table,
                new SeriesSelection { ValueColumns = new[] { "TCE" }, GroupColumn = "Well" },
                new LongTableReadOptions { NdFlagColumn = "C" }).ToList();

            Assert.Equal(2, series.Count);
            Assert.Equal(2, series[0].N);
            Assert.True(series[0].Observations[1].IsNondetect);
            Assert.Equal(0.5, series[0].Observations[1].Value, 12);
            Assert.Equal("MW-2", series[1].PointId);
        }
        finally
        {
            File.Delete(path);
        }
    }

    private static SeriesRecord ReadFlagged(string column, string? ndValue, params object?[] flags)
    {
        var table = new LongTable(new[] { "X", column },
            flags.Select((f, i) => new object?[] { i + 1.0, f }).ToArray());
        return LongTableReader.ToSeries(table, new SeriesSelection { ValueColumns = new[] { "X" } },
            new LongTableReadOptions { NdFlagColumn = column, NdFlagValue = ndValue }).Single();
    }

    [Fact]
    public void Nd_flag_value_defaults_to_the_column_convention()
    {
        // ProUCL status column: 0 = nondetect, 1 = detect.
        var proucl = ReadFlagged("D_X", null, 0.0, 1.0, 0.0);
        Assert.Equal(new[] { true, false, true }, proucl.Observations.Select(o => o.IsNondetect));
        Assert.Equal(0, ReadFlagged("d_x", null, 1.0, 1.0).NondetectCount);
        Assert.Equal(1, ReadFlagged("C", null, "nd", "det", null).NondetectCount);
        Assert.Equal(0, ReadFlagged("C", null, null, null).NondetectCount);
        // An explicit value always wins.
        Assert.Equal(1, ReadFlagged("D_X", "1", 0.0, 1.0, 0.0).NondetectCount);
        Assert.Equal(0, ReadFlagged("C", "ND", "det", "det").NondetectCount);
    }

    [Fact]
    public void Nd_flag_column_of_unknown_meaning_is_rejected()
    {
        // 0/1 outside a D_ column may mean the opposite (1 = censored).
        var ex = Assert.Throws<FormatException>(() => ReadFlagged("Censored", null, 0.0, 1.0));
        Assert.Contains("--nd-flag-value", ex.Message);
        Assert.Throws<FormatException>(() => ReadFlagged("C", null, "U", "det"));
        Assert.Throws<FormatException>(() => ReadFlagged("D_X", null, 0.0, 1.0, 2.0));
    }

    [Fact]
    public void Unknown_column_throws_with_available_names()
    {
        var table = LongTableReader.ReadTable(TestData("long-sample.csv"));
        var ex = Assert.Throws<FormatException>(() =>
            LongTableReader.ToSeries(table,
                new SeriesSelection { ValueColumns = new[] { "NOT_THERE" } },
                new LongTableReadOptions()).ToList());
        Assert.Contains("NOT_THERE", ex.Message);
        Assert.Contains("Well", ex.Message);
    }
}
