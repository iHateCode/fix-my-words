using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>
/// Small panel near the cursor, laid out like the Mac's. While the fix streams in it shows the text growing; the
/// review shows two columns, Changes (removed words struck through on soft red, added words on soft green) and
/// New version, with Discard, Copy and Replace. A failure shows its message and the action button from the error table.
/// </summary>
public sealed class PreviewForm : Form
{
    private const int Pad = 14, NarrowWidth = 440, ReviewWidth = 840, NarrowHeight = 190, MaxBoxHeight = 320, MaxPanelHeight = 480;

    private readonly PanelHeader _header;
    private readonly RichTextBox _text = NewBox();
    private readonly RichTextBox _changes = NewBox(), _clean = NewBox();
    private readonly Spinner _spinner = new() { Margin = new Padding(0, 5, 6, 0), Visible = false };
    private readonly Label _workingLabel = new() { Text = Strings.Working, AutoSize = true, ForeColor = SystemColors.GrayText, Margin = new Padding(0, 6, 0, 0), Visible = false };
    private readonly TableLayoutPanel _columns = new() { Dock = DockStyle.Fill, ColumnCount = 2, RowCount = 2, Visible = false };
    private readonly Label _note = new() { Dock = DockStyle.Bottom, AutoSize = true, ForeColor = SystemColors.GrayText, Visible = false, Padding = new Padding(0, 4, 0, 4) };
    private readonly PanelButton _accept = new(primary: true) { Text = Strings.Replace, Enabled = false, Visible = false };
    private readonly PanelButton _copy = new() { Text = Strings.Copy, Visible = false };
    private readonly PanelButton _cancel = new() { Text = Strings.Cancel };
    private readonly PanelButton _action = new(primary: true) { Visible = false };
    private readonly TaskCompletionSource<Core.FailureAction?> _closed = new();
    private readonly System.Windows.Forms.Timer _autoClose = new() { Interval = 2000 };
    private readonly Point _anchor;
    private readonly bool _activate;
    private bool _finished;
    private bool _refused;
    // Placement is decided once, for the largest size the panel will reach, as on the Mac (PanelPlacement): the side
    // (below or above the cursor) and the left edge stay put while it streams and widens. _edge is the top when the
    // panel hangs below, the bottom when it sits above.
    private int _x, _edge;
    private bool _above, _placing, _dragged;
    private TableLayoutPanel _footer = null!;
    private Font? _strike;
    private bool _wide;

    /// <summary>Completes when the panel closes: null for Replace, Copy or Discard, or the action button the user pressed.</summary>
    public Task<Core.FailureAction?> Outcome => _closed.Task;

    /// <summary>True when the user pressed Replace on a finished result, or Copy after a refused paste.</summary>
    public bool Accepted { get; private set; }

    /// <summary>True when the user pressed Copy on a finished review: the result is to be copied, not pasted.</summary>
    public bool Copied { get; private set; }

    /// <summary>Raised when the user cancels or closes while the fix is still running.</summary>
    public event Action? Cancelled;

