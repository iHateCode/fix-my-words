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
        if (!first)
        {
            MessageBox.Show(Strings.AlreadyRunning, Strings.AppName, MessageBoxButtons.OK, MessageBoxIcon.Information);
            return;
        }

        ApplicationConfiguration.Initialize();
        Application.Run(new TrayApp(AppSettings.Load(), Http, settings => new CoreFixEngine(Http, settings)));
    }
}
