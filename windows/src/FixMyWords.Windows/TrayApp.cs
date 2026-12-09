using System.Diagnostics;
using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>Tray icon and menu, no main window. Owns the hotkeys and the fix flow.</summary>
public sealed class TrayApp : ApplicationContext
{
    private const int PickerHotkeyId = 1;
    private const int FirstCommandHotkeyId = 100;

    private readonly NotifyIcon _tray;
    private readonly HotkeyWindow _hotkeys = new();
    private readonly ClipboardService _clipboard = new();
    private readonly IFixEngine _engine;
    private readonly AppSettings _settings;
    private readonly Core.CommandStore _commands = new(PrivateFolder.Path);
    private readonly Core.HistoryStore _history = new(PrivateFolder.Path, DpapiProtector.Instance);
    private readonly Dictionary<int, Guid> _commandHotkeyIds = new();
    private readonly ToolStripMenuItem _hint;
    private readonly HttpClient _http;
    private readonly Core.OpenRouterSettings _openRouter;
    private bool _busy;
    private readonly System.Windows.Forms.Timer _updateTimer = new() { Interval = 60 * 60 * 1000 }; // looks hourly, asks at most daily
    private string? _updateUrl;
    private PreviewForm? _refusedPanel; // open refused-paste panel, if any

    public TrayApp(AppSettings settings, HttpClient http, Core.OpenRouterSettings openRouter, Func<AppSettings, IFixEngine> engineFor)
    {
        _http = http;
        _openRouter = openRouter;
        _settings = settings;
        _history.IsEnabled = settings.HistoryEnabled; // Settings keeps the two in step from here on
        _engine = engineFor(settings);

        var menu = new ContextMenuStrip();
        // No "Fix" item: when the menu opens, Windows has already moved focus to the taskbar, so the
        // window holding the selection cannot be found reliably. The hotkey is the way to fix text.
        _hint = new ToolStripMenuItem { Enabled = false };
        menu.Items.Add(_hint);
        menu.Items.Add(Strings.MenuHistory, null, (_, _) => { using var f = new HistoryForm(_history); f.ShowDialog(); });
        menu.Items.Add(Strings.MenuSettings, null, (_, _) => OpenSettings());
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add(Strings.MenuAbout, null, (_, _) => { using var f = new AboutForm(); f.ShowDialog(); });
        menu.Items.Add(Strings.MenuQuit, null, (_, _) => ExitThread());

        // A test server (debug builds only) shows in the tooltip, so text never goes there unnoticed.
        var tip = Core.EndpointPolicy.IsOverridden(openRouter) ? Strings.AppName + Strings.TestServerSuffix : Strings.AppName;
        _tray = new NotifyIcon { Icon = TrayIcon.Create(), Text = tip, ContextMenuStrip = menu, Visible = true };

        // async void: an exception that escaped here would end the app, so nothing may escape.
        _hotkeys.Pressed += async id =>
        {
            try
            {
                // The refused-paste panel opens without the focus; any of our shortcuts brings it to the front.
                if (_refusedPanel is { IsDisposed: false } refused) { refused.TakeFocus(); return; }
                var target = TargetInfo.Capture(); // before any panel of ours takes the focus
                if (id == PickerHotkeyId)
                {
                    Log.BeginRun();
                    Log.Info("fix", $"main shortcut pressed target={target.ProcessName()}");
                    await FixAsync(target, null);
                    return;
                }
                if (_commandHotkeyIds.TryGetValue(id, out var commandId) && _commands.Commands.FirstOrDefault(c => c.Id == commandId) is { } command)
                {
                    Log.BeginRun();
                    Log.Info("fix", $"command shortcut pressed command={command.Id} target={target.ProcessName()}");
                    await FixAsync(target, command);
                }
            }
            catch (Exception e) { Log.Error("hotkey", e); }
        };
        RegisterHotkeys();
        RegisterStartupOnFirstLaunch();

        // First run: no key yet, so open Settings on the key box as soon as the app is running.
        void OnIdle(object? sender, EventArgs e)
        {
            Application.Idle -= OnIdle;
            if (CredentialStore.Read() is null) OpenSettings(needKey: true);
        }
        Application.Idle += OnIdle;

        // Optional update check: balloon with a link; a click opens the release page. Nothing is downloaded.
        _tray.BalloonTipClicked += (_, _) => { if (_updateUrl is { } url) { Open(url); _updateUrl = null; } };
        _updateTimer.Tick += async (_, _) => await CheckForUpdateAsync();
        _updateTimer.Start();
        _ = CheckForUpdateAsync();
    }

