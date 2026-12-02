using System.Globalization;
using OpenUCL.Core;

namespace OpenUCL.Data;

public sealed class PackedSeriesReadOptions
{
    /// <summary>Separator between columns of a line. Null (default) = auto-detect from the first line.</summary>
    public char? ColumnSeparator { get; init; }

    /// <summary>
    /// Separator between values packed inside the values cell.
    /// Null (default) = auto-detect per row among ';' '|' ',' tab.
    /// </summary>
    public char? ValueSeparator { get; init; }

    /// <summary>When true (default) the first non-empty line is treated as a header and ignored.</summary>
    public bool HasHeader { get; init; } = true;
}

/// <summary>
/// Streams series from a packed series file (one series per row:
/// point id, parameter, packed value list — see docs/format-packed.md).
/// Only one series is materialised at a time, so the file size is bounded by
/// disk space, not RAM.
/// </summary>
public static class PackedSeriesReader
{
    private static readonly char[] AutoDetectSeparators = { ';', '|', ',', '\t' };
    private static readonly char[] TrimChars = { '"', ' ' };

    public static IEnumerable<SeriesRecord> ReadFile(string path, PackedSeriesReadOptions? options = null)
    {
        var opts = options ?? new PackedSeriesReadOptions();
        using var reader = new StreamReader(path);
        string? line;
        int lineNumber = 0;
        char? columnSep = opts.ColumnSeparator;
        while ((line = reader.ReadLine()) is not null)
        {
            lineNumber++;
            if (string.IsNullOrWhiteSpace(line)) continue;
            columnSep ??= DetectColumnSeparator(line);
            if (opts.HasHeader && lineNumber == 1) continue;

            SeriesRecord record;
            try
            {
                var fields = SplitCsvLine(line, columnSep.Value);
                if (fields.Length < 3)
                    throw new FormatException($"expected at least 3 columns, found {fields.Length}");
                record = ParseRow(fields, opts);
            }
            catch (Exception ex) when (ex is FormatException or OverflowException)
            {
                throw new FormatException(
                    $"{Path.GetFileName(path)}, line {lineNumber}: {ex.Message}", ex);
            }
            yield return record;
        }
    }

    public static SeriesRecord ParseRow(string[] fields, PackedSeriesReadOptions options)
    {
        string pointId = Unquote(fields[0]).Trim();
        string parameter = Unquote(fields[1]).Trim();
        if (pointId.Length == 0) throw new FormatException("empty point id (column 1)");
        if (parameter.Length == 0) throw new FormatException("empty parameter (column 2)");

        char valueSep = options.ValueSeparator ?? DetectValueSeparator(fields[2]);
        var (observations, skipped) = ParseValues(fields[2], valueSep);
        return new SeriesRecord(pointId, parameter, observations, skipped);
    }

    /// <summary>
    /// Column separator of a CSV line (header or first record): the candidate
    /// (';', ',', tab) giving the most fields outside quotes, ';' on ties.
    /// '|' is left out: it is the recommended packed VALUE separator.
    /// </summary>
    internal static char DetectColumnSeparator(string line)
    {
        char best = ';';
        int bestFields = 1;
        foreach (char candidate in new[] { ';', ',', '\t' })
        {
            int fields = SplitCsvLine(line, candidate).Length;
            if (fields > bestFields) { best = candidate; bestFields = fields; }
        }
        return best;
    }

    /// <summary>
    /// Value separator of a packed cell: the most frequent candidate whose split
    /// gives only numbers, '<'-nondetects or missing markers. ',' is tried last
    /// because it is also the decimal comma: "1,2;0,8" splits on ';' (before
    /// this check ',' won on count and the cell failed on "2;0", audit [W7]).
    /// A lone "1,5" stays ambiguous and splits on ','.
    /// </summary>
    private static char DetectValueSeparator(string cell)
    {
        var ranked = AutoDetectSeparators.Where(c => c != ',')
            .Select(c => (Sep: c, Count: cell.Count(x => x == c)))
            .Where(t => t.Count > 0)
            .OrderByDescending(t => t.Count)
            .Select(t => t.Sep).ToList();
        if (cell.Contains(',')) ranked.Add(',');
        foreach (char sep in ranked)
            if (cell.Split(sep).All(TokenParses)) return sep;
        return ranked.Count > 0 ? ranked[0] : ';';
    }

    private static bool TokenParses(string raw)
    {
        var token = raw.Trim().Trim('"').Trim();
        if (token.Length == 0 || IsMissingMarker(token)) return true;
        if (token[0] == '<') token = token[1..];
        return double.TryParse(token, NumberStyles.Float, CultureInfo.InvariantCulture, out _)
            || double.TryParse(token.Replace(',', '.'), NumberStyles.Float, CultureInfo.InvariantCulture, out _);
    }

    private static (List<ValueObservation> Observations, int Skipped) ParseValues(string cell, char separator)
    {
        var observations = new List<ValueObservation>();
        int skipped = 0;
        foreach (var raw in cell.Split(separator))
        {
            var token = raw.Trim().Trim('"').Trim();
            if (token.Length == 0 || IsMissingMarker(token)) { skipped++; continue; }

            if (token[0] == '<')
            {
                double dl = ParseDouble(token[1..]);
                observations.Add(ValueObservation.Nondetect(dl));
            }
            else
            {
                observations.Add(ValueObservation.Detect(ParseDouble(token)));
            }
        }
        return (observations, skipped);
    }

    private static bool IsMissingMarker(string token) =>
        token.Equals("NA", StringComparison.OrdinalIgnoreCase) ||
        token.Equals("ND", StringComparison.OrdinalIgnoreCase) ||
        token.Equals("NaN", StringComparison.OrdinalIgnoreCase);

    private static double ParseDouble(string token)
    {
        // Invariant '.' first; then accept ',' as decimal separator.
        if (double.TryParse(token, NumberStyles.Float, CultureInfo.InvariantCulture, out double v))
            return v;
        if (double.TryParse(token.Replace(',', '.'), NumberStyles.Float, CultureInfo.InvariantCulture, out v))
            return v;
        throw new FormatException($"'{token}' is not a valid number");
    }

    private static string Unquote(string field) => field.Trim().Trim(TrimChars);

    /// <summary>Splits one CSV line honoring double-quote delimited fields ("a;b" counts as one field, "" escapes a quote).</summary>
    internal static string[] SplitCsvLine(string line, char separator)
    {
        var fields = new List<string>(8);
        var sb = new System.Text.StringBuilder();
        bool inQuotes = false;
        for (int i = 0; i < line.Length; i++)
        {
            char c = line[i];
            if (inQuotes)
            {
                if (c == '"')
                {
                    if (i + 1 < line.Length && line[i + 1] == '"') { sb.Append('"'); i++; }
                    else inQuotes = false;
                }
                else sb.Append(c);
            }
            else if (c == '"') inQuotes = true;
            else if (c == separator) { fields.Add(sb.ToString()); sb.Clear(); }
            else sb.Append(c);
        }
        fields.Add(sb.ToString());
        return fields.ToArray();
    }
}
