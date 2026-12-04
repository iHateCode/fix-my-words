namespace FixMyWords.Windows;

/// <summary>Tray icon and menu, no main window. Owns the hotkey and the fix flow.</summary>
public sealed class TrayApp : ApplicationContext
{
    private readonly NotifyIcon _tray;
    private readonly HotkeyWindow _hotkey = new();
    private readonly ClipboardService _clipboard = new();
    private readonly IFixEngine _engine;
    private readonly IWordDiff _diff;
    private readonly AppSettings _settings = AppSettings.Load();
    private readonly HistoryStore _history = new();
    private bool _busy;

    public TrayApp(IFixEngine engine, IWordDiff diff)
    {
        _engine = engine;
        _diff = diff;

        var menu = new ContextMenuStrip();
        menu.Items.Add("Fix", null, async (_, _) => await FixAsync(IntPtr.Zero));
        menu.Items.Add("History", null, (_, _) => { using var f = new HistoryForm(_history.Entries); f.ShowDialog(); });
        menu.Items.Add("Settings", null, (_, _) => OpenSettings());
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add("Quit", null, (_, _) => ExitThread());

        _tray = new NotifyIcon { Icon = SystemIcons.Application, Text = "Fix My Words", ContextMenuStrip = menu, Visible = true };

        _hotkey.Pressed += async () => await FixAsync(NativeMethods.GetForegroundWindow());
        RegisterHotkey();
    }

    private void RegisterHotkey()
    {
        var h = AppSettings.Hotkeys.FirstOrDefault(x => x.Label == _settings.Hotkey);
        if (h.Label == null) h = AppSettings.Hotkeys[0];
        if (_hotkey.Register(h.Modifiers, h.Key) is { } problem)
            _tray.ShowBalloonTip(5000, "Fix My Words", problem, ToolTipIcon.Warning);
    }

    private void OpenSettings()
    {
        using var f = new SettingsForm(_settings);
        if (f.ShowDialog() == DialogResult.OK) RegisterHotkey();
    }

    private async Task FixAsync(IntPtr window)
    {
        if (_busy) return;
        _busy = true;
        try
        {
            // From the tray menu the foreground window is the menu, so no target is known; use the hotkey for real fixes.
            if (ElevationCheck.IsBlocked(window)) { Notify(ElevationCheck.Message); return; }

            var key = CredentialStore.Read();
            if (string.IsNullOrEmpty(key))
            {
                Notify("No OpenRouter key yet. Open Settings to add one.");
                return;
            }

            // Read the selection before any panel opens, so the target keeps focus until then.
            var selected = await _clipboard.ReadSelectionAsync();
            if (string.IsNullOrEmpty(selected))
            {
                Notify("Select some text first.");
                return;
            }

            NativeMethods.GetCursorPos(out var p);
            var cursor = new Point(p.X, p.Y);

            using var picker = new CommandPicker(_engine.ListCommands(), cursor);
            if (picker.ShowDialog() != DialogResult.OK || picker.Chosen is not { } command) return;

            var result = await _engine.FixAsync(selected, command, key, CancellationToken.None);

            using var preview = new PreviewForm(selected, result, _diff, cursor);
            if (preview.ShowDialog() != DialogResult.OK) return;

            await _clipboard.PasteTextAsync(result, window);
            _history.Add(selected, result, command.Name);
        }
        catch (Exception e) { Notify(_engine.ErrorMessage(e)); }
        finally { _busy = false; }
    }

    private void Notify(string message) => _tray.ShowBalloonTip(4000, "Fix My Words", message, ToolTipIcon.Info);

    protected override void Dispose(bool disposing)
    {
        if (disposing) { _hotkey.Dispose(); _tray.Visible = false; _tray.Dispose(); }
        base.Dispose(disposing);
    }
}
