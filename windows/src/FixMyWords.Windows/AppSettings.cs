using System.Text.Json;
using System.Text.Json.Serialization;

namespace FixMyWords.Windows;

/// <summary>Settings, encrypted at rest. The API key is never here; it lives in Credential Manager.</summary>
public sealed class AppSettings
{
    /// <summary>The safe shortcuts from the core, with the WinForms key values the hotkey call needs.</summary>
    public static readonly (string Label, Keys Modifiers, Keys Key)[] Hotkeys = FixMyWords.Core.SafeShortcuts.All
        .Select(s => (s.Label, ToKeys(s.Modifiers), Enum.Parse<Keys>(s.Key))).ToArray();

    /// <summary>
    /// A stored label as something RegisterHotKey can take: it must parse, be safe, and name a real key.
    /// Null otherwise (the caller falls back and logs).
    /// </summary>
    public static (string Label, Keys Modifiers, Keys Key)? Resolve(string? label)
    {
        if (!FixMyWords.Core.Shortcut.TryParse(label, out var s) || !FixMyWords.Core.SafeShortcuts.IsSafe(s!)) return null;
        if (!Enum.TryParse<Keys>(s!.Key, out var key) || !Enum.IsDefined(key)) return null;
        return (s.Label, ToKeys(s.Modifiers), key);
    }

    private static Keys ToKeys(FixMyWords.Core.ShortcutModifiers m) =>
        (m.HasFlag(FixMyWords.Core.ShortcutModifiers.Control) ? Keys.Control : 0) |
        (m.HasFlag(FixMyWords.Core.ShortcutModifiers.Shift) ? Keys.Shift : 0) |
        (m.HasFlag(FixMyWords.Core.ShortcutModifiers.Alt) ? Keys.Alt : 0);

    /// <summary>Opens the command picker.</summary>
    public string Hotkey { get; set; } = Hotkeys[0].Label;

    /// <summary>Command id to shortcut label. A command with a shortcut runs at once, with no picker.</summary>
    public Dictionary<string, string> CommandHotkeys { get; set; } = new();

    /// <summary>Off means nothing is written to the history. Also off when the settings file could not be read.</summary>
    public bool HistoryEnabled { get; set; } = true;

    /// <summary>True once first-run startup registration has run (or Settings has been saved), so turning it off stays off.</summary>
    public bool DidRegisterStartup { get; set; }

    /// <summary>True when a settings file (or set-aside `.bad` file) already existed before this launch (upgrades).</summary>
    [JsonIgnore] public bool LoadedFromExistingFile { get; private set; }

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

    /// <summary>
    /// No file: the defaults. A file that cannot be read is set aside as settings.json.bad, and history stays
    /// off on this and every later launch until the settings are saved again, so a user who turned it off never
    /// has their text stored again without being told (Core.StoredFile.LoadSettings).
    /// </summary>
    public static AppSettings Load()
    {
        var existed = File.Exists(FilePath) || File.Exists(FilePath + ".bad");
        var loaded = FixMyWords.Core.StoredFile.LoadSettings(FilePath, DpapiProtector.Instance, () => new AppSettings(), () =>
        {
            Log.Note("settings", "unreadable now or set aside earlier; history kept off");
            return new AppSettings { HistoryEnabled = false };
        });
        loaded.LoadedFromExistingFile = existed;
        return loaded;
    }

    /// <summary>Written to a temporary file first, then moved over the old one.</summary>
    public void Save() => FixMyWords.Core.StoredFile.Write(FilePath, JsonSerializer.Serialize(this), DpapiProtector.Instance);
}
