using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>
/// Small panel near the cursor. Shows the text growing while the fix streams in, then the changes
/// (red removed, green added). A failure shows its message and the action button from the error table.
/// </summary>
public sealed class PreviewForm : Form
{
    private readonly RichTextBox _text = new()
    {
        ReadOnly = true, ScrollBars = RichTextBoxScrollBars.Vertical,
        Dock = DockStyle.Fill, BorderStyle = BorderStyle.None, BackColor = SystemColors.Window,
    };
    private readonly Button _accept = new() { Text = Strings.Accept, DialogResult = DialogResult.OK, AutoSize = true, Enabled = false };
    private readonly Button _cancel = new() { Text = Strings.Cancel, DialogResult = DialogResult.Cancel, AutoSize = true };
    private readonly Button _action = new() { AutoSize = true, Visible = false };
    private readonly TaskCompletionSource<Core.FailureAction?> _closed = new();
    private readonly System.Windows.Forms.Timer _autoClose = new() { Interval = 2000 };
    private readonly Point _anchor;
    private readonly bool _activate;
    private bool _finished;

    /// <summary>Completes when the panel closes: null for Accept or Cancel, or the action button the user pressed.</summary>
    public Task<Core.FailureAction?> Outcome => _closed.Task;

    /// <summary>True when the user pressed Accept on a finished result, or Copy after a refused paste.</summary>
    public bool Accepted { get; private set; }

    /// <summary>Raised when the user cancels or closes while the fix is still running.</summary>
    public event Action? Cancelled;

    /// <param name="activate">
    /// False opens the panel without taking the focus, so keys the user types in another window cannot press
    /// its buttons. A click still works, and once clicked the panel is active as usual (Esc closes it).
    /// </param>
    public PreviewForm(Point cursor, bool activate = true)
    {
        _activate = activate;
        AutoScaleDimensions = new SizeF(96F, 96F); // scale with the DPI of the screen it opens on
        AutoScaleMode = AutoScaleMode.Dpi;
        Text = Strings.AppName;
        FormBorderStyle = FormBorderStyle.FixedToolWindow;
        StartPosition = FormStartPosition.Manual;
        ShowInTaskbar = false;
        if (activate) TopMost = true; // the TopMost property activates the window; see CreateParams otherwise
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
        buttons.Controls.Add(_action);
        Controls.Add(_text);
        Controls.Add(buttons);

        // Screen readers and keyboard: named controls, reading order text then buttons, Enter accepts, Esc cancels.
        _text.Named(Strings.AccessResult);
        _accept.Named(Strings.Accept);
        _cancel.Named(Strings.Cancel);
        _action.Named(Strings.ActionRetry);
        A11y.Order(_text, buttons);
        A11y.Order(_action, _accept, _cancel);
        ActiveControl = _text;

        _anchor = cursor;

        // The panel is shown with Show, not ShowDialog. A button's DialogResult closes only a form shown with
        // ShowDialog, so each button closes the panel itself. Enter (AcceptButton) and Esc (CancelButton) click
        // these buttons, so they close it too. Setting DialogResult first keeps the result right either way.
        _accept.Click += (_, _) => { DialogResult = DialogResult.OK; Close(); };
        _cancel.Click += (_, _) => { DialogResult = DialogResult.Cancel; Close(); };

        _autoClose.Tick += (_, _) => Close();
        FormClosed += (_, _) =>
        {
            _autoClose.Dispose();
            Accepted = DialogResult == DialogResult.OK && _accept.Enabled;
            if (!Accepted && !_finished) Cancelled?.Invoke();
            _closed.TrySetResult(null);
        };
    }

    /// <summary>Shows the text so far, plain.</summary>
    public void ShowPartial(string textSoFar)
    {
        if (!IsDisposed) _text.Text = textSoFar;
    }

    /// <summary>Shows the finished result as word changes (plain text when there is no diff) and enables Accept.</summary>
    public void ShowResult(Core.FixResult result)
    {
        if (IsDisposed) return;
        _finished = true;
        _text.Clear();
        if (result.Diff.Count == 0) _text.Text = result.Result;
        else foreach (var span in result.Diff) AppendSpan(span);
        _accept.Enabled = true;
        _accept.Focus();
        A11y.Announce(this, Strings.AnnounceResultReady + " " + result.Result);
    }

