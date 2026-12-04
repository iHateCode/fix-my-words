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

/// Earlier fixes, kept in `history.json` inside the folder given by the shell. The file holds the user's text
/// and never a key; `protector` decides how it is stored (the Windows app encrypts it for the signed-in user).
/// Entries older than 30 days are hidden at once and removed from the file the next time one is added, as on
/// the Mac. A file that cannot be read is set aside as `history.json.bad`, never overwritten.
public sealed class HistoryStore
{
    public static readonly TimeSpan Retention = TimeSpan.FromDays(30);

    private readonly string _path;
    private readonly IFileProtector _protector;
    private readonly Func<DateTimeOffset> _now;
    private List<HistoryEntry> _entries;

    /// When false, Add does nothing. Saved entries stay until Clear. The shell remembers this setting.
    public bool IsEnabled { get; set; } = true;

    /// Newest first, none older than 30 days, even when the app has run for weeks.
    public IReadOnlyList<HistoryEntry> Entries { get { Prune(); return _entries; } }

    public HistoryStore(string directory, IFileProtector protector, Func<DateTimeOffset>? now = null)
    {
        Directory.CreateDirectory(directory);
        _path = Path.Combine(directory, "history.json");
        _protector = protector;
        _now = now ?? (() => DateTimeOffset.UtcNow);
        _entries = StoredFile.LoadJson(_path, protector, () => new List<HistoryEntry>(), () => new List<HistoryEntry>());
        _entries.RemoveAll(e => e is null);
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
            ? Entries
            : Entries.Where(e => e.Original.Contains(query, StringComparison.CurrentCultureIgnoreCase)
                              || e.Result.Contains(query, StringComparison.CurrentCultureIgnoreCase)).ToList();

    private void Prune() => _entries.RemoveAll(e => e.Date < _now() - Retention);

    private void Write()
    {
        try { StoredFile.Write(_path, JsonSerializer.Serialize(_entries), _protector); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }   // history is best effort
    }
}
