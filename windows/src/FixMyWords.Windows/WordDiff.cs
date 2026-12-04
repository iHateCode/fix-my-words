using System.Text.RegularExpressions;

namespace FixMyWords.Windows;

public enum DiffKind { Same, Removed, Added }

public sealed record DiffPart(DiffKind Kind, string Text);

/// <summary>Word-by-word changes. The core will provide the real one later.</summary>
public interface IWordDiff
{
    IReadOnlyList<DiffPart> Diff(string original, string result);
}

/// <summary>Simple longest-common-subsequence diff over words and the spaces between them.</summary>
public sealed class SimpleWordDiff : IWordDiff
{
    // Above this many tokens on both sides the table is too big; callers fall back to plain text.
    private const int MaxCells = 4_000_000;

    public IReadOnlyList<DiffPart> Diff(string original, string result)
    {
        var a = Tokenize(original);
        var b = Tokenize(result);
        if ((long)(a.Length + 1) * (b.Length + 1) > MaxCells)
            return new[] { new DiffPart(DiffKind.Added, result) };

        var lcs = new int[a.Length + 1, b.Length + 1];
        for (var i = a.Length - 1; i >= 0; i--)
            for (var j = b.Length - 1; j >= 0; j--)
                lcs[i, j] = a[i] == b[j] ? lcs[i + 1, j + 1] + 1 : Math.Max(lcs[i + 1, j], lcs[i, j + 1]);

        var parts = new List<DiffPart>();
        void Add(DiffKind kind, string text)
        {
            if (parts.Count > 0 && parts[^1].Kind == kind) parts[^1] = parts[^1] with { Text = parts[^1].Text + text };
            else parts.Add(new DiffPart(kind, text));
        }

        int x = 0, y = 0;
        while (x < a.Length && y < b.Length)
        {
            if (a[x] == b[y]) { Add(DiffKind.Same, a[x]); x++; y++; }
            else if (lcs[x + 1, y] >= lcs[x, y + 1]) Add(DiffKind.Removed, a[x++]);
            else Add(DiffKind.Added, b[y++]);
        }
        while (x < a.Length) Add(DiffKind.Removed, a[x++]);
        while (y < b.Length) Add(DiffKind.Added, b[y++]);
        return parts;
    }

    private static string[] Tokenize(string s) => Regex.Split(s, @"(\s+)").Where(t => t.Length > 0).ToArray();
}
