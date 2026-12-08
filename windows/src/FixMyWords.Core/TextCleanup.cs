namespace FixMyWords.Core;

/// A selection split into leading whitespace, the text to fix, and trailing whitespace.
public sealed record Edges(string Lead, string Core, string Trail);

/// Clean-up of the model's answer. Ported from the Mac app's PromptBuilder.
public static class TextCleanup
{
    private static readonly (string Open, string Close)[] Wrappers =
        { ("<text>", "</text>"), ("\"", "\""), ("“", "”"), ("```", "```") };

    /// Removes wrappers models add despite instructions. Applied once, to the finished answer.
    public static string Clean(string answer)
    {
        var s = answer.Trim();
        foreach (var (open, close) in Wrappers)
        {
            if (s.StartsWith(open, StringComparison.Ordinal) && s.EndsWith(close, StringComparison.Ordinal)
                && s.Length > open.Length + close.Length)
            {
                s = s.Substring(open.Length, s.Length - open.Length - close.Length).Trim();
            }
        }
        return s;
    }

    /// True when there is nothing to fix: no text, or only whitespace (spaces, tabs, line breaks and the other
    /// Unicode whitespace). Matches the Mac, which trims `.whitespacesAndNewlines` and refuses what is left empty.
    /// That set is .NET's whitespace plus the zero-width space (U+200B), checked on macOS on 2026-12-08.
    public static bool IsBlank([System.Diagnostics.CodeAnalysis.NotNullWhen(false)] string? s) => s is null || s.All(c => char.IsWhiteSpace(c) || c == '\u200B');

    public static Edges SplitEdges(string s)
    {
        var start = 0;
        while (start < s.Length && char.IsWhiteSpace(s[start])) start++;
        var end = s.Length;
        while (end > start && char.IsWhiteSpace(s[end - 1])) end--;
        return new Edges(s[..start], s[start..end], s[end..]);
    }

    /// Cleans the answer, unless the original text itself started with a wrapper: then only trims it.
    public static string CleanIfSafe(string answer, string originalCore)
    {
        var wrapped = new[] { "<text>", "\"", "“", "```" }.Any(w => originalCore.StartsWith(w, StringComparison.Ordinal));
        var cleaned = wrapped ? answer.Trim() : Clean(answer);
        return StraightenQuotes(cleaned, originalCore);
    }

    /// Models still write curly quotes despite the prompt. If the user's text had none,
    /// swap them for straight ones so the diff doesn't mark every apostrophe as a change.
    public static string StraightenQuotes(string answer, string original)
    {
        if (original.IndexOfAny(Curly) >= 0) return answer;
        return string.Create(answer.Length, answer, (span, src) =>
        {
            for (var i = 0; i < src.Length; i++)
                span[i] = src[i] switch { '‘' or '’' => '\'', '“' or '”' => '"', var c => c };
        });
    }

    private static readonly char[] Curly = { '‘', '’', '“', '”' };
}