    private void RegisterStartupOnFirstLaunch()
    {
#if !DEBUG
        // Never override an upgrading user's existing setup, or an installer choice (ticked or unticked).
        if (_settings.DidRegisterStartup || _settings.LoadedFromExistingFile || StartupRegistration.WasChosenByInstaller()) return;
        try
        {
            StartupRegistration.SetEnabled(true);
            _settings.DidRegisterStartup = true;
            _settings.Save();
            Log.Info("startup", "registered start at login on first launch");
        }
        catch (Exception e) { Log.Error("startup registration", e); }
#endif
    }

    private async Task CheckForUpdateAsync()
    {
        if (!_settings.CheckForUpdates || DateTime.UtcNow - _settings.LastUpdateCheck < UpdateCheck.Every) return;
        _settings.LastUpdateCheck = DateTime.UtcNow;
        try { _settings.Save(); } catch (Exception e) { Log.Error("settings write", e); }
        var current = System.Reflection.Assembly.GetExecutingAssembly().GetName().Version ?? new Version(1, 0, 0);
        if (await UpdateCheck.NewerReleaseAsync(_http, current) is { } url)
        {
            _updateUrl = url;
            _tray.ShowBalloonTip(8000, Strings.AppName, Strings.UpdateUrlHint, ToolTipIcon.Info);
        }
    }

    private bool _quiet; // set while re-registering after a shortcut box lost focus: no balloon, no repeated log lines

    private void RegisterHotkeys(bool quiet = false)
    {
        _quiet = quiet;
        _hotkeys.UnregisterAll();
        _commandHotkeyIds.Clear();
        var problems = new List<string>();

        var main = MainShortcut();
        _hint.Text = Strings.TrayHint(main.Label);
        if (_hotkeys.Register(PickerHotkeyId, main.Modifiers, main.Key) is { } p)
        {
            problems.Add(p);
            if (!quiet) Log.Note("hotkey", $"main {Log.Safe(main.Label)} not registered: {p}");
        }
        else if (!quiet) Log.Info("hotkey", $"main {Log.Safe(main.Label)} registered");

        var id = FirstCommandHotkeyId;
        foreach (var command in _commands.Commands)
        {
            if (!_settings.CommandHotkeys.TryGetValue(command.Id.ToString(), out var label) || Find(label) is not { } h) continue;
            if (_hotkeys.Register(id, h.Modifiers, h.Key) is { } problem)
            {
                problems.Add(command.Name + ": " + problem);
                if (!quiet) Log.Note("hotkey", $"command {command.Id} {Log.Safe(h.Label)} not registered: {problem}");
            }
            else
            {
                _commandHotkeyIds[id] = command.Id;
                if (!quiet) Log.Info("hotkey", $"command {command.Id} {Log.Safe(h.Label)} registered");
            }
            id++;
        }
        if (problems.Count > 0 && !quiet) Log.Note("hotkey", problems.Count + " not registered");
        if (problems.Count > 0 && !quiet) _tray.ShowBalloonTip(5000, Strings.AppName, problems[0], ToolTipIcon.Warning);
    }

    private (string Label, Keys Modifiers, Keys Key) MainShortcut()
    {
        if (AppSettings.Resolve(_settings.Hotkey) is { } h) return h;
        if (!_quiet) Log.Note("shortcut", "main shortcut not usable; using the first suggestion");
        return AppSettings.Hotkeys[0];
    }

    private (string Label, Keys Modifiers, Keys Key)? Find(string label)
    {
        if (AppSettings.Resolve(label) is { } h) return h;
        if (!_quiet) Log.Note("shortcut", "a command shortcut is not usable; it is left off");
        return null;
    }

    private SettingsForm? _settingsForm;

    /// <param name="needKey">First run: open on the key box with a short explanation.</param>
    private void OpenSettings(bool needKey = false)
    {
        if (_settingsForm is { IsDisposed: false } open) { open.Activate(); return; } // already showing
        // While a shortcut box has the focus our own hotkeys are off, or pressing one would run it instead of recording it.
        // A save made while a box was recording (Enter in the box) is registered, with its "in use" balloon, when recording ends.
        var savedWhileRecording = false;
        void Recording(bool on)
        {
            if (on) { _hotkeys.UnregisterAll(); return; }
            RegisterHotkeys(quiet: !savedWhileRecording);
            savedWhileRecording = false;
        }
        ShortcutBox.RecordingChanged += Recording;
        using var f = _settingsForm = new SettingsForm(_settings, _commands, _history, _http, _openRouter, needKey);
        // A saved shortcut works at once, not when Settings closes. Not while a box is recording (that pause ends it).
        f.ShortcutsChanged += () => { if (ShortcutBox.Recording) savedWhileRecording = true; else RegisterHotkeys(); };
        try { f.ShowDialog(); }
        finally { ShortcutBox.RecordingChanged -= Recording; }
        _settingsForm = null;
        RegisterHotkeys(); // commands and shortcuts may have changed, saved or not
    }

