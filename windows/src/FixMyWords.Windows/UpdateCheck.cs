using System.Text.Json;
using System.Text.RegularExpressions;

namespace FixMyWords.Windows;

/// <summary>
/// Optional, off by default. Asks the public GitHub releases list once a day whether a newer Windows release
/// exists. Sends no key and no personal data (a plain GET with a fixed User-Agent). Downloads and installs nothing.
/// </summary>
public static partial class UpdateCheck
{
    public const string ReleasesUrl = "https://api.github.com/repos/iHateCode/fix-my-words/releases?per_page=15";
    private const string PagePrefix = "https://github.com/iHateCode/fix-my-words/";
    public static readonly TimeSpan Every = TimeSpan.FromDays(1);

    [GeneratedRegex(@"\d+(\.\d+){1,3}")]
    private static partial Regex VersionPattern();

    /// <summary>The page of the newest Windows release if it is newer than <paramref name="current"/>, else null. Never throws.</summary>
    public static async Task<string?> NewerReleaseAsync(HttpClient http, Version current, CancellationToken ct = default)
    {
        try
        {
            using var request = new HttpRequestMessage(HttpMethod.Get, ReleasesUrl);
            request.Headers.UserAgent.ParseAdd("FixMyWords-Windows-UpdateCheck");
            request.Headers.Accept.ParseAdd("application/vnd.github+json");
            using var cts = CancellationTokenSource.CreateLinkedTokenSource(ct);
            cts.CancelAfter(TimeSpan.FromSeconds(15));
            using var response = await http.SendAsync(request, cts.Token);
            if (!response.IsSuccessStatusCode) return null;
            return Newer(await response.Content.ReadAsStringAsync(cts.Token), current);
        }
        catch (Exception e) { Log.Error("update check", e); return null; }
    }

    /// <summary>
    /// Releases are taken as Windows releases when the tag or name contains "windows" (for example "windows-v1.1.0").
    /// Drafts and pre-releases are skipped. The link must stay inside this project's GitHub pages.
    /// </summary>
    internal static string? Newer(string json, Version current)
    {
        using var doc = JsonDocument.Parse(json);
        Version? best = null;
        string? bestUrl = null;
        foreach (var r in doc.RootElement.EnumerateArray())
        {
            if (r.GetProperty("draft").GetBoolean() || r.GetProperty("prerelease").GetBoolean()) continue;
            var tag = r.GetProperty("tag_name").GetString() ?? "";
            var name = r.TryGetProperty("name", out var n) ? n.GetString() ?? "" : "";
            if (!tag.Contains("windows", StringComparison.OrdinalIgnoreCase) && !name.Contains("windows", StringComparison.OrdinalIgnoreCase)) continue;
            var match = VersionPattern().Match(tag);
            if (!match.Success || !Version.TryParse(match.Value, out var version)) continue;
            var url = r.GetProperty("html_url").GetString() ?? "";
            if (!url.StartsWith(PagePrefix, StringComparison.Ordinal)) continue;
            if (best is null || version > best) { best = version; bestUrl = url; }
        }
        return best is not null && best > current ? bestUrl : null;
    }
}
