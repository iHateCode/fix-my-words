using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>Settings: General tab (key, models, thinking, shortcut, history, start at login) and Commands tab.</summary>
public sealed class SettingsForm : Form
{
    private readonly AppSettings _settings;
    private readonly Core.CommandStore _store;
    private readonly Core.HistoryStore _historyStore;
    private readonly HttpClient _http;
    private readonly Core.OpenRouterSettings _openRouter;
    private readonly bool _needKey;

    // General
    private readonly TextBox _key = new() { UseSystemPasswordChar = true, Left = 12, Top = 28, Width = 340 };
    // Editable drop-downs: pick from the OpenRouter list, or type any model id. Empty uses the built-in default.
    private readonly ComboBox _primary = Model(126);
    private readonly ComboBox _primaryThinking = Thinking(126);
    private readonly ComboBox _backup = Model(176);
    private readonly ComboBox _backupThinking = Thinking(176);
    /// <summary>Raised after a shortcut or a command is saved, so the app registers the new shortcuts at once.</summary>
    public event Action? ShortcutsChanged;
    private bool _loadingModels;
    private Button _test = null!, _saveButton = null!;
    private bool _hasKey; // a key is in Credential Manager; Test key needs one
    private ShortcutBox _hotkey = null!; // built in BuildGeneral, from the saved shortcut
    private readonly CheckBox _history = new() { Left = 12, Top = 292, Width = 340, Text = Strings.KeepHistory };
    private readonly CheckBox _updates = new() { Left = 12, Top = 344, Width = 370, Text = Strings.CheckForUpdates };
    private readonly CheckBox _startup = new() { Left = 12, Top = 318, Width = 340, Text = Strings.StartAtLogin };
    // Says what to do next, under the key box. Room for three lines.
    private readonly Label _guide = new() { Left = 12, Top = 54, Width = 365, Height = 48 };
    private readonly Dictionary<string, Core.CatalogueModel> _catalogue = new();

    // Commands
    private readonly ListBox _list = new() { Left = 12, Top = 12, Width = 230, Height = 230, IntegralHeight = false };

    private static ComboBox Model(int top) => new()
    {
        Left = 12, Top = top, Width = 200, DropDownStyle = ComboBoxStyle.DropDown,
        AutoCompleteMode = AutoCompleteMode.SuggestAppend, AutoCompleteSource = AutoCompleteSource.ListItems,
    };

    private static ComboBox Thinking(int top) => new() { Left = 222, Top = top, Width = 130, DropDownStyle = ComboBoxStyle.DropDownList };

    private sealed record Level(string? Id)
    {
        public override string ToString() => Id is null ? Strings.ThinkingNotSent : Strings.Thinking(Id);
    }

    public SettingsForm(AppSettings settings, Core.CommandStore store, Core.HistoryStore history, HttpClient http, Core.OpenRouterSettings openRouter, bool needKey = false)
    {
        _needKey = needKey;
        _settings = settings;
        _store = store;
        _historyStore = history;
        _http = http;
        _openRouter = openRouter;
        AutoScaleDimensions = new SizeF(96F, 96F); // scale with the DPI of the screen it opens on
        AutoScaleMode = AutoScaleMode.Dpi;
        Text = Strings.SettingsTitle;
        Icon = TrayIcon.AppIcon;
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = MinimizeBox = false;
        StartPosition = FormStartPosition.CenterScreen;
        ClientSize = new Size(400, 540);

        var tabs = new TabControl { Dock = DockStyle.Fill }.Named(Strings.AccessSettingsTabs);
        var general = new TabPage(Strings.TabGeneral);
        var commands = new TabPage(Strings.TabCommands);
        tabs.TabPages.Add(general);
        tabs.TabPages.Add(commands);
        Controls.Add(tabs);

        BuildGeneral(general);
        BuildCommands(commands);
    }

