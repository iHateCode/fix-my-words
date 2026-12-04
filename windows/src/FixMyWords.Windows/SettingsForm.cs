using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>Settings: General tab (key, models, shortcut, start at login) and Commands tab.</summary>
public sealed class SettingsForm : Form
{
    private readonly AppSettings _settings;
    private readonly Core.CommandStore _store;
    private readonly HttpClient _http;

    // General
    private readonly TextBox _key = new() { UseSystemPasswordChar = true, Left = 12, Top = 28, Width = 340 };
    // Editable drop-downs: pick from the OpenRouter list, or type any model id. Empty uses the built-in default.
    private readonly ComboBox _primary = new() { Left = 12, Top = 78, Width = 340, DropDownStyle = ComboBoxStyle.DropDown, AutoCompleteMode = AutoCompleteMode.SuggestAppend, AutoCompleteSource = AutoCompleteSource.ListItems };
    private readonly ComboBox _backup = new() { Left = 12, Top = 128, Width = 340, DropDownStyle = ComboBoxStyle.DropDown, AutoCompleteMode = AutoCompleteMode.SuggestAppend, AutoCompleteSource = AutoCompleteSource.ListItems };
    private readonly Dictionary<string, string?> _efforts = new(); // model id to its default thinking level
    private readonly ComboBox _hotkey = new() { Left = 12, Top = 178, Width = 200, DropDownStyle = ComboBoxStyle.DropDownList };
    private readonly CheckBox _startup = new() { Left = 12, Top = 212, Width = 340, Text = "Start Fix My Words at login" };

    // Commands
    private readonly ListBox _list = new() { Left = 12, Top = 12, Width = 230, Height = 230, IntegralHeight = false };

    public SettingsForm(AppSettings settings, Core.CommandStore store, HttpClient http)
    {
        _http = http;
        _settings = settings;
        _store = store;
        Text = "Fix My Words settings";
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = MinimizeBox = false;
        StartPosition = FormStartPosition.CenterScreen;
        ClientSize = new Size(400, 340);

        var tabs = new TabControl { Dock = DockStyle.Fill };
        var general = new TabPage("General");
        var commands = new TabPage("Commands");
        tabs.TabPages.Add(general);
        tabs.TabPages.Add(commands);
        Controls.Add(tabs);

        BuildGeneral(general);
        BuildCommands(commands);
    }

    private void BuildGeneral(TabPage page)
    {
        _startup.Checked = StartupRegistration.IsEnabled();
        _key.PlaceholderText = CredentialStore.Read() is null ? "OpenRouter API key" : "Key saved. Type to replace.";
        foreach (var h in AppSettings.Hotkeys) _hotkey.Items.Add(h.Label);
        _hotkey.SelectedItem = _settings.Hotkey;
        if (_hotkey.SelectedIndex < 0) _hotkey.SelectedIndex = 0;
        _primary.Text = _settings.PrimaryModel;
        _backup.Text = _settings.BackupModel;

        var test = new Button { Text = "Test key", Left = 12, Top = 270, Width = 90 };
        test.Click += async (_, _) => await TestKeyAsync(test);
        var save = new Button { Text = "Save", Left = 277, Top = 270, Width = 75 };
        save.Click += (_, _) => SaveGeneral();
        AcceptButton = save;

        page.Controls.AddRange(new Control[]
        {
            new Label { Left = 12, Top = 10, AutoSize = true, Text = "OpenRouter key (stored in Windows Credential Manager)" }, _key,
            new Label { Left = 12, Top = 60, AutoSize = true, Text = "Main model" }, _primary,
            new Label { Left = 12, Top = 110, AutoSize = true, Text = "Backup model" }, _backup,
            new Label { Left = 12, Top = 160, AutoSize = true, Text = "Shortcut that opens the command list" }, _hotkey,
            _startup, test, save,
        });
        _ = LoadModelsAsync(); // fills the drop-downs; typing a model id works without it
    }

    private async Task LoadModelsAsync()
    {
        try
        {
            var models = await new Core.OpenRouterCatalogue(_http).ModelsAsync();
            if (IsDisposed) return;
            foreach (var m in models) _efforts[m.Id] = m.DefaultEffort;
            var ids = models.Select(m => (object)m.Id).ToArray();
            _primary.Items.AddRange(ids);
            _backup.Items.AddRange(ids);
        }
        catch { /* offline: the boxes stay free text */ }
    }

    private async Task TestKeyAsync(Button button)
    {
        var key = _key.Text.Trim().Length > 0 ? _key.Text.Trim() : CredentialStore.Read();
        if (string.IsNullOrEmpty(key)) { MessageBox.Show("Type a key first.", "Fix My Words"); return; }
        button.Enabled = false;
        try
        {
            await new Core.OpenRouterCatalogue(_http).TestKeyAsync(key);
            MessageBox.Show("The key works.", "Fix My Words");
        }
        catch (Exception e) { MessageBox.Show(Core.FixFailure.From(e).Message, "Fix My Words"); }
        finally { button.Enabled = true; }
    }

