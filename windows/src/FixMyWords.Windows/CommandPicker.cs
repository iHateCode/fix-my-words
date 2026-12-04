using System.Runtime.InteropServices;
using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>
/// Command list near the cursor, laid out like the Mac one: a small header, a search box, then rows with
/// the number 1-9 in front. A click or Enter picks, a digit picks that command, Esc or losing focus cancels.
/// Light theme only: the shell has no theme helper yet.
/// </summary>
public sealed class CommandPicker : Form
{
    private const int RowHeight = 24, Pad = 10, HeaderHeight = 22, PanelWidth = 280;

    private readonly IReadOnlyList<Core.Command> _all;
    private readonly List<(int? Number, Core.Command Command)> _visible = new();
    private readonly RowList _list = new();
    private readonly TextBox _search = new() { BorderStyle = BorderStyle.FixedSingle };
    private readonly Label _none = new() { Text = Strings.NoMatchingCommand, ForeColor = SystemColors.GrayText, AutoSize = true, Visible = false };
    private readonly Label _close = new() { Text = "✕", ForeColor = SystemColors.GrayText, TextAlign = ContentAlignment.MiddleCenter, Cursor = Cursors.Hand };
    private readonly Label _title = new() { Text = Strings.AppName, ForeColor = SystemColors.GrayText, AutoSize = true };
    private readonly Point _anchor;

    public Core.Command? Chosen { get; private set; }

    public CommandPicker(IReadOnlyList<Core.Command> commands, Point cursor)
    {
        _all = commands;
        FormBorderStyle = FormBorderStyle.None;
        AutoScaleDimensions = new SizeF(96F, 96F); // scale with the DPI of the screen it opens on
        AutoScaleMode = AutoScaleMode.Dpi;
        Text = Strings.AppName;
        StartPosition = FormStartPosition.Manual;
        ShowInTaskbar = false;
        TopMost = true;
        KeyPreview = true;
        BackColor = SystemColors.Window;
        Padding = new Padding(1); // room for the painted border
        var rows = Math.Max(commands.Count, 1);
        ClientSize = new Size(PanelWidth, Pad + HeaderHeight + 6 + 24 + 6 + rows * RowHeight + Pad);

        _title.Location = new Point(Pad, Pad);
        _close.SetBounds(PanelWidth - Pad - 22, Pad - 2, 22, HeaderHeight);
        _search.SetBounds(Pad, Pad + HeaderHeight + 6, PanelWidth - 2 * Pad, 24);
        _list.SetBounds(Pad, Pad + HeaderHeight + 6 + 24 + 6, PanelWidth - 2 * Pad, rows * RowHeight);
        _none.Location = new Point(Pad + 6, _list.Top + 3);
        Controls.AddRange(new Control[] { _title, _close, _search, _none, _list });

        _search.Named(Strings.SearchCommands);
        _list.Named(Strings.AccessCommandList, Strings.AccessCommandListHelp);
        _close.Named(Strings.Close);
        _close.AccessibleRole = AccessibleRole.PushButton;
        _title.AccessibleRole = AccessibleRole.StaticText;
        _list.TabStop = false; // focus stays in the search box; the arrow keys are handled here
        ActiveControl = _search;

        _list.OwnerDrawn += DrawRow;
        _list.MouseMove += (_, e) =>
        {
            var i = _list.IndexFromPoint(e.Location);
            if (i >= 0 && i != _list.SelectedIndex) _list.SelectedIndex = i;
        };
        _list.MouseUp += (_, e) =>
        {
            if (e.Button != MouseButtons.Left) return;
            var i = _list.IndexFromPoint(e.Location);
            if (i >= 0) Pick(_visible[i].Command);
        };
        _close.Click += (_, _) => Cancel();
        _search.TextChanged += (_, _) => Refilter();
        KeyDown += OnKey;
        Deactivate += (_, _) => Cancel();

        Refilter();
        _anchor = cursor;
    }

    private void Pick(Core.Command command) { if (DialogResult != DialogResult.None) return; Chosen = command; DialogResult = DialogResult.OK; }
    private void Cancel() { if (DialogResult == DialogResult.None) DialogResult = DialogResult.Cancel; }

    private void Refilter()
    {
        var q = _search.Text.Trim();
        _visible.Clear();
        for (var i = 0; i < _all.Count; i++)
        {
            var name = DisplayName(_all[i]);
            if (q.Length == 0 || name.Contains(q, StringComparison.CurrentCultureIgnoreCase))
                _visible.Add((i < 9 ? i + 1 : null, _all[i]));
        }
        _list.BeginUpdate();
        _list.Items.Clear();
        foreach (var v in _visible) _list.Items.Add(v.Command);
        if (_list.Items.Count > 0) _list.SelectedIndex = 0; // back to the first match
        _list.EndUpdate();
        _none.Visible = _visible.Count == 0;
    }

    private static string DisplayName(Core.Command c) => c.Name is { Length: > 0 } n ? n : Strings.Untitled;

