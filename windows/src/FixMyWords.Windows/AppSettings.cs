using System.Text.Json;

namespace FixMyWords.Windows;

/// <summary>Non-secret settings. The API key is never here; it lives in Credential Manager.</summary>
public sealed class AppSettings
{
    public static readonly (string Label, Keys Modifiers, Keys Key)[] Hotkeys =
    {
        // No Ctrl+Alt combinations (AltGr on many keyboards) and no Win key (reserved).
        ("Ctrl+Shift+Space", Keys.Control | Keys.Shift, Keys.Space),
        ("Ctrl+Shift+Y", Keys.Control | Keys.Shift, Keys.Y),
        ("Ctrl+Shift+F8", Keys.Control | Keys.Shift, Keys.F8),
        ("Alt+Shift+Space", Keys.Alt | Keys.Shift, Keys.Space),
    };

    public string Hotkey { get; set; } = Hotkeys[0].Label;
    public string BackupModel { get; set; } = "";

    private static string FilePath => Path.Combine(PrivateFolder.Path, "settings.json");

    public static AppSettings Load()
    {
        try { return JsonSerializer.Deserialize<AppSettings>(SecureFile.Read(FilePath) ?? "") ?? new(); }
        catch { return new(); }
    }

    public void Save() => SecureFile.Write(FilePath, JsonSerializer.Serialize(this));
}
