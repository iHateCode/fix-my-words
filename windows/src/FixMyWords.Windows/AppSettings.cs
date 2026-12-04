using System.Text.Json;

namespace FixMyWords.Windows;

/// <summary>Settings, encrypted at rest. The API key is never here; it lives in Credential Manager.</summary>
public sealed class AppSettings
{
    public static readonly (string Label, Keys Modifiers, Keys Key)[] Hotkeys =
    {
        // No Ctrl+Alt combinations (AltGr on many keyboards) and no Win key (reserved).
        ("Ctrl+Shift+Space", Keys.Control | Keys.Shift, Keys.Space),
        ("Ctrl+Shift+Y", Keys.Control | Keys.Shift, Keys.Y),
        ("Ctrl+Shift+F6", Keys.Control | Keys.Shift, Keys.F6),
        ("Ctrl+Shift+F7", Keys.Control | Keys.Shift, Keys.F7),
        ("Ctrl+Shift+F8", Keys.Control | Keys.Shift, Keys.F8),
        ("Ctrl+Shift+F9", Keys.Control | Keys.Shift, Keys.F9),
        ("Alt+Shift+Space", Keys.Alt | Keys.Shift, Keys.Space),
        ("Alt+Shift+1", Keys.Alt | Keys.Shift, Keys.D1),
        ("Alt+Shift+2", Keys.Alt | Keys.Shift, Keys.D2),
        ("Alt+Shift+3", Keys.Alt | Keys.Shift, Keys.D3),
        ("Alt+Shift+4", Keys.Alt | Keys.Shift, Keys.D4),
        ("Alt+Shift+5", Keys.Alt | Keys.Shift, Keys.D5),
    };

    /// <summary>Opens the command picker.</summary>
    public string Hotkey { get; set; } = Hotkeys[0].Label;

    /// <summary>Command id to shortcut label. A command with a shortcut runs at once, with no picker.</summary>
    public Dictionary<string, string> CommandHotkeys { get; set; } = new();

    /// <summary>Off means nothing is written to the history.</summary>
    public bool HistoryEnabled { get; set; } = true;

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
        catch { return new(); }
    }

    public void Save() => SecureFile.Write(FilePath, JsonSerializer.Serialize(this));
}
