namespace FixMyWords.Windows;

/// <summary>API key (Credential Manager), hotkey from a short safe list, backup model, start at login.</summary>
public sealed class SettingsForm : Form
{
    private readonly TextBox _key = new() { UseSystemPasswordChar = true, Dock = DockStyle.Top };
    private readonly ComboBox _hotkey = new() { DropDownStyle = ComboBoxStyle.DropDownList, Dock = DockStyle.Top };
    private readonly TextBox _backup = new() { Dock = DockStyle.Top, PlaceholderText = "Backup model, e.g. openai/gpt-4o-mini" };
    private readonly CheckBox _startup = new() { Text = "Start Fix My Words at login", AutoSize = true, Dock = DockStyle.Top };
    private readonly AppSettings _settings;

    public SettingsForm(AppSettings settings)
    {
        _settings = settings;
        Text = "Fix My Words settings";
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = MinimizeBox = false;
        StartPosition = FormStartPosition.CenterScreen;
        ClientSize = new Size(380, 250);
        Padding = new Padding(12);

        var save = new Button { Text = "Save", DialogResult = DialogResult.OK, Dock = DockStyle.Bottom };
        save.Click += (_, _) => Save();
        AcceptButton = save;

        _startup.Checked = StartupRegistration.IsEnabled();
        _key.PlaceholderText = CredentialStore.Read() is null ? "OpenRouter API key" : "Key saved. Type to replace.";
        foreach (var h in AppSettings.Hotkeys) _hotkey.Items.Add(h.Label);
        _hotkey.SelectedItem = settings.Hotkey;
        if (_hotkey.SelectedIndex < 0) _hotkey.SelectedIndex = 0;
        _backup.Text = settings.BackupModel;

        // Dock order: later-added controls dock first, so add bottom-up.
        Controls.Add(save);
        Controls.Add(_startup);
        Controls.Add(_backup);
        Controls.Add(new Label { Text = "Backup model", AutoSize = true, Dock = DockStyle.Top });
        Controls.Add(_hotkey);
        Controls.Add(new Label { Text = "Shortcut", AutoSize = true, Dock = DockStyle.Top });
        Controls.Add(_key);
        Controls.Add(new Label { Text = "OpenRouter key (stored in Windows Credential Manager)", AutoSize = true, Dock = DockStyle.Top });
    }

    private void Save()
    {
        try
        {
            if (_key.Text.Trim().Length > 0) CredentialStore.Save(_key.Text.Trim());
            StartupRegistration.SetEnabled(_startup.Checked);
            _settings.Hotkey = (string)_hotkey.SelectedItem!;
            _settings.BackupModel = _backup.Text.Trim();
            _settings.Save();
        }
        catch (Exception e) { MessageBox.Show(e.Message, "Fix My Words"); }
    }
}
