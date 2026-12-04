using System.Text.RegularExpressions;

namespace FixMyWords.Core;

/// <summary>
/// Decides whether text typed into a model box may be written to the log or to a bug report.
/// The box is free text, so a key or a note could be in it: only something shaped like a model id (provider/name)
/// is shown, anything else becomes "(custom)".
/// </summary>
public static partial class ModelIdCheck
{
    public const int MaxLength = 64;

    [GeneratedRegex(@"^[a-z0-9][a-z0-9._-]*/[a-z0-9][a-z0-9._:-]*$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex Shape();

    /// <summary>The id itself when it looks like a model id, "(default)" when empty, otherwise "(custom)".</summary>
    public static string ForLog(string? id)
    {
        var text = id?.Trim() ?? "";
        if (text.Length == 0) return "(default)";
        if (text.Length > MaxLength || text.StartsWith("sk-", StringComparison.OrdinalIgnoreCase)) return "(custom)";
        return Shape().IsMatch(text) ? text : "(custom)";
    }
}