    private void BuildGeneral(TabPage page)
    {
        _startup.Checked = StartupRegistration.IsEnabled();
        _history.Checked = _settings.HistoryEnabled;
        _updates.Checked = _settings.CheckForUpdates;
        _key.PlaceholderText = CredentialStore.Read() is null ? Strings.KeyPlaceholder : Strings.KeySavedPlaceholder;
        ShowGuide();
        // Empty model box = built-in default. ComboBox has no PlaceholderText, so set the cue banner by message.
        _primary.HandleCreated += (_, _) => NativeMethods.SetCue(_primary, Strings.DefaultModel(Core.ModelChoice.DefaultPrimary.Id));
        _backup.HandleCreated += (_, _) => NativeMethods.SetCue(_backup, Strings.DefaultModel(Core.ModelChoice.DefaultBackup.Id));
        // A saved shortcut that is not usable shows as the first suggestion, which is what the app registers.
        var saved = AppSettings.Resolve(_settings.Hotkey)?.Label ?? AppSettings.Hotkeys[0].Label;
        _hotkey = new ShortcutBox(Strings.LabelShortcut, saved)
        {
            Left = 12, Top = 226, TakenMessage = Strings.ShortcutUsedByCommand,
            Taken = _settings.CommandHotkeys.Values.ToHashSet(),
        };

        _primary.Text = _settings.PrimaryModel;
        _backup.Text = _settings.BackupModel;
        ShowLevels(_primary, _primaryThinking, Core.ModelChoice.DefaultPrimary.Id, _settings.PrimaryEffort);
        ShowLevels(_backup, _backupThinking, Core.ModelChoice.DefaultBackup.Id, _settings.BackupEffort);
        // Picking another model changes which levels it offers.
        _primary.TextChanged += (_, _) => ShowLevels(_primary, _primaryThinking, Core.ModelChoice.DefaultPrimary.Id, null);
        _backup.TextChanged += (_, _) => ShowLevels(_backup, _backupThinking, Core.ModelChoice.DefaultBackup.Id, null);

        var test = _test = new Button { Text = Strings.TestKey, Left = 12, Top = 378, Width = 90 };
        test.Click += async (_, _) => await TestKeyAsync();
        var remove = new Button { Text = Strings.RemoveKey, Left = 112, Top = 378, Width = 100 };
        remove.Click += (_, _) => RemoveKey();
        var openLog = new Button { Text = Strings.OpenLogFolder, Left = 12, Top = 410, Width = 150 };
        openLog.Click += (_, _) => OpenLogFolder();
        var copyDiag = new Button { Text = Strings.CopyDiagnostics, Left = 172, Top = 410, Width = 150 };
        copyDiag.Click += (_, _) => CopyDiagnostics();
        var save = _saveButton = new Button { Text = Strings.Save, Left = 277, Top = 378, Width = 75 };
        save.Click += (_, _) => SaveGeneral();
        AcceptButton = save;
        _hasKey = CredentialStore.Read() is not null;
        _key.TextChanged += (_, _) => UpdateKeyButtons();
        UpdateKeyButtons();

        page.Controls.AddRange(new Control[]
        {
            new Label { Left = 12, Top = 10, AutoSize = true, Text = Strings.LabelKey }, _key, _guide,
            new Label { Left = 12, Top = 108, AutoSize = true, Text = Strings.LabelMainModel }, _primary,
            new Label { Left = 222, Top = 108, AutoSize = true, Text = Strings.LabelThinking }, _primaryThinking,
            new Label { Left = 12, Top = 158, AutoSize = true, Text = Strings.LabelBackupModel }, _backup,
            new Label { Left = 222, Top = 158, AutoSize = true, Text = Strings.LabelThinking }, _backupThinking,
            new Label { Left = 12, Top = 208, AutoSize = true, Text = Strings.LabelShortcut }, _hotkey,
            _history, _startup, _updates, test, remove, openLog, copyDiag, save,
        });

        // Said once, below the buttons; on first run it is shown in bold and the key box gets the focus.
        var explain = new Label { Left = 12, Top = 452, Width = 365, Height = 34, Text = Strings.FirstRunExplanation };
        var link = new LinkLabel { Left = 12, Top = 490, AutoSize = true, Text = Strings.GetAKey };
        link.LinkClicked += (_, _) =>
        {
            try { System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(Strings.GetAKeyUrl) { UseShellExecute = true }); }
            catch { /* no browser: the address is in the label */ }
        };
        if (_needKey) explain.Font = new Font(explain.Font, FontStyle.Bold);