    /// <summary>Shows Strings.NoChanges and closes after 2 seconds.</summary>
    public void ShowNoChanges()
    {
        if (IsDisposed) return;
        _finished = true;
        _text.Text = Strings.NoChanges;
        A11y.Announce(this, Strings.NoChanges);
        _autoClose.Start();
    }

    /// <summary>Shows the message and, when the table has one, its button. Without a button it closes after 2 seconds.</summary>
    public void ShowFailure(Core.FixFailure failure)
    {
        if (IsDisposed) return;
        _finished = true;
        _text.Text = failure.Message; // plain text only: the message may carry the provider's words
        A11y.Announce(this, failure.Message);
        if (failure.Action is not { } action) { _autoClose.Start(); return; }

        _action.Text = action switch
        {
            Core.FailureAction.OpenSettings => Strings.ActionOpenSettings,
            Core.FailureAction.OpenOpenRouter => Strings.ActionOpenOpenRouter,
            Core.FailureAction.OpenSystemSettings => Strings.ActionOpenWindowsSettings,
            _ => Strings.ActionRetry,
        };
        _action.Visible = true;
        _action.Click += (_, _) =>
        {
            _closed.TrySetResult(action);
            Close();
        };
        _action.Focus();
    }

    /// <summary>Shows a message that stays until the user closes it (Esc or Cancel).</summary>
    public void ShowMessage(string message)
    {
        if (IsDisposed) return;
        _finished = true;
        _text.Text = message;
        A11y.Announce(this, message);
        _cancel.Text = Strings.Close;
        _cancel.Focus();
    }

    /// <summary>
    /// The paste was refused: says so, shows the result, and offers Copy in place of Accept.
    /// Nothing is on the clipboard until the user presses Copy. Copy is not given the focus: the user may be
    /// typing in another window, and focusing a control would also activate the panel. Open the panel with
    /// activate: false.
    /// </summary>
    /// <param name="shortcut">The main shortcut's label. Pressing it while this panel is open calls <see cref="TakeFocus"/>.</param>
    public void ShowPasteRefused(string result, string shortcut)
    {
        if (IsDisposed) return;
        _finished = true;
        var reach = Strings.PasteRefusedReach(shortcut);
        _text.Text = Strings.PasteRefused + " " + reach + Environment.NewLine + Environment.NewLine + result; // plain text only
        _accept.Text = Strings.Copy;
        _accept.Named(Strings.Copy);
        _accept.Enabled = true;
        _cancel.Text = Strings.Close;
        A11y.Announce(this, Strings.PasteRefused + " " + reach);
    }

    /// <summary>
    /// Brings the panel to the front with Copy focused. For a deliberate shortcut press only, so keyboard and
    /// screen-reader users can reach a panel that opened without the focus.
    /// </summary>
    public void TakeFocus()
    {
        if (IsDisposed) return;
        Activate();
        _accept.Focus();
    }

    private void AppendSpan(Core.DiffSpan span)
    {
        _text.SelectionStart = _text.TextLength;
        switch (span.Kind)
        {
            case Core.DiffKind.Removed:
                _text.SelectionColor = Color.Firebrick;
                _text.SelectionFont = new Font(_text.Font, FontStyle.Strikeout);
                break;
            case Core.DiffKind.Added:
                _text.SelectionColor = Color.ForestGreen;
                _text.SelectionFont = new Font(_text.Font, FontStyle.Bold);
                break;
            default:
                _text.SelectionColor = _text.ForeColor;
                _text.SelectionFont = _text.Font;
                break;
        }
        _text.AppendText(span.Text);
    }

    protected override bool ShowWithoutActivation => !_activate;

    // Without activation, stay on top through the window style: setting TopMost would activate the window.
    protected override CreateParams CreateParams
    {
        get
        {
            const int WS_EX_TOPMOST = 0x00000008;
            var cp = base.CreateParams;
            if (!_activate) cp.ExStyle |= WS_EX_TOPMOST;
            return cp;
        }
    }

    // Placed in OnLoad, after the form has scaled to this screen's DPI, so Width and Height are real pixels.
    protected override void OnLoad(EventArgs e)
    {
        base.OnLoad(e);
        Location = DpiPlacement.Near(_anchor, Size);
    }
}