    private async Task FixAsync(TargetInfo target, Core.Command? preset)
    {
        if (_busy) { Log.Note("fix", "ignored: another fix is running"); return; }
        _busy = true;
        try
        {
            // Before anything is read or pasted: nothing is sent, saved to history or put on the clipboard.
            switch (ElevationCheck.Check(target.Window))
            {
                case WindowAccess.Administrator: Log.Note("fix", "stopped: target is an administrator window"); Notify(Strings.AdminWindow); return;
                case WindowAccess.Unreadable: Log.Note("fix", "stopped: target window cannot be read"); Notify(Strings.ProtectedWindow); return;
            }

            // Prevent an Alt-based shortcut from locking the target app onto its File/Edit menu bar on Alt release.
            ClipboardService.MaskAltMenu();

            // Panels open at the text caret when the app reports one, else at the mouse.
            NativeMethods.GetCursorPos(out var p);
            var cursor = target.Caret ?? new Point(p.X, p.Y);

            var key = CredentialStore.Read();
            if (string.IsNullOrEmpty(key))
            {
                Log.Note("fix", "stopped: no key stored; opening Settings");
                OpenSettings(needKey: true); // first run: nothing is sent anywhere until a key exists
                return;
            }

            // Read the selection before any panel opens, so the target keeps focus until then.
            var selected = await _clipboard.ReadSelectionAsync(target.Window);
            if (Core.TextCleanup.IsBlank(selected))
            {
                Log.Note("fix", "stopped: nothing selected");
                await ShowFailureAsync(Core.FixFailure.From(new Core.CaptureException(Core.CaptureErrorKind.NothingSelected)), cursor);
                RestoreFocus(target);
                return;
            }

            var command = preset;
            if (command is null)
            {
                using var picker = new CommandPicker(_commands.Commands, cursor);
                if (picker.ShowDialog() != DialogResult.OK || picker.Chosen is not { } chosen)
                {
                    Log.Note("fix", "command picker closed without a choice");
                    RestoreFocus(target);
                    return;
                }
                command = chosen;
                Log.Info("fix", $"command picked command={command.Id}");
            }

            var quietRetry = true;
            while (true)
            {
                var action = await RunOnceAsync(selected, command, key, quietRetry, target, cursor);
                if (action != Core.FailureAction.Retry) { if (action is not null) Log.Info("fix", $"failure button pressed action={action}"); HandleAction(action); break; }
                Log.Info("fix", "Retry pressed");
                quietRetry = false; // the Retry button: main model once, then the backup
            }
        }
        catch (Exception e) { Log.Error("fix", e); Notify(Core.FixFailure.From(e).Message); }
        finally { _busy = false; Log.Info("fix", "done"); }
    }

    /// <summary>One attempt. Returns the failure button the user pressed, or null.</summary>
    private async Task<Core.FailureAction?> RunOnceAsync(string selected, Core.Command command, string key, bool quietRetry, TargetInfo target, Point cursor)
    {
        using var cts = new CancellationTokenSource();
        PreviewForm? panel = null;
        var restoreFocus = false;
        try
        {
            // Apply instantly: no panel while it runs; the result is pasted without a review.
            if (!command.ApplyInstantly)
            {
                panel = new PreviewForm(cursor, title: command.Name);
                panel.Cancelled += cts.Cancel;
                panel.Show();
                panel.ShowWorking();
            }

            Core.FixResult result;
            var clock = Stopwatch.StartNew();
            Log.Info("fix", $"run started instant={command.ApplyInstantly} quietRetry={quietRetry}");
            try
            {
                result = await _engine.FixAsync(selected, command, key, quietRetry,
                    panel is null ? null : new Progress<string>(panel.ShowPartial), cts.Token);
            }
            catch (OperationCanceledException) { Log.Note("fix", $"cancelled by the user ms={clock.ElapsedMilliseconds}"); restoreFocus = true; return null; } // user cancelled while it streamed
            catch (Exception e)
            {
                Log.Error("fix", e);
                result = new Core.FixResult(Core.FixStatus.Failed, selected, selected, Array.Empty<Core.DiffSpan>(), false, Core.FixFailure.From(e));
            }
            // charsOut and answered only mean something for a result; a failure or "no changes" does not say which model answered.
            Log.Info("fix", result.Status is Core.FixStatus.Review or Core.FixStatus.Applied
                ? $"finished status={result.Status} ms={clock.ElapsedMilliseconds} charsOut={result.Result.Length} answered={(result.UsedBackup ? "backup" : "main")}"
                : $"finished status={result.Status} ms={clock.ElapsedMilliseconds}");

            if (result.Status is Core.FixStatus.Applied)
            {
                await DeliverAsync(selected, result.Result, command, target, cursor);
                return null;
            }

            panel ??= new PreviewForm(cursor, title: command.Name);
            if (!panel.Visible) panel.Show();
            var network = DiagnosticHandler.Take(); // set when a proxy or TLS inspection broke the connection
            switch (result.Status)
            {
                case Core.FixStatus.Failed:
                    Log.Note("fix", "failed button=" + (result.Failure?.Action?.ToString() ?? "none"));
                    if (DiagnosticHandler.Message(network) is { } why) panel.ShowMessage(why);
                    else panel.ShowFailure(result.Failure!);
                    break;
                case Core.FixStatus.NoChanges: panel.ShowNoChanges(); break;
                default: panel.ShowResult(result); break;
            }

            var action = await panel.Outcome;
            if (action != null) return action;
            if (panel.Accepted) { Log.Info("review", "Replace pressed"); await DeliverAsync(selected, result.Result, command, target, cursor); }
            else if (panel.Copied)
            {
                // Copy on the review: the result goes to the clipboard and into history, nothing is pasted.
                Log.Info("review", "Copy pressed; result put on the clipboard");
                _clipboard.CopyText(result.Result);
                _history.Add(selected, result.Result, command.Name);
                restoreFocus = true;
            }
            else
            {
                Log.Info("review", "Discard pressed");
                restoreFocus = true;
            }
            return null;
        }
        finally
        {
            panel?.Dispose();
            if (restoreFocus) RestoreFocus(target);
        }
    }