        // Names for screen readers (a label does not always pair with the box after it) and an explicit tab order.
        _key.Named(Strings.LabelKey);
        _primary.Named(Strings.LabelMainModel);
        _primaryThinking.Named(Strings.LabelMainModel + " " + Strings.LabelThinking);
        _backup.Named(Strings.LabelBackupModel);
        _backupThinking.Named(Strings.LabelBackupModel + " " + Strings.LabelThinking);
        _history.Named(Strings.KeepHistory);
        _startup.Named(Strings.StartAtLogin);
        test.Named(Strings.TestKey);
        remove.Named(Strings.RemoveKey);
        _updates.Named(Strings.CheckForUpdates);
        copyDiag.Named(Strings.CopyDiagnostics);
        openLog.Named(Strings.OpenLogFolder);
        save.Named(Strings.Save);
        explain.Named(Strings.FirstRunExplanation);
        link.Named(Strings.GetAKey);
        A11y.Order(_key, _primary, _primaryThinking, _backup, _backupThinking, _hotkey, _history, _startup, _updates, test, remove, openLog, copyDiag, save, link);
        page.Controls.AddRange(new Control[] { explain, link });
        if (_needKey) Shown += (_, _) => _key.Focus();

        // The model list is a network call: only make it once a key is stored (or just saved).
        if (CredentialStore.Read() is not null) _ = LoadModelsAsync();
    }

    // Fills the thinking box with the levels this model offers, as the Mac settings do.
    // When the model list has not loaded (or the model is unknown), every level plus "Not sent" is offered and
    // the saved level is kept. Only a known model with no reasoning support disables the box ("Not offered").
    private void ShowLevels(ComboBox model, ComboBox thinking, string defaultId, string? saved)
    {
        var id = model.Text.Trim().Length > 0 ? model.Text.Trim() : defaultId;
        var options = Core.ThinkingOptions.For(_catalogue, id, saved);
        thinking.Items.Clear();
        if (!options.Enabled)
        {
            thinking.Items.Add(Strings.ThinkingNotOffered);
            thinking.SelectedIndex = 0;
            thinking.Enabled = false;
            return;
        }
        if (options.IncludeNotSent) thinking.Items.Add(new Level(null));
        foreach (var level in options.Levels) thinking.Items.Add(new Level(level));
        thinking.SelectedItem = thinking.Items.Cast<Level>().FirstOrDefault(l => l.Id == options.Selected);
        if (thinking.SelectedIndex < 0 && thinking.Items.Count > 0) thinking.SelectedIndex = 0;
        thinking.Enabled = true;
    }

    private string? ChosenLevel(ComboBox thinking) => thinking.Enabled && thinking.SelectedItem is Level l ? l.Id : null;

    // Deletes the key from Credential Manager, after a confirmation. Nothing else is touched.
    private void RemoveKey()
    {
        if (CredentialStore.Read() is null) { MessageBox.Show(Strings.NoKeyStored, Strings.AppName); return; }
        if (MessageBox.Show(Strings.ConfirmRemoveKey, Strings.AppName, MessageBoxButtons.YesNo, MessageBoxIcon.Warning, MessageBoxDefaultButton.Button2) != DialogResult.Yes) return;
        try
        {
            CredentialStore.Delete();
            Log.Info("settings", "key removed");
            _key.Clear();
            _hasKey = CredentialStore.Read() is not null;
            UpdateKeyButtons();
            _key.PlaceholderText = Strings.KeyPlaceholder;
            ShowGuide();
            MessageBox.Show(CredentialStore.Read() is null ? Strings.KeyRemoved : Strings.NoKeyStored, Strings.AppName);
        }
        catch (Exception e) { Log.Error("remove key", e); MessageBox.Show(e.Message, Strings.AppName); }
    }

    // Version, system, models, key stored yes/no and the errors-only log: no key, text or history.
    private void CopyDiagnostics()
    {
        try
        {
            Clipboard.SetText(Diagnostics.Build(_settings, _openRouter));
            MessageBox.Show(Strings.DiagnosticsCopied, Strings.AppName);
        }
        catch (Exception e) { Log.Error("copy diagnostics", e); MessageBox.Show(e.Message, Strings.AppName); }
    }

    private static void OpenLogFolder()
    {
        try { System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo("explorer.exe", "\"" + Log.Folder + "\"") { UseShellExecute = true }); }
        catch (Exception e) { Log.Error("open log folder", e); }
    }

    // Same as the Mac: Test key waits for a saved key and tests that key. Save needs a new key to save, or a saved key
    // (then it saves the other settings too: the key box is empty after a save).
    private void UpdateKeyButtons()
    {
        _test.Enabled = _hasKey;
        _saveButton.Enabled = _hasKey || _key.Text.Trim().Length > 0;
    }

    private void ShowGuide() => _guide.Text = CredentialStore.Read() is null ? Strings.GuideNoKey : Strings.GuideKeySaved;

    private async Task LoadModelsAsync()
    {
        if (_loadingModels) return; // one load at a time, or each model id would be listed twice
        _loadingModels = true;
        try
        {
            var clock = System.Diagnostics.Stopwatch.StartNew();
            var models = await new Core.OpenRouterCatalogue(_http, _openRouter).ModelsAsync();
            Log.Info("settings", $"model list loaded count={models.Count} ms={clock.ElapsedMilliseconds}");
            if (IsDisposed) return;
            foreach (var m in models) _catalogue[m.Id] = m;
            var ids = models.Select(m => (object)m.Id).ToArray();
            _primary.Items.AddRange(ids);
            _backup.Items.AddRange(ids);
            ShowLevels(_primary, _primaryThinking, Core.ModelChoice.DefaultPrimary.Id, ChosenLevel(_primaryThinking));
            ShowLevels(_backup, _backupThinking, Core.ModelChoice.DefaultBackup.Id, ChosenLevel(_backupThinking));
        }
        catch (Exception e)
        {
            Log.Error("model list", e); // offline: the boxes stay free text and keep any saved thinking level
            if (!IsDisposed)
            {
                _guide.Text = Strings.GuideModelListFailed;
                A11y.Announce(_guide, Strings.GuideModelListFailed);
            }
        }
        finally { _loadingModels = false; }
    }

    private async Task TestKeyAsync()
    {
        var key = CredentialStore.Read(); // the saved key, as on the Mac
        if (string.IsNullOrEmpty(key)) { MessageBox.Show(Strings.TypeAKey, Strings.AppName); return; }
        _test.Enabled = false;
        try
        {
            await new Core.OpenRouterCatalogue(_http, _openRouter).TestKeyAsync(key);
            Log.Info("settings", "Test key result=ok");
            MessageBox.Show(Strings.KeyWorks, Strings.AppName);
        }
        catch (Exception e)
        {
            Log.Error("settings Test key result=error", e);
            // A company proxy or TLS inspection gets its own explanation.
            MessageBox.Show(DiagnosticHandler.Message(DiagnosticHandler.Take()) ?? Core.FixFailure.From(e).Message, Strings.AppName);
        }
        finally { UpdateKeyButtons(); }
    }

    private void SaveGeneral()
    {
        try
        {
            var label = _hotkey.Value ?? AppSettings.Hotkeys[0].Label;
            if (Core.SafeShortcuts.Duplicates(label, _settings.CommandHotkeys).Count > 0)
            {
                MessageBox.Show(Strings.ShortcutUsedByCommand, Strings.AppName);
                return;
            }
            var newKey = _key.Text.Trim().Length > 0;
            if (newKey) CredentialStore.Save(_key.Text.Trim());
            StartupRegistration.SetEnabled(_startup.Checked);
            _settings.DidRegisterStartup = true;
            var shortcutChanged = label != _settings.Hotkey;
            _settings.Hotkey = label;
            _settings.PrimaryModel = _primary.Text.Trim();
            _settings.BackupModel = _backup.Text.Trim();
            _settings.PrimaryEffort = ChosenLevel(_primaryThinking);
            _settings.BackupEffort = ChosenLevel(_backupThinking);

            var turnedOff = _settings.HistoryEnabled && !_history.Checked;
            _settings.HistoryEnabled = _history.Checked;
            _historyStore.IsEnabled = _history.Checked;
            _settings.CheckForUpdates = _updates.Checked;
            _settings.Save();
            if (shortcutChanged) Log.Info("settings", $"main shortcut changed to {Log.Safe(label)}");
            Log.Info("settings", $"Save newKey={newKey} main={Core.ModelIdCheck.ForLog(_settings.PrimaryModel)} mainEffort={Log.Safe(_settings.PrimaryEffort)} " +
                $"backup={Core.ModelIdCheck.ForLog(_settings.BackupModel)} backupEffort={Log.Safe(_settings.BackupEffort)} history={_settings.HistoryEnabled} " +
                $"startup={_startup.Checked} updates={_settings.CheckForUpdates}");
            _hotkey.SetValue(label); // Backspace now goes back to what was just saved
            ShortcutsChanged?.Invoke();
            // Off means nothing is written from now on; ask about what is already stored.
            if (turnedOff && _historyStore.Entries.Count > 0 &&
                MessageBox.Show(Strings.DeleteStoredHistory, Strings.AppName, MessageBoxButtons.YesNo) == DialogResult.Yes)
                _historyStore.Clear();

            _key.Clear();
            _hasKey = CredentialStore.Read() is not null;
            UpdateKeyButtons();
            _key.PlaceholderText = Strings.KeySavedPlaceholder;
            ShowGuide();
            if (_catalogue.Count == 0 && CredentialStore.Read() is not null) _ = LoadModelsAsync();
        }
        catch (Exception e) { Log.Error("settings Save", e); MessageBox.Show(e.Message, Strings.AppName); }
    }

    private void BuildCommands(TabPage page)
    {
        Button B(string text, int top, EventHandler click)
        {
            var b = new Button { Text = text, Left = 252, Top = top, Width = 125 };
            b.Click += click;
            return b;
        }
        _list.DoubleClick += (_, _) => Edit();
        _list.Named(Strings.AccessCommandsList, "Enter edits the selected command");
        _list.KeyDown += (_, e) => { if (e.KeyCode == Keys.Enter) { Edit(); e.Handled = true; } };
        var buttons = new[]
        {
            B(Strings.Add, 12, (_, _) => Add()),
            B(Strings.Edit, 44, (_, _) => Edit()),
            B(Strings.Delete, 76, (_, _) => Delete()),
            B(Strings.ResetThis, 108, (_, _) => Reset(all: false)),
            B(Strings.ResetAll, 140, (_, _) => Reset(all: true)),
            B(Strings.Import, 188, (_, _) => Import()),
            B(Strings.Export, 220, (_, _) => Export()),
        };
        foreach (var b in buttons) b.Named(b.Text.TrimEnd('…'));
        page.Controls.Add(_list);
        page.Controls.AddRange(buttons);
        A11y.Order(new Control[] { _list }.Concat(buttons).ToArray());
        page.Controls.Add(new Label
        {
            Left = 12, Top = 250, Width = 365, Height = 40,
            Text = Strings.CommandsNote,
        });
        Refill();
    }

    private void Refill(Guid? select = null)
    {
        _list.Items.Clear();
        foreach (var c in _store.Commands) _list.Items.Add(new Item(c, _settings.CommandHotkeys.GetValueOrDefault(c.Id.ToString())));
        if (_list.Items.Count > 0)
            _list.SelectedIndex = Math.Max(0, _store.Commands.ToList().FindIndex(c => c.Id == select));
    }

    private sealed record Item(Core.Command Command, string? Hotkey)
    {
        public override string ToString() =>
            (Command.Name.Length > 0 ? Command.Name : Strings.Untitled) + (Hotkey is null ? "" : "   (" + Hotkey + ")");
    }

    private Core.Command? Selected => (_list.SelectedItem as Item)?.Command;

    // Shortcuts that another command or the picker already uses.
    private HashSet<string> Taken(Guid? except) =>
        Core.SafeShortcuts.Taken(_settings.Hotkey, _settings.CommandHotkeys, except?.ToString()).ToHashSet();

    private void Add()
    {
        using var f = new CommandEditForm(null, null, Taken(null));
        if (f.ShowDialog(this) != DialogResult.OK) return;
        Save(_store.Commands.Append(f.Result).ToList(), f.Result.Id, f.HotkeyLabel);
    }

    private void Edit()
    {
        if (Selected is not { } command) return;
        using var f = new CommandEditForm(command, _settings.CommandHotkeys.GetValueOrDefault(command.Id.ToString()), Taken(command.Id));
        if (f.ShowDialog(this) != DialogResult.OK) return;
        Save(_store.Commands.Select(c => c.Id == command.Id ? f.Result : c).ToList(), command.Id, f.HotkeyLabel);
    }

    private void Delete()
    {
        if (Selected is not { } command) return;
        if (_store.Commands.Count == 1) { MessageBox.Show(Strings.KeepOneCommand, Strings.AppName); return; }
        if (MessageBox.Show(Strings.ConfirmDelete(command.Name), Strings.AppName, MessageBoxButtons.YesNo) != DialogResult.Yes) return;
        Save(_store.Commands.Where(c => c.Id != command.Id).ToList(), null, null, removedId: command.Id);
    }

    private void Reset(bool all)
    {
        try
        {
            if (all)
            {
                if (MessageBox.Show(Strings.ConfirmResetAll, Strings.AppName, MessageBoxButtons.YesNo) != DialogResult.Yes) return;
                _store.Save(Core.BuiltInCommands.All);
            }
            else if (Selected is { BuiltInId: not null } command) _store.ResetToDefault(command);
            else { MessageBox.Show(Strings.OnlyBuiltInsReset, Strings.AppName); return; }
            PruneHotkeys();
            Refill(Selected?.Id);
        }
        catch (Exception e) { MessageBox.Show(e.Message, Strings.AppName); }
    }

    private void Import()
    {
        using var dialog = new OpenFileDialog { Filter = Strings.CommandFileFilter };
        if (dialog.ShowDialog(this) != DialogResult.OK) return;
        if (MessageBox.Show(Strings.ConfirmImport, Strings.AppName, MessageBoxButtons.YesNo) != DialogResult.Yes) return;
        try
        {
            _store.ImportFile(dialog.FileName);
            PruneHotkeys();
            Refill();
        }
        catch (Core.CommandImportException e)
        {
            MessageBox.Show(e.Kind switch
            {
                Core.CommandImportErrorKind.UnsupportedVersion => Strings.ImportNewerVersion,
                Core.CommandImportErrorKind.Empty => Strings.ImportEmpty,
                Core.CommandImportErrorKind.InvalidCommand => Strings.ImportTooLong(e.Detail),
                _ => Strings.ImportNotACommandFile,
            }, Strings.AppName);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { MessageBox.Show(e.Message, Strings.AppName); }
    }

    private void Export()
    {
        using var dialog = new SaveFileDialog { Filter = "Command files (*.json)|*.json", FileName = Strings.ExportFileName };
        if (dialog.ShowDialog(this) != DialogResult.OK) return;
        try { _store.ExportFile(dialog.FileName); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { MessageBox.Show(e.Message, Strings.AppName); }
    }

    private void Save(IReadOnlyList<Core.Command> updated, Guid? id, string? hotkey, Guid? removedId = null)
    {
        try
        {
            _store.Save(updated);
            if (id is { } key)
            {
                var had = _settings.CommandHotkeys.TryGetValue(key.ToString(), out var before) ? before : null;
                if (hotkey is null) _settings.CommandHotkeys.Remove(key.ToString());
                else _settings.CommandHotkeys[key.ToString()] = hotkey;
                if (had != hotkey) Log.Info("settings", $"command {key} shortcut changed to {(hotkey is null ? "(none)" : Log.Safe(hotkey))}");
            }
            if (removedId is { } gone) _settings.CommandHotkeys.Remove(gone.ToString());
            _settings.Save();
            ShortcutsChanged?.Invoke();
            Refill(id);
        }
        catch (Exception e) { MessageBox.Show(e.Message, Strings.AppName); }
    }

    // After a reset or an import, drop shortcuts of commands that no longer exist.
    private void PruneHotkeys()
    {
        var ids = _store.Commands.Select(c => c.Id.ToString()).ToHashSet();
        foreach (var k in _settings.CommandHotkeys.Keys.Where(k => !ids.Contains(k)).ToList()) _settings.CommandHotkeys.Remove(k);
        try { _settings.Save(); } catch { /* shown on the next explicit save */ }
        ShortcutsChanged?.Invoke();
    }
}
