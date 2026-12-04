using System.Text.Json;

namespace FixMyWords.Windows;

public sealed record HistoryEntry(DateTime Time, string Original, string Result, string Command);

/// <summary>Past fixes in a JSON file inside the private folder. Entries older than 30 days go at start.</summary>
public sealed class HistoryStore
{
    private static readonly TimeSpan MaxAge = TimeSpan.FromDays(30);
    private static string FilePath => Path.Combine(PrivateFolder.Path, "history.json");
    private readonly List<HistoryEntry> _entries;

    public HistoryStore()
    {
        var all = Read();
        _entries = all.Where(e => DateTime.UtcNow - e.Time < MaxAge).ToList();
        if (_entries.Count != all.Count) Write(); // rewrite only when something expired
    }

    public IReadOnlyList<HistoryEntry> Entries => _entries;

    public void Add(string original, string result, string command)
    {
        _entries.Add(new HistoryEntry(DateTime.UtcNow, original, result, command));
        Write();
    }

    public void Clear()
    {
        _entries.Clear();
        Write();
    }

    private static List<HistoryEntry> Read()
    {
        try { return JsonSerializer.Deserialize<List<HistoryEntry>>(SecureFile.Read(FilePath) ?? "") ?? new(); }
        catch { return new(); }
    }

    private void Write()
    {
        try { SecureFile.Write(FilePath, JsonSerializer.Serialize(_entries)); }
        catch (Exception e) { Log.Error("history write", e); /* a convenience: never break a fix over it */ }
    }
}