    private void SaveGeneral()
    {
        try
        {
            var label = (string)_hotkey.SelectedItem!;
            if (_settings.CommandHotkeys.ContainsValue(label))
            {
                MessageBox.Show("A command already uses that shortcut. Pick another.", "Fix My Words");
                return;
            }
            if (_key.Text.Trim().Length > 0) CredentialStore.Save(_key.Text.Trim());
            StartupRegistration.SetEnabled(_startup.Checked);
            _settings.Hotkey = label;
            // The saved level stays only when the model did not change; a new model gets its listed level, or none.
            var oldPrimary = _settings.PrimaryModel;
            var oldBackup = _settings.BackupModel;
            _settings.PrimaryModel = _primary.Text.Trim();
            _settings.BackupModel = _backup.Text.Trim();
            if (_efforts.TryGetValue(_settings.PrimaryModel, out var pe)) _settings.PrimaryEffort = pe;
            else if (_settings.PrimaryModel != oldPrimary) _settings.PrimaryEffort = null;
            if (_efforts.TryGetValue(_settings.BackupModel, out var be)) _settings.BackupEffort = be;
            else if (_settings.BackupModel != oldBackup) _settings.BackupEffort = null;
            _settings.Save();
            _key.Clear();
            _key.PlaceholderText = "Key saved. Type to replace.";
        }
        catch (Exception e) { MessageBox.Show(e.Message, "Fix My Words"); }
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
        page.Controls.AddRange(new Control[]
        {
            _list,
            B("Add", 12, (_, _) => Add()),
            B("Edit", 44, (_, _) => Edit()),
            B("Delete", 76, (_, _) => Delete()),
            B("Reset this one", 108, (_, _) => Reset(all: false)),
            B("Reset all", 140, (_, _) => Reset(all: true)),
            B("Import…", 188, (_, _) => Import()),
            B("Export…", 220, (_, _) => Export()),
        });
        page.Controls.Add(new Label
        {
            Left = 12, Top = 250, Width = 365, Height = 40,
            Text = "Shortcuts are saved with this PC's settings, not in exported files. Import replaces the whole list.",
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
            (Command.Name.Length > 0 ? Command.Name : "Untitled") + (Hotkey is null ? "" : "   (" + Hotkey + ")");
    }

    private Core.Command? Selected => (_list.SelectedItem as Item)?.Command;

    // Shortcuts that another command or the picker already uses.
    private HashSet<string> Taken(Guid? except) =>
        _settings.CommandHotkeys.Where(kv => kv.Key != except?.ToString()).Select(kv => kv.Value)
            .Append(_settings.Hotkey).ToHashSet();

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
        if (_store.Commands.Count == 1) { MessageBox.Show("Keep at least one command.", "Fix My Words"); return; }
        if (MessageBox.Show("Delete \"" + command.Name + "\"?", "Fix My Words", MessageBoxButtons.YesNo) != DialogResult.Yes) return;
        Save(_store.Commands.Where(c => c.Id != command.Id).ToList(), null, null, removedId: command.Id);
    }

    private void Reset(bool all)
    {
        try
        {
            if (all)
            {
                if (MessageBox.Show("Replace all commands with the built-in ones?", "Fix My Words", MessageBoxButtons.YesNo) != DialogResult.Yes) return;
                _store.Save(Core.BuiltInCommands.All);
            }
            else if (Selected is { BuiltInId: not null } command) _store.ResetToDefault(command);
            else { MessageBox.Show("Only built-in commands have a default to go back to.", "Fix My Words"); return; }
            PruneHotkeys();
            Refill(Selected?.Id);
        }
        catch (Exception e) { MessageBox.Show(e.Message, "Fix My Words"); }
    }

    private void Import()
    {
        using var dialog = new OpenFileDialog { Filter = "Command files (*.json)|*.json|All files|*.*" };
        if (dialog.ShowDialog(this) != DialogResult.OK) return;
        if (MessageBox.Show("Importing replaces all your commands. Continue?", "Fix My Words", MessageBoxButtons.YesNo) != DialogResult.Yes) return;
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
                Core.CommandImportErrorKind.UnsupportedVersion => "That file is from a newer version of Fix My Words.",
                Core.CommandImportErrorKind.Empty => "That file has no commands.",
                Core.CommandImportErrorKind.InvalidCommand => "The command \"" + e.Detail + "\" is too long.",
                _ => "That is not a command file.",
            }, "Fix My Words");
        }
        catch (IOException e) { MessageBox.Show(e.Message, "Fix My Words"); }
    }

    private void Export()
    {
        using var dialog = new SaveFileDialog { Filter = "Command files (*.json)|*.json", FileName = "fix-my-words-commands.json" };
        if (dialog.ShowDialog(this) != DialogResult.OK) return;
        try { _store.ExportFile(dialog.FileName); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { MessageBox.Show(e.Message, "Fix My Words"); }
    }

    private void Save(IReadOnlyList<Core.Command> updated, Guid? id, string? hotkey, Guid? removedId = null)
    {
        try
        {
            _store.Save(updated);
            if (id is { } key)
            {
                if (hotkey is null) _settings.CommandHotkeys.Remove(key.ToString());
                else _settings.CommandHotkeys[key.ToString()] = hotkey;
            }
            if (removedId is { } gone) _settings.CommandHotkeys.Remove(gone.ToString());
            _settings.Save();
            Refill(id);
        }
        catch (Exception e) { MessageBox.Show(e.Message, "Fix My Words"); }
    }

    // After a reset or an import, drop shortcuts of commands that no longer exist.
    private void PruneHotkeys()
    {
        var ids = _store.Commands.Select(c => c.Id.ToString()).ToHashSet();
        foreach (var k in _settings.CommandHotkeys.Keys.Where(k => !ids.Contains(k)).ToList()) _settings.CommandHotkeys.Remove(k);
        try { _settings.Save(); } catch { /* shown on the next explicit save */ }
    }
}
