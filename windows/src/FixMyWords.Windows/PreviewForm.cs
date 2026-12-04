namespace FixMyWords.Windows;

/// <summary>Small panel near the cursor: shows the result, Accept or Cancel.</summary>
public sealed class PreviewForm : Form
{
    private readonly TextBox _text = new()
    {
        Multiline = true, ReadOnly = true, ScrollBars = ScrollBars.Vertical,
        Dock = DockStyle.Fill, BorderStyle = BorderStyle.None,
    };
    private readonly Button _accept = new() { Text = "Accept", DialogResult = DialogResult.OK, AutoSize = true };
    private readonly Button _cancel = new() { Text = "Cancel", DialogResult = DialogResult.Cancel, AutoSize = true };

    public PreviewForm(string result, Point cursor)
    {
        Text = "Fix My Words";
        FormBorderStyle = FormBorderStyle.FixedToolWindow;
        StartPosition = FormStartPosition.Manual;
        ShowInTaskbar = false;
        TopMost = true;
        Size = new Size(420, 220);
        AcceptButton = _accept;
        CancelButton = _cancel;
        _text.Text = result;

        var buttons = new FlowLayoutPanel
        {
            Dock = DockStyle.Bottom, FlowDirection = FlowDirection.RightToLeft,
            AutoSize = true, Padding = new Padding(6),
        };
        buttons.Controls.Add(_cancel);
        buttons.Controls.Add(_accept);
        Controls.Add(_text);
        Controls.Add(buttons);

        // Keep the panel fully on the screen that holds the cursor.
        var area = Screen.FromPoint(cursor).WorkingArea;
        Location = new Point(
            Math.Clamp(cursor.X + 12, area.Left, Math.Max(area.Left, area.Right - Width)),
            Math.Clamp(cursor.Y + 12, area.Top, Math.Max(area.Top, area.Bottom - Height)));
    }
}
