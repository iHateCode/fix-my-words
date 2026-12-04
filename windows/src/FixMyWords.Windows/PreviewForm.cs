namespace FixMyWords.Windows;

/// <summary>Small panel near the cursor: shows the changes (red removed, green added), Accept or Cancel.</summary>
public sealed class PreviewForm : Form
{
    private readonly RichTextBox _text = new()
    {
        ReadOnly = true, ScrollBars = RichTextBoxScrollBars.Vertical,
        Dock = DockStyle.Fill, BorderStyle = BorderStyle.None, BackColor = SystemColors.Window,
    };
    private readonly Button _accept = new() { Text = "Accept", DialogResult = DialogResult.OK, AutoSize = true };
    private readonly Button _cancel = new() { Text = "Cancel", DialogResult = DialogResult.Cancel, AutoSize = true };

    public PreviewForm(string original, string result, IWordDiff diff, Point cursor)
    {
        Text = "Fix My Words";
        FormBorderStyle = FormBorderStyle.FixedToolWindow;
        StartPosition = FormStartPosition.Manual;
        ShowInTaskbar = false;
        TopMost = true;
        Size = new Size(420, 220);
        AcceptButton = _accept;
        CancelButton = _cancel;

        if (!TryShowDiff(original, result, diff)) _text.Text = result; // plain result as fallback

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

    private bool TryShowDiff(string original, string result, IWordDiff diff)
    {
        try
        {
            var parts = diff.Diff(original, result);
            // A single "added" part means the differ gave up (too large): show the plain result.
            if (parts.Count == 0 || (parts.Count == 1 && parts[0].Kind == DiffKind.Added && original.Length > 0)) return false;
            foreach (var part in parts)
            {
                _text.SelectionStart = _text.TextLength;
                switch (part.Kind)
                {
                    case DiffKind.Removed:
                        _text.SelectionColor = Color.Firebrick;
                        _text.SelectionFont = new Font(_text.Font, FontStyle.Strikeout);
                        break;
                    case DiffKind.Added:
                        _text.SelectionColor = Color.ForestGreen;
                        _text.SelectionFont = new Font(_text.Font, FontStyle.Bold);
                        break;
                    default:
                        _text.SelectionColor = _text.ForeColor;
                        _text.SelectionFont = _text.Font;
                        break;
                }
                _text.AppendText(part.Text);
            }
            return true;
        }
        catch { _text.Clear(); return false; }
    }
}
