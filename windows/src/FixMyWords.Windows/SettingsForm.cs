namespace FixMyWords.Windows;

/// <summary>Minimal settings: API key (Credential Manager) and start at login.</summary>
public sealed class SettingsForm : Form
{
    private readonly TextBox _key = new() { UseSystemPasswordChar = true, Dock = DockStyle.Top };
    private readonly CheckBox _startup = new() { Text = "Start Fix My Words at login", AutoSize = true, Dock = DockStyle.Top };

    public SettingsForm()
    {
        Text = "Fix My Words settings";
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = MinimizeBox = false;
        StartPosition = FormStartPosition.CenterScreen;
        ClientSize = new Size(380, 150);
        Padding = new Padding(12);

        var save = new Button { Text = "Save", DialogResult = DialogResult.OK, Dock = DockStyle.Bottom };
        save.Click += (_, _) => Save();
        AcceptButton = save;

        _startup.Checked = StartupRegistration.IsEnabled();
        _key.PlaceholderText = CredentialStore.Read() is null ? "OpenRouter API key" : "Key saved. Type to replace.";

        Controls.Add(save);
        Controls.Add(_startup);
        Controls.Add(new Label { Text = "OpenRouter key (stored in Windows Credential Manager)", AutoSize = true, Dock = DockStyle.Top });
        Controls.Add(_key);
        // Dock order: later-added controls dock first, so reverse the visual order.
        Controls.SetChildIndex(_key, 0);
    }

    private void Save()
    {
        try
        {
            if (_key.Text.Trim().Length > 0) CredentialStore.Save(_key.Text.Trim());
            StartupRegistration.SetEnabled(_startup.Checked);
        }
        catch (Exception e) { MessageBox.Show(e.Message, "Fix My Words"); }
    }
}
