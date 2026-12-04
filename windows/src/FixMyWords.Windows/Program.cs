namespace FixMyWords.Windows;

internal static class Program
{
    // One HttpClient for the life of the app. It uses the system proxy (the default), and signs in to a
    // company proxy with the user's Windows login. The diagnostic handler notes proxy and TLS failures.
    private static readonly HttpClient Http = new(new DiagnosticHandler(new SocketsHttpHandler
    {
        UseProxy = true,
        DefaultProxyCredentials = System.Net.CredentialCache.DefaultCredentials,
    }));

    [STAThread]
    private static void Main(string[] args)
    {
        // The uninstaller runs this when the user asks it to delete their data. No window, no other work.
        if (args.Length == 1 && args[0] == "--remove-key") { CredentialStore.Delete(); return; }

        // One copy at a time: a second launch would fail to register the hotkey anyway.
        using var mutex = new Mutex(true, "FixMyWords.Windows.SingleInstance", out var first);
        if (!first)
        {
            MessageBox.Show(Strings.AlreadyRunning, Strings.AppName, MessageBoxButtons.OK, MessageBoxIcon.Information);
            return;
        }

        ApplicationConfiguration.Initialize();
        if (PrivateFolder.LockDownError is { } e) Log.Error("private folder", e);
        Application.Run(new TrayApp(AppSettings.Load(), Http, settings => new CoreFixEngine(Http, settings)));
    }
}
