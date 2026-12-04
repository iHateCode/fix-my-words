namespace FixMyWords.Windows;

internal static class Program
{
    // One HttpClient for the life of the app.
    private static readonly HttpClient Http = new();

    [STAThread]
    private static void Main()
    {
        // One copy at a time: a second launch would fail to register the hotkey anyway.
        using var mutex = new Mutex(true, "FixMyWords.Windows.SingleInstance", out var first);
        if (!first) return;

        ApplicationConfiguration.Initialize();
        Application.Run(new TrayApp(settings => new CoreFixEngine(Http, () => settings.BackupModel), new CoreWordDiff()));
    }
}