    private static void RestoreFocus(TargetInfo target)
    {
        if (target.Window != IntPtr.Zero) NativeMethods.SetForegroundWindow(target.Window);
    }

    /// <summary>
    /// Pastes the result and saves it to history. If the paste is refused (the user has moved on, or Windows
    /// reported that it refused the key presses), nothing is pasted or saved and the user's clipboard is left
    /// as it was. A panel then offers Copy; only a Copy puts the result on the clipboard and saves it to
    /// history, as on the Mac. If Windows took only some of the key presses, the paste may have happened:
    /// a tray balloon asks the user to check their text, and nothing is saved to history.
    /// </summary>
    private async Task DeliverAsync(string original, string result, Core.Command command, TargetInfo target, Point cursor)
    {
        switch (await _clipboard.PasteTextAsync(result, target))
        {
            case ClipboardService.PasteOutcome.Pasted:
                Log.Info("paste", $"sent history={_settings.HistoryEnabled}");
                _history.Add(original, result, command.Name); // does nothing while history is off
                return;
            case ClipboardService.PasteOutcome.MayHavePasted:
                Log.Note("paste", "partly sent");
                Notify(Strings.PasteUncertain); // clipboard and history left as they are
                return;
        }

        Log.Note("paste", "refused");
        // Opened without taking the focus: the user may be typing elsewhere, and a key must not press Copy.
        using var panel = _refusedPanel = new PreviewForm(cursor, activate: false, title: command.Name);
        try
        {
            panel.Show();
            panel.ShowPasteRefused(result, MainShortcut().Label);
            await panel.Outcome;
        }
        finally { _refusedPanel = null; }
        if (!panel.Accepted) { Log.Info("review", "refused-paste panel closed without Copy"); return; }
        Log.Info("review", "Copy pressed after a refused paste; result put on the clipboard");
        _clipboard.CopyText(result);
        _history.Add(original, result, command.Name);
    }

    private async Task<Core.FailureAction?> ShowFailureAsync(Core.FixFailure failure, Point cursor)
    {
        using var panel = new PreviewForm(cursor);
        panel.Show();
        panel.ShowFailure(failure);
        return await panel.Outcome;
    }

    private void HandleAction(Core.FailureAction? action)
    {
        switch (action)
        {
            case Core.FailureAction.OpenSettings: OpenSettings(); break;
            case Core.FailureAction.OpenOpenRouter: Open("https://openrouter.ai/settings/credits"); break;
            case Core.FailureAction.OpenSystemSettings: Open("ms-settings:privacy"); break;
        }
    }

    private static void Open(string target)
    {
        try { Process.Start(new ProcessStartInfo(target) { UseShellExecute = true }); }
        catch (Exception e) { Log.Error("open link", e); }
    }

    private void Notify(string message) => _tray.ShowBalloonTip(4000, Strings.AppName, message, ToolTipIcon.Info);

    protected override void Dispose(bool disposing)
    {
        if (disposing) { _updateTimer.Dispose(); _hotkeys.Dispose(); _tray.Visible = false; _tray.Dispose(); }
        base.Dispose(disposing);
    }
}
