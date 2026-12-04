namespace FixMyWords.Windows;

/// <summary>Tray icon and menu, no main window. Owns the hotkey and the fix flow.</summary>
public sealed class TrayApp : ApplicationContext
{
    private readonly NotifyIcon _tray;
    private readonly HotkeyWindow _hotkey = new();
    private readonly ClipboardService _clipboard = new();
    private readonly IFixEngine _engine;
    private bool _busy;

    public TrayApp(IFixEngine engine)
    {
        _engine = engine;

        var menu = new ContextMenuStrip();
        menu.Items.Add("Fix", null, async (_, _) => await FixAsync(null));
        menu.Items.Add("Settings", null, (_, _) => { using var f = new SettingsForm(); f.ShowDialog(); });
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add("Quit", null, (_, _) => ExitThread());

        _tray = new NotifyIcon { Icon = SystemIcons.Application, Text = "Fix My Words", ContextMenuStrip = menu, Visible = true };

        // Default shortcut is a placeholder; the plan assigns choosing it to a tested list in Stage 2.
        _hotkey.Pressed += async () => await FixAsync(NativeMethods.GetForegroundWindow());
        if (_hotkey.Register(Keys.Control | Keys.Shift, Keys.Space) is { } problem)
            _tray.ShowBalloonTip(5000, "Fix My Words", problem, ToolTipIcon.Warning);
    }

    private async Task FixAsync(IntPtr? target)
    {
        if (_busy) return;
        _busy = true;
        try
        {
            // From the tray menu the foreground window is the menu, so the target is unknown; use the hotkey for real fixes.
            var window = target ?? IntPtr.Zero;
            var key = CredentialStore.Read();
            if (string.IsNullOrEmpty(key))
            {
                Notify("No OpenRouter key yet. Open Settings to add one.");
                return;
            }

            var selected = await _clipboard.ReadSelectionAsync();
            if (string.IsNullOrEmpty(selected))
            {
                Notify("Select some text first.");
                return;
            }

            var command = _engine.ListCommands()[0];
            var result = await _engine.FixAsync(selected, command, key, CancellationToken.None);

            NativeMethods.GetCursorPos(out var p);
            using var preview = new PreviewForm(result, new Point(p.X, p.Y));
            if (preview.ShowDialog() == DialogResult.OK)
                await _clipboard.PasteTextAsync(result, window);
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
