namespace FixMyWords.Windows;

/// <summary>Small list near the cursor. Enter (or double-click) picks, Esc cancels.</summary>
public sealed class CommandPicker : Form
{
    private readonly ListBox _list = new() { Dock = DockStyle.Fill, BorderStyle = BorderStyle.None, IntegralHeight = false };

    public FixCommand? Chosen { get; private set; }

    public CommandPicker(IReadOnlyList<FixCommand> commands, Point cursor)
    {
        FormBorderStyle = FormBorderStyle.FixedToolWindow;
        Text = "Fix My Words";
        StartPosition = FormStartPosition.Manual;
        ShowInTaskbar = false;
        TopMost = true;
        KeyPreview = true;
        Size = new Size(240, 40 + commands.Count * 20);

        foreach (var c in commands) _list.Items.Add(c);
        _list.DisplayMember = nameof(FixCommand.Name);
        _list.SelectedIndex = 0;
        Controls.Add(_list);

        void Pick() { Chosen = _list.SelectedItem as FixCommand; DialogResult = DialogResult.OK; }
        _list.DoubleClick += (_, _) => Pick();
        KeyDown += (_, e) =>
        {
            if (e.KeyCode == Keys.Enter) { Pick(); e.Handled = true; }
            else if (e.KeyCode == Keys.Escape) { DialogResult = DialogResult.Cancel; e.Handled = true; }
        };
        Deactivate += (_, _) => { if (DialogResult == DialogResult.None) DialogResult = DialogResult.Cancel; };

        var area = Screen.FromPoint(cursor).WorkingArea;
        Location = new Point(
            Math.Clamp(cursor.X + 12, area.Left, Math.Max(area.Left, area.Right - Width)),
            Math.Clamp(cursor.Y + 12, area.Top, Math.Max(area.Top, area.Bottom - Height)));
    }

    protected override void OnShown(EventArgs e) { base.OnShown(e); Activate(); _list.Focus(); }
}