    private void OnKey(object? sender, KeyEventArgs e)
    {
        if (e.KeyCode == Keys.Escape) { Cancel(); e.Handled = e.SuppressKeyPress = true; return; }
        if (e.KeyCode is Keys.Enter)
        {
            if (_list.SelectedIndex >= 0 && _list.SelectedIndex < _visible.Count) Pick(_visible[_list.SelectedIndex].Command);
            e.Handled = e.SuppressKeyPress = true;
            return;
        }
        if (e.KeyCode is Keys.Down or Keys.Up)
        {
            if (_visible.Count > 0)
                _list.SelectedIndex = Math.Clamp(_list.SelectedIndex + (e.KeyCode == Keys.Down ? 1 : -1), 0, _visible.Count - 1);
            e.Handled = e.SuppressKeyPress = true;
            return;
        }
        // Digits pick by position in the full list and are never typed into the search, as on the Mac.
        if (e.Modifiers == Keys.None)
        {
            var digit = e.KeyCode is >= Keys.D1 and <= Keys.D9 ? e.KeyCode - Keys.D0
                      : e.KeyCode is >= Keys.NumPad1 and <= Keys.NumPad9 ? e.KeyCode - Keys.NumPad0 : 0;
            if (digit > 0)
            {
                if (digit <= _all.Count) Pick(_all[digit - 1]);
                e.Handled = e.SuppressKeyPress = true;
            }
        }
    }

    private void DrawRow(Graphics g, Rectangle bounds, int index, bool selected)
    {
        if (index < 0 || index >= _visible.Count) return;
        var (number, command) = _visible[index];
        g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
        g.FillRectangle(SystemBrushes.Window, bounds);
        if (selected)
        {
            using var path = RoundedRect(Rectangle.Inflate(bounds, -1, -1), Scale(5));
            using var brush = new SolidBrush(Color.FromArgb(64, SystemColors.Highlight));
            g.FillPath(brush, path);
        }
        var pad = Scale(6);
        var numberBox = new Rectangle(bounds.Left + pad, bounds.Top, Scale(16), bounds.Height);
        var flags = TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix | TextFormatFlags.SingleLine;
        if (number is { } n)
            TextRenderer.DrawText(g, n.ToString(), Font, numberBox, SystemColors.GrayText, flags | TextFormatFlags.Right);
        var textBox = new Rectangle(numberBox.Right + Scale(6), bounds.Top, bounds.Right - numberBox.Right - Scale(10), bounds.Height);
        TextRenderer.DrawText(g, DisplayName(command), Font, textBox, SystemColors.WindowText, flags | TextFormatFlags.EndEllipsis);
    }

    private int Scale(int px) => (int)Math.Round(px * DeviceDpi / 96.0);

    private static System.Drawing.Drawing2D.GraphicsPath RoundedRect(Rectangle r, int radius)
    {
        var d = radius * 2;
        var p = new System.Drawing.Drawing2D.GraphicsPath();
        p.AddArc(r.Left, r.Top, d, d, 180, 90);
        p.AddArc(r.Right - d, r.Top, d, d, 270, 90);
        p.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
        p.AddArc(r.Left, r.Bottom - d, d, d, 90, 90);
        p.CloseFigure();
        return p;
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        base.OnPaint(e);
        using var pen = new Pen(SystemColors.ControlDark);
        e.Graphics.DrawRectangle(pen, 0, 0, Width - 1, Height - 1);
    }

    // Windows 11 rounds the corners when asked; Windows 10 ignores the attribute.
    [DllImport("dwmapi.dll")] private static extern int DwmSetWindowAttribute(IntPtr hwnd, int attr, ref int value, int size);

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        var round = 2; // DWMWCP_ROUND
        try { DwmSetWindowAttribute(Handle, 33, ref round, sizeof(int)); } catch { /* no dwmapi: square corners */ }
    }

    // Placed in OnLoad, after the form has scaled to this screen's DPI, so Width and Height are real pixels.
    protected override void OnLoad(EventArgs e)
    {
        base.OnLoad(e);
        _list.ItemHeight = Scale(RowHeight);
        Location = DpiPlacement.Near(_anchor, Size);
    }

    protected override void OnShown(EventArgs e) { base.OnShown(e); Activate(); _search.Focus(); }

    /// <summary>A ListBox that draws its own rows and has no focus rectangle or border.</summary>
    private sealed class RowList : ListBox
    {
        public event Action<Graphics, Rectangle, int, bool>? OwnerDrawn;

        public RowList()
        {
            DrawMode = DrawMode.OwnerDrawFixed;
            BorderStyle = BorderStyle.None;
            IntegralHeight = false;
            ItemHeight = RowHeight;
            SetStyle(ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
        }

        protected override void OnDrawItem(DrawItemEventArgs e) =>
            OwnerDrawn?.Invoke(e.Graphics, e.Bounds, e.Index, (e.State & DrawItemState.Selected) != 0);
    }
}