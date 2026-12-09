using System.Reflection;

namespace FixMyWords.Windows;

/// <summary>Loads the embedded multi-size Fix My Words icon for the system tray and dialog windows.</summary>
public static class TrayIcon
{
    private const string ResourceName = "FixMyWords.ico";

    /// <summary>Shared multi-size app icon for window title bars and Alt+Tab.</summary>
    public static Icon AppIcon { get; } = Load(null);

    /// <summary>Creates a DPI-matched icon for the system tray.</summary>
    public static Icon Create() => Load(SystemInformation.SmallIconSize);

    private static Icon Load(Size? size)
    {
        using var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(ResourceName)
            ?? throw new InvalidOperationException($"Missing embedded icon resource '{ResourceName}'.");
        return size is { } s ? new Icon(stream, s) : new Icon(stream);
    }
}
