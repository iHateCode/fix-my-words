using System.Globalization;
using System.Text.RegularExpressions;

namespace FixMyWords.Core;

public enum DiffKind { Same, Removed, Added }

public sealed record DiffSpan(DiffKind Kind, string Text);

/// Word-by-word diff. Splits into words and the whitespace between them, so spacing survives, then diffs the tokens
/// with Myers' algorithm. The Mac app uses Swift's own `difference(from:)`; both give a shortest edit script, but when
/// several shortest scripts exist they can pick different ones (about 1 random input in 10 in the tests; see
/// SwiftDiffTieTests). Removed spans come before added spans at the same place.
public static class WordDiff
{
    /// Selections longer than this (in characters) skip the highlighted view and show the plain result.
    public const int MaxHighlightLength = 20_000;

    /// Edit distance above which the middle part is shown as one removed span and one added span.
    private const int MaxEdits = 2_000;

    public static int CharacterCount(string s) => new StringInfo(s).LengthInTextElements;

    public static IReadOnlyList<DiffSpan> Spans(string oldText, string newText)
    {
        var a = Tokens(oldText);
        var b = Tokens(newText);

        // Common start and end need no search.
        var pre = 0;
        while (pre < a.Count && pre < b.Count && a[pre] == b[pre]) pre++;
        var suf = 0;
        while (suf < a.Count - pre && suf < b.Count - pre && a[a.Count - 1 - suf] == b[b.Count - 1 - suf]) suf++;

        var spans = new List<DiffSpan>();
        for (var i = 0; i < pre; i++) spans.Add(new DiffSpan(DiffKind.Same, a[i]));
        var midA = a.GetRange(pre, a.Count - pre - suf);
        var midB = b.GetRange(pre, b.Count - pre - suf);
        spans.AddRange(DiffMiddle(midA, midB));
        for (var i = a.Count - suf; i < a.Count; i++) spans.Add(new DiffSpan(DiffKind.Same, a[i]));
        return Merge(spans);
    }

    internal static List<string> Tokens(string s) =>
        Regex.Matches(s, @"\s+|\S+").Select(m => m.Value).ToList();

    private static IEnumerable<DiffSpan> DiffMiddle(List<string> a, List<string> b)
    {
        if (a.Count == 0 && b.Count == 0) yield break;
        var script = Myers(a, b);
        if (script is null)
        {
            foreach (var t in a) yield return new DiffSpan(DiffKind.Removed, t);
            foreach (var t in b) yield return new DiffSpan(DiffKind.Added, t);
            yield break;
        }
        var (removed, added) = script.Value;
        int i = 0, j = 0;
        while (i < a.Count || j < b.Count)
        {
            if (i < a.Count && removed.Contains(i)) { yield return new DiffSpan(DiffKind.Removed, a[i]); i++; }
            else if (j < b.Count && added.Contains(j)) { yield return new DiffSpan(DiffKind.Added, b[j]); j++; }
            else { yield return new DiffSpan(DiffKind.Same, b[j]); i++; j++; }
        }
    }

    /// Returns the indexes removed from `a` and added from `b`, or null when more than MaxEdits edits are needed.
    private static (HashSet<int>, HashSet<int>)? Myers(List<string> a, List<string> b)
    {
        int n = a.Count, m = b.Count, max = Math.Min(n + m, MaxEdits);
        var offset = max + 1;
        var v = new int[2 * max + 3];
        var trace = new List<int[]>();
        for (var d = 0; d <= max; d++)
        {
            trace.Add((int[])v.Clone());
            for (var k = -d; k <= d; k += 2)
            {
                int x = (k == -d || (k != d && v[offset + k - 1] < v[offset + k + 1]))
                    ? v[offset + k + 1] : v[offset + k - 1] + 1;
                var y = x - k;
                while (x < n && y < m && a[x] == b[y]) { x++; y++; }
                v[offset + k] = x;
                if (x >= n && y >= m) return Backtrack(trace, n, m, d, offset);
            }
        }
        return null;
    }

    private static (HashSet<int>, HashSet<int>) Backtrack(List<int[]> trace, int n, int m, int d, int offset)
    {
        var removed = new HashSet<int>();
        var added = new HashSet<int>();
        int x = n, y = m;
        for (var step = d; step > 0; step--)
        {
            var v = trace[step];
            var k = x - y;
            var prevK = (k == -step || (k != step && v[offset + k - 1] < v[offset + k + 1])) ? k + 1 : k - 1;
            var prevX = v[offset + prevK];
            var prevY = prevX - prevK;
            while (x > prevX && y > prevY) { x--; y--; }
            if (x == prevX) added.Add(prevY); else removed.Add(prevX);
            x = prevX; y = prevY;
        }
        return (removed, added);
    }

    private static List<DiffSpan> Merge(List<DiffSpan> spans)
    {
        var output = new List<DiffSpan>();
        foreach (var span in spans)
        {
            if (output.Count > 0 && output[^1].Kind == span.Kind)
                output[^1] = new DiffSpan(span.Kind, output[^1].Text + span.Text);
            else output.Add(span);
        }
        return output;
    }
}
