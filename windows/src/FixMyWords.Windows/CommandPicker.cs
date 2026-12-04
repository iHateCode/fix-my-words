using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>Small list near the cursor. Enter (or double-click) picks, Esc cancels.</summary>
public sealed class CommandPicker : Form
{
    private readonly ListBox _list = new() { Dock = DockStyle.Fill, BorderStyle = BorderStyle.None, IntegralHeight = false };

    private readonly Point _anchor;

    public Core.Command? Chosen { get; private set; }

    public CommandPicker(IReadOnlyList<Core.Command> commands, Point cursor)
    {
        FormBorderStyle = FormBorderStyle.FixedToolWindow;
        AutoScaleDimensions = new SizeF(96F, 96F); // scale with the DPI of the screen it opens on
        AutoScaleMode = AutoScaleMode.Dpi;
        Text = Strings.AppName;
        StartPosition = FormStartPosition.Manual;
        ShowInTaskbar = false;
        TopMost = true;
        KeyPreview = true;
        Size = new Size(240, 40 + commands.Count * 20);

        foreach (var c in commands) _list.Items.Add(c);
        _list.Format += (_, e) => e.Value = ((Core.Command)e.ListItem!).Name is { Length: > 0 } n ? n : Strings.Untitled;
        _list.FormattingEnabled = true;
        _list.SelectedIndex = 0;
        Controls.Add(_list);
        _list.Named(Strings.AccessCommandList, "Arrow keys choose, Enter runs, Escape cancels");
        ActiveControl = _list;

        void Pick() { Chosen = _list.SelectedItem as Core.Command; DialogResult = DialogResult.OK; }
        _list.DoubleClick += (_, _) => Pick();
        KeyDown += (_, e) =>
        {
            if (e.KeyCode == Keys.Enter) { Pick(); e.Handled = true; }
            else if (e.KeyCode == Keys.Escape) { DialogResult = DialogResult.Cancel; e.Handled = true; }
        };
        Deactivate += (_, _) => { if (DialogResult == DialogResult.None) DialogResult = DialogResult.Cancel; };

        _anchor = cursor;
    }

    // Placed in OnLoad, after the form has scaled to this screen's DPI, so Width and Height are real pixels.
    protected override void OnLoad(EventArgs e)
    {
        base.OnLoad(e);
        Location = DpiPlacement.Near(_anchor, Size);
    }

    protected override void OnShown(EventArgs e) { base.OnShown(e); Activate(); _list.Focus(); }
}
