using Microsoft.Win32;

namespace FixMyWords.Windows;

/// <summary>Start at login through the per-user Run key. On by default on first Release launch and in the installer.</summary>
public static class StartupRegistration
{
    private const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string AppKey = @"Software\FixMyWords";
    private const string InstallerMarker = "StartupChosenByInstaller";
    private const string ValueName = "FixMyWords";

    /// <summary>True when the Inno Setup installer already presented the startup choice (ticked or unticked).</summary>
    public static bool WasChosenByInstaller()
    {
        using var key = Registry.CurrentUser.OpenSubKey(AppKey);
        return key?.GetValue(InstallerMarker) is not null;
    }

    public static bool IsEnabled()
    {
        using var key = Registry.CurrentUser.OpenSubKey(RunKey);
        return key?.GetValue(ValueName) is string;
    }

    public static void SetEnabled(bool enabled)
    {
        using var key = Registry.CurrentUser.CreateSubKey(RunKey);
        if (enabled)
            key.SetValue(ValueName, "\"" + Environment.ProcessPath + "\"");
        else
            key.DeleteValue(ValueName, throwOnMissingValue: false);
    }
}
