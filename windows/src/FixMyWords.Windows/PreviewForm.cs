namespace FixMyWords.Windows;

/// <summary>
/// Small panel near the cursor. Shows the text growing while the fix streams in, then the changes
/// (red removed, green added) when done. Accept is enabled only when the result is complete.
/// </summary>
public sealed class PreviewForm : Form
{
    private readonly RichTextBox _text = new()
    {
        ReadOnly = true, ScrollBars = RichTextBoxScrollBars.Vertical,
        Dock = DockStyle.Fill, BorderStyle = BorderStyle.None, BackColor = SystemColors.Window,
    };
    private readonly Button _accept = new() { Text = "Accept", DialogResult = DialogResult.OK, AutoSize = true, Enabled = false };
    private readonly Button _cancel = new() { Text = "Cancel", DialogResult = DialogResult.Cancel, AutoSize = true };
    private readonly string _original;
    private readonly IWordDiff _diff;
    private readonly TaskCompletionSource<bool> _closed = new();

    /// <summary>Completes with true when the user accepted a finished result.</summary>
    public Task<bool> Outcome => _closed.Task;

    /// <summary>Raised when the user cancels or closes while the fix is still running.</summary>
    public event Action? Cancelled;

    public PreviewForm(string original, IWordDiff diff, Point cursor)
    {
        _original = original;
        _diff = diff;
        Text = "Fix My Words";
        FormBorderStyle = FormBorderStyle.FixedToolWindow;
        StartPosition = FormStartPosition.Manual;
        ShowInTaskbar = false;
        TopMost = true;
        Size = new Size(420, 220);
        AcceptButton = _accept;
        CancelButton = _cancel;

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

        FormClosed += (_, _) =>
        {
            var accepted = DialogResult == DialogResult.OK && _accept.Enabled;
            if (!accepted) Cancelled?.Invoke();
            _closed.TrySetResult(accepted);
        };
    }

    /// <summary>Shows the text so far, plain.</summary>
    public void ShowPartial(string textSoFar)
    {
        if (IsDisposed) return;
        _text.Text = textSoFar;
    }

    /// <summary>Shows the finished result as word changes and enables Accept.</summary>
    public void Complete(string result)
    {
        if (IsDisposed) return;
        _text.Clear();
        if (!TryShowDiff(result)) _text.Text = result; // plain result as fallback
        _accept.Enabled = true;
        _accept.Focus();
    }

    private bool TryShowDiff(string result)
    {
        try
        {
            var parts = _diff.Diff(_original, result);
            // A single "added" part means the differ gave up (too large): show the plain result.
            if (parts.Count == 0 || (parts.Count == 1 && parts[0].Kind == DiffKind.Added && _original.Length > 0)) return false;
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
