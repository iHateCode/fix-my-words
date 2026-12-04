using System.Text.Json;

namespace FixMyWords.Windows;

/// <summary>Settings, encrypted at rest. The API key is never here; it lives in Credential Manager.</summary>
public sealed class AppSettings
{
    /// <summary>The safe shortcuts from the core, with the WinForms key values the hotkey call needs.</summary>
    public static readonly (string Label, Keys Modifiers, Keys Key)[] Hotkeys = FixMyWords.Core.SafeShortcuts.All
        .Select(s => (s.Label, ToKeys(s.Modifiers), Enum.Parse<Keys>(s.Key))).ToArray();

    private static Keys ToKeys(FixMyWords.Core.ShortcutModifiers m) =>
        (m.HasFlag(FixMyWords.Core.ShortcutModifiers.Control) ? Keys.Control : 0) |
        (m.HasFlag(FixMyWords.Core.ShortcutModifiers.Shift) ? Keys.Shift : 0) |
        (m.HasFlag(FixMyWords.Core.ShortcutModifiers.Alt) ? Keys.Alt : 0);

    /// <summary>Opens the command picker.</summary>
    public string Hotkey { get; set; } = Hotkeys[0].Label;

    /// <summary>Command id to shortcut label. A command with a shortcut runs at once, with no picker.</summary>
    public Dictionary<string, string> CommandHotkeys { get; set; } = new();

    /// <summary>Off means nothing is written to the history.</summary>
    public bool HistoryEnabled { get; set; } = true;

    /// <summary>Off by default. On: once a day, ask GitHub whether a newer Windows release exists.</summary>
    public bool CheckForUpdates { get; set; }

    /// <summary>When the last update check ran (UTC).</summary>
    public DateTime LastUpdateCheck { get; set; }

    /// <summary>Empty means the built-in default.</summary>
    public string PrimaryModel { get; set; } = "";
    public string BackupModel { get; set; } = "";

    /// <summary>Thinking level for a model picked from the list; null sends none.</summary>
    public string? PrimaryEffort { get; set; }
    public string? BackupEffort { get; set; }

    private static string FilePath => Path.Combine(PrivateFolder.Path, "settings.json");

    public static AppSettings Load()
    {
        try { return JsonSerializer.Deserialize<AppSettings>(SecureFile.Read(FilePath) ?? "") ?? new(); }
        catch (Exception e) { Log.Error("settings read", e); return new(); }
    }

    public void Save() => SecureFile.Write(FilePath, JsonSerializer.Serialize(this));
}