    /// <param name="activate">
    /// False opens the panel without taking the focus, so keys the user types in another window cannot press
    /// its buttons. A click still works, and once clicked the panel is active as usual (Esc closes it).
    /// </param>
    /// <param name="title">The panel's title: the command's name, as on the Mac. The app name when null.</param>
    public PreviewForm(Point cursor, bool activate = true, string? title = null)
    {
        _activate = activate;
        AutoScaleDimensions = new SizeF(96F, 96F); // scale with the DPI of the screen it opens on
        AutoScaleMode = AutoScaleMode.Dpi;
        Text = Strings.AppName;
        StartPosition = FormStartPosition.Manual;
        ShowInTaskbar = false;
        if (activate) TopMost = true; // the TopMost property activates the window; see CreateParams otherwise
        PanelChrome.Style(this, Pad);
        ResizeRedraw = true; // the painted border (Windows 10) is redrawn as the panel grows
        ClientSize = new Size(NarrowWidth, NarrowHeight);
        AcceptButton = _accept;
        CancelButton = _cancel;
        _header = new PanelHeader(string.IsNullOrWhiteSpace(title) ? Strings.AppName : title);

        _columns.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));
        _columns.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));
        _columns.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        _columns.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
        _changes.Margin = new Padding(0, 0, 7, 0);
        _clean.Margin = new Padding(7, 0, 0, 0);
        _columns.Controls.Add(Caption(Strings.ChangesCaption, new Padding(0, 0, 7, 4)), 0, 0);
        _columns.Controls.Add(Caption(Strings.NewVersionCaption, new Padding(7, 0, 0, 4)), 1, 0);
        _columns.Controls.Add(_changes, 0, 1);
        _columns.Controls.Add(_clean, 1, 1);

        var buttons = new FlowLayoutPanel
        {
            // WrapContents off: an AutoSize flow panel inside an AutoSize table column is measured with a narrow width
            // first, and with wrapping on it then stacks its buttons in a column.
            FlowDirection = FlowDirection.LeftToRight, WrapContents = false, AutoSize = true, Anchor = AnchorStyles.Right,
            Margin = new Padding(0), Padding = new Padding(0, 6, 0, 0),
        };
        // The spinner sits at the left of the button row, as on the Mac.
        var working = new FlowLayoutPanel { WrapContents = false, AutoSize = true, Anchor = AnchorStyles.Left, Margin = new Padding(0), Padding = new Padding(0, 6, 0, 0) };
        working.Controls.Add(_spinner);
        working.Controls.Add(_workingLabel);
        _footer = new TableLayoutPanel { Dock = DockStyle.Bottom, AutoSize = true, ColumnCount = 2, RowCount = 1 };
        _footer.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        _footer.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
        _footer.Controls.Add(working, 0, 0);
        _footer.Controls.Add(buttons, 1, 0);
        // Left to right: Discard, Copy, the failure action, Replace (the main button, on the right), as on the Mac
        // (PreviewView: Discard, Copy, Replace). A right-to-left flow panel puts buttons that were hidden and later
        // shown in a different order, so the order is stated here and the flow runs left to right.
        buttons.Controls.Add(_cancel);
        buttons.Controls.Add(_copy);
        buttons.Controls.Add(_action);
        buttons.Controls.Add(_accept);
        var body = new Panel { Dock = DockStyle.Fill };
        body.Controls.Add(_text);
        body.Controls.Add(_columns);
        // Fill first, then the edges: the later a control is added, the closer to the window edge it docks.
        Controls.Add(body);
        Controls.Add(_note);
        Controls.Add(_footer);
        Controls.Add(_header);

        // Screen readers and keyboard: named controls, reading order text then buttons, Enter replaces, Esc discards.
        _text.Named(Strings.AccessResult);
        _changes.Named(Strings.ChangesCaption);
        _clean.Named(Strings.NewVersionCaption);
        _accept.Named(Strings.Replace);
        _copy.Named(Strings.Copy);
        _cancel.Named(Strings.Cancel);
        _spinner.AccessibleRole = AccessibleRole.None;
        _action.Named(Strings.ActionRetry);
        A11y.Order(_text, _changes, _clean, buttons);
        A11y.Order(_action, _accept, _copy, _cancel);
        ActiveControl = _text;

        _anchor = cursor;
        KeyPreview = true;
        KeyDown += OnKey;

        // The panel is shown with Show, not ShowDialog. A button's DialogResult closes only a form shown with
        // ShowDialog, so each button closes the panel itself. Enter (AcceptButton) and Esc (CancelButton) click
        // these buttons, so they close it too. Setting DialogResult first keeps the result right either way.
        _accept.Click += (_, _) => { DialogResult = DialogResult.OK; Close(); };
        _cancel.Click += (_, _) => { DialogResult = DialogResult.Cancel; Close(); };
        _copy.Click += (_, _) => { Copied = true; DialogResult = DialogResult.Cancel; Close(); };
        _header.CloseClicked += () => _cancel.PerformClick(); // does what Esc does, so nothing is pasted

        _autoClose.Tick += (_, _) => Close();
        FormClosed += (_, _) =>
        {
            StopWorking();
            _autoClose.Dispose();
            Accepted = DialogResult == DialogResult.OK && _accept.Enabled;
            if (!Accepted && !_finished) Cancelled?.Invoke();
            _closed.TrySetResult(null);
        };
    }

    private static RichTextBox NewBox() => new ReadOnlyBox()
    {
        ReadOnly = true, ScrollBars = RichTextBoxScrollBars.Vertical, Dock = DockStyle.Fill,
        BorderStyle = BorderStyle.None, BackColor = SystemColors.Window, DetectUrls = false,
    };

    // A title sits over its box with the same left margin, so title and text start at the same edge.
    private static CaptionLabel Caption(string text, Padding margin) => new()
    {
        Text = text, AutoSize = true, ForeColor = SystemColors.GrayText, Margin = margin,
    };

    // Ctrl+C copies the result, as Command-C does on the Mac, unless the user has selected some text to copy.
    private void OnKey(object? sender, KeyEventArgs e)
    {
        if (e is not { Control: true, KeyCode: Keys.C }) return;
        if (ActiveControl is RichTextBox { SelectionLength: > 0 }) return;
        var button = _copy.Visible && _copy.Enabled ? _copy : _refused && _accept.Visible && _accept.Enabled ? _accept : null;
        if (button is null) return;
        button.PerformClick();
        e.Handled = e.SuppressKeyPress = true;
    }

    /// <summary>Shows the text so far, plain.</summary>
    public void ShowPartial(string textSoFar)
    {
        if (IsDisposed) return;
        _text.Text = textSoFar;
        FitToContent();
    }

    /// <summary>
    /// Shows the spinner and "Working…" while the request runs and the text streams in, and tells a screen reader
    /// once. It does not move the focus. It stays while the text streams in, like the Mac's, and goes away when the result is complete, on a failure, Cancel or closing.
    /// </summary>
    public void ShowWorking()
    {
        if (IsDisposed || _finished) return;
        _spinner.Visible = _workingLabel.Visible = true;
        // After the focus announcement for the opening panel, which would otherwise cut it off.
        BeginInvoke(() => { if (!IsDisposed && _spinner.Visible) A11y.Announce(this, Strings.AnnounceWorking); });
    }

    private void StopWorking()
    {
        _spinner.Visible = _workingLabel.Visible = false;
    }

    /// <summary>Shows the finished result as two columns, Changes and New version (one plain box when too long to highlight).</summary>
    public void ShowResult(Core.FixResult result)
    {
        if (IsDisposed) return;
        StopWorking();
        _finished = true;
        foreach (var box in new[] { _text, _changes, _clean }) if (box is ReadOnlyBox r) r.CaretHidden = false;
        var notes = new List<string>();
        if (result.Diff.Count == 0)
        {
            _text.Text = DisplayText(result.Result);
            notes.Add(Strings.TooLongToHighlight);
        }
        else
        {
            _changes.Clear();
            foreach (var span in result.Diff) AppendSpan(_changes, span);
            _clean.Text = DisplayText(result.Result);
            _text.Visible = false;
            _columns.Visible = true;
            SetWide(true);
        }
        if (result.UsedBackup) notes.Add(Strings.BackupNote);
        ShowNote(string.Join(Environment.NewLine, notes));
        FitToContent();

        _cancel.Text = Strings.Discard;
        _cancel.Named(Strings.Discard);
        _copy.Visible = true;
        _accept.Visible = true;
        _accept.Enabled = true;
        _accept.Focus();
        A11y.Announce(this, Strings.AnnounceResultReady + " " + result.Result);
    }

    /// <summary>Shows Strings.NoChanges and closes after 2 seconds.</summary>
    public void ShowNoChanges()
    {
        if (IsDisposed) return;
        StopWorking();
        _finished = true;
        _text.Text = Strings.NoChanges;
        FitToContent();
        A11y.Announce(this, Strings.NoChanges);
        _autoClose.Start();
    }

    /// <summary>Shows the message and, when the table has one, its button. Without a button it closes after 2 seconds.</summary>
    public void ShowFailure(Core.FixFailure failure)
    {
        if (IsDisposed) return;
        StopWorking();
        _finished = true;
        if (_text is ReadOnlyBox failBox) failBox.CaretHidden = false;
        _text.Text = failure.Message; // plain text only: the message may carry the provider's words
        FitToContent();
        A11y.Announce(this, failure.Message);
        if (failure.Action is not { } action) { _autoClose.Start(); return; }

        _action.Text = action switch
        {
            Core.FailureAction.OpenSettings => Strings.ActionOpenSettings,
            Core.FailureAction.OpenOpenRouter => Strings.ActionOpenOpenRouter,
            Core.FailureAction.OpenSystemSettings => Strings.ActionOpenWindowsSettings,
            _ => Strings.ActionRetry,
        };
        _action.Named(_action.Text);
        _action.Visible = true;
        _action.Click += (_, _) =>
        {
            _closed.TrySetResult(action);
            Close();
        };
        _action.Focus();
    }

    /// <summary>Shows a message that stays until the user closes it (Esc or Close).</summary>
    public void ShowMessage(string message)
    {
        if (IsDisposed) return;
        StopWorking();
        _finished = true;
        if (_text is ReadOnlyBox messageBox) messageBox.CaretHidden = false;
        _text.Text = message;
        FitToContent();
        A11y.Announce(this, message);
        _cancel.Text = Strings.Close;
        _cancel.Focus();
    }

    /// <summary>
    /// The paste was refused: says so, shows the result, and offers Copy as the main button.
    /// Nothing is on the clipboard until the user presses Copy. Copy is not given the focus: the user may be
    /// typing in another window, and focusing a control would also activate the panel. Open the panel with
    /// activate: false.
    /// </summary>
    /// <param name="shortcut">The main shortcut's label. Pressing it while this panel is open calls <see cref="TakeFocus"/>.</param>
    public void ShowPasteRefused(string result, string shortcut)
    {
        if (IsDisposed) return;
        StopWorking();
        _finished = true;
        var reach = Strings.PasteRefusedReach(shortcut);
        _text.Text = Strings.PasteRefused + " " + reach + Environment.NewLine + Environment.NewLine + DisplayText(result); // plain text only
        FitToContent();
        _refused = true;
        if (_text is ReadOnlyBox refusedBox) refusedBox.CaretHidden = false;
        _accept.Text = Strings.Copy;
        _accept.Named(Strings.Copy);
        _accept.Visible = true;
        _accept.Enabled = true;
        _cancel.Text = Strings.Close;
        SetWide(false);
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

    private void ShowNote(string text)
    {
        _note.Text = text;
        _note.Visible = text.Length > 0;
    }

    // The review is two columns wide; the other states are one narrow column. Only the width is set here; the
    // height follows the text (FitToContent).
    private void SetWide(bool wide)
    {
        if (_wide == wide) return;
        _wide = wide;
        var width = wide ? ReviewWidth : NarrowWidth;
        if (!IsHandleCreated) { ClientSize = new Size(width, ClientSize.Height); return; }
        ClientSize = new Size(PanelChrome.Scale(this, width), ClientSize.Height);
        FitToContent();
    }

    /// <summary>The text as shown: without the spaces and line breaks the selection started and ended with, so both review columns read the same. What is pasted is unchanged.</summary>
    private static string DisplayText(string text) => Core.TextCleanup.SplitEdges(text).Core;

    // Sizes the text area to its content, like the Mac: about two lines at least, 320 points at most (then it scrolls),
    // and keeps the left and top edges where they are, pulling the panel back onto the screen.
    private void FitToContent()
    {
        if (!IsHandleCreated || IsDisposed) return;
        var font = _text.Font;
        var flags = TextFormatFlags.WordBreak | TextFormatFlags.NoPadding | TextFormatFlags.TextBoxControl;
        int Measure(string s, int width) => s.Length == 0 ? 0
            : TextRenderer.MeasureText(s, font, new Size(Math.Max(width - PanelChrome.Scale(this, 10), 50), int.MaxValue), flags).Height;
        var inner = ClientSize.Width - Padding.Horizontal;
        int textHeight, captionHeight = 0;
        if (_columns.Visible)
        {
            var columnWidth = (inner - PanelChrome.Scale(this, 14)) / 2;
            textHeight = Math.Max(Measure(_changes.Text, columnWidth), Measure(_clean.Text, columnWidth));
            captionHeight = font.Height + PanelChrome.Scale(this, 4);
        }
        else textHeight = Measure(_text.Text, inner);
        var line = font.Height;
        var note = _note.Visible ? _note.PreferredSize.Height : 0;
        var others = Padding.Vertical + _header.Height + _footer.PreferredSize.Height + note + captionHeight;
        var floor = 2 * line + PanelChrome.Scale(this, 8);
        // At most 320 points, and never so tall that the whole panel, buttons included, is taller than the screen
        // (a short screen at a high scale): the text then scrolls sooner.
        var ceiling = Math.Max(floor, Math.Min(PanelChrome.Scale(this, MaxBoxHeight), WorkingArea().Height - others));
        var box = Math.Clamp(textHeight + line, floor, ceiling); // one spare line
        ClientSize = new Size(ClientSize.Width, others + box);
        ApplyPlacement();
    }

    // The screen the cursor is on; once the user drags the panel, the screen the panel is on, as on the Mac.
    private Rectangle WorkingArea() => (_dragged ? Screen.FromControl(this) : Screen.FromPoint(_anchor)).WorkingArea;

    // The fixed edge stays put, then the panel is shifted (never shrunk) onto the screen.
    private void ApplyPlacement()
    {
        var area = WorkingArea();
        var top = _above ? _edge - Height : _edge;
        _placing = true;
        try
        {
            Location = new Point(Math.Clamp(_x, area.Left, Math.Max(area.Left, area.Right - Width)),
                                 Math.Clamp(top, area.Top, Math.Max(area.Top, area.Bottom - Height)));
        }
        finally { _placing = false; }
    }

    // A panel the user dragged somewhere stays there while it grows.
    protected override void OnMove(EventArgs e)
    {
        base.OnMove(e);
        if (_placing || !IsHandleCreated) return;
        _dragged = true;
        _x = Left;
        _edge = _above ? Top + Height : Top;
    }

    /// <summary>Removed words struck through on soft red, added words on soft green: readable without colour.</summary>
    private void AppendSpan(RichTextBox box, Core.DiffSpan span)
    {
        box.SelectionStart = box.TextLength;
        switch (span.Kind)
        {
            case Core.DiffKind.Removed:
                box.SelectionBackColor = Color.FromArgb(255, 206, 203); // system red at a quarter strength on white
                box.SelectionFont = _strike ??= new Font(box.Font, FontStyle.Strikeout); // one font for every removed word
                break;
            case Core.DiffKind.Added:
                box.SelectionBackColor = Color.FromArgb(204, 239, 214); // system green at a quarter strength on white
                box.SelectionFont = box.Font;
                break;
            default:
                box.SelectionBackColor = box.BackColor;
                box.SelectionFont = box.Font;
                break;
        }
        box.SelectionColor = box.ForeColor;
        box.AppendText(span.Text);
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing) _strike?.Dispose();
        base.Dispose(disposing);
    }

    protected override bool ShowWithoutActivation => !_activate;

    // Without activation, stay on top through the window style: setting TopMost would activate the window.
    // The class style adds a soft shadow, so the borderless panel does not look flat.
    protected override CreateParams CreateParams
    {
        get
        {
            const int WS_EX_TOPMOST = 0x00000008;
            var cp = base.CreateParams;
            cp.ClassStyle |= 0x00020000; // CS_DROPSHADOW
            if (!_activate) cp.ExStyle |= WS_EX_TOPMOST;
            return cp;
        }
    }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        PanelChrome.RoundCorners(Handle);
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        base.OnPaint(e);
        PanelChrome.PaintBorder(this, e.Graphics);
    }

    // Placed in OnLoad, after the form has scaled to this screen's DPI, so Width and Height are real pixels.
    protected override void OnLoad(EventArgs e)
    {
        base.OnLoad(e);
        var area = Screen.FromPoint(_anchor).WorkingArea;
        var largest = new Size(PanelChrome.Scale(this, ReviewWidth), PanelChrome.Scale(this, MaxPanelHeight));
        const int gap = 12;
        _above = _anchor.Y + gap + largest.Height > area.Bottom; // the Mac's rule: above whenever below does not fit
        _edge = _above ? _anchor.Y - gap : _anchor.Y + gap;
        _x = Math.Clamp(_anchor.X + gap, area.Left, Math.Max(area.Left, area.Right - largest.Width));
        FitToContent();
    }
}