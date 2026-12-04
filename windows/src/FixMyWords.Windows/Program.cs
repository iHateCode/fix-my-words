namespace FixMyWords.Windows;

internal static class Program
{
    [STAThread]
    private static void Main()
    {
        // One copy at a time: a second launch would fail to register the hotkey anyway.
        using var mutex = new Mutex(true, "FixMyWords.Windows.SingleInstance", out var first);
        if (!first) return;

        ApplicationConfiguration.Initialize();
        Application.Run(new TrayApp(new StubFixEngine(), new SimpleWordDiff()));
    }
}
