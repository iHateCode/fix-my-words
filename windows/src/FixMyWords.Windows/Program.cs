namespace FixMyWords.Windows;

internal static class Program
{
    // The test-server address (FIXMYWORDS_OPENROUTER_BASE_URL) works in debug builds only, as on the Mac.
#if DEBUG
    private const bool TestServerAllowed = true;
#else
    private const bool TestServerAllowed = false;
#endif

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
        // Read once, here, and handed to everything that talks to OpenRouter.
        var openRouter = FixMyWords.Core.EndpointPolicy.Settings(
            Environment.GetEnvironmentVariable(FixMyWords.Core.EndpointPolicy.Variable), TestServerAllowed);
        var version = System.Reflection.Assembly.GetExecutingAssembly().GetName().Version?.ToString(3) ?? "?";
        Log.Info("startup", $"app={version} windows={Environment.OSVersion.Version} dotnet={System.Runtime.InteropServices.RuntimeInformation.FrameworkDescription} " +
            $"arch={System.Runtime.InteropServices.RuntimeInformation.OSArchitecture}");
        var settings = AppSettings.Load();
        Log.Info("startup", $"settings loaded key={(CredentialStore.Read() is null ? "no" : "yes")} history={settings.HistoryEnabled} " +
            $"updates={settings.CheckForUpdates} testServer={FixMyWords.Core.EndpointPolicy.IsOverridden(openRouter)}");
        Application.Run(new TrayApp(settings, Http, openRouter, s => new CoreFixEngine(Http, openRouter, s)));
        Log.Info("exit", "app closed");
    }
}
