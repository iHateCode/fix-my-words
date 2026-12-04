using System.Text.Json;
using System.Text.Json.Serialization;

namespace FixMyWords.Core;

public sealed record HistoryEntry
{
    [JsonPropertyName("id")] public Guid Id { get; init; } = Guid.NewGuid();
    [JsonPropertyName("date")] public DateTimeOffset Date { get; init; }
    [JsonPropertyName("commandName")] public string CommandName { get; init; } = "";
    [JsonPropertyName("original")] public string Original { get; init; } = "";
    [JsonPropertyName("result")] public string Result { get; init; } = "";
}

/// Earlier fixes, kept in `history.json` inside the folder given by the shell. Plain JSON: it holds the user's
/// text and never a key. Entries older than 30 days are dropped when the store opens and whenever one is added.
/// The shell should use a per-user folder (for example %LOCALAPPDATA%\FixMyWords) so only that user can read it.
public sealed class HistoryStore
{
    public static readonly TimeSpan Retention = TimeSpan.FromDays(30);

    private readonly string _path;
    private readonly Func<DateTimeOffset> _now;
    private List<HistoryEntry> _entries = new();

    /// When false, Add does nothing. Saved entries stay until Clear. The shell remembers this setting.
    public bool IsEnabled { get; set; } = true;

    /// Newest first.
    public IReadOnlyList<HistoryEntry> Entries => _entries;

    public HistoryStore(string directory, Func<DateTimeOffset>? now = null)
    {
        Directory.CreateDirectory(directory);
        _path = Path.Combine(directory, "history.json");
        _now = now ?? (() => DateTimeOffset.UtcNow);
        try { _entries = JsonSerializer.Deserialize<List<HistoryEntry>>(File.ReadAllText(_path)) ?? new(); }
        catch (Exception e) when (e is IOException or JsonException or UnauthorizedAccessException) { }
        Prune();
    }

    public void Add(string original, string result, string commandName)
    {
        if (!IsEnabled) return;
        _entries.Insert(0, new HistoryEntry { Date = _now(), CommandName = commandName, Original = original, Result = result });
        Prune();
        Write();
    }

    public void Clear() { _entries = new(); Write(); }

    /// Case-insensitive search in the original and the fixed text.
    public IReadOnlyList<HistoryEntry> Search(string query) =>
        query.Length == 0
            ? _entries
            : _entries.Where(e => e.Original.Contains(query, StringComparison.CurrentCultureIgnoreCase)
                               || e.Result.Contains(query, StringComparison.CurrentCultureIgnoreCase)).ToList();

    private void Prune() => _entries.RemoveAll(e => e.Date < _now() - Retention);

    private void Write()
    {
        try { CommandStore.WriteAtomic(_path, JsonSerializer.Serialize(_entries)); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }   // history is best effort
    }
}
