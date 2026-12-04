using System.Drawing.Drawing2D;
using System.Runtime.InteropServices;

namespace FixMyWords.Windows;

/// <summary>
/// The look shared by the command list and the two panels, after the Mac's panels: no title bar, a header with the
/// title and a quiet close button, Windows 11 rounded corners, soft colours, the system UI font. Light colours only:
/// the app has no theme helper, so dark mode is not followed.
/// </summary>
internal static class PanelChrome
{
    public static int Scale(Control c, int px) => (int)Math.Round(px * c.DeviceDpi / 96.0);

    /// <summary>Soft accent: the system highlight colour at about a quarter strength, like the Mac's selection.</summary>
    public static Color SoftAccent => Color.FromArgb(64, SystemColors.Highlight);

    /// <summary>A borderless, always-padded panel form. The 1 px extra padding leaves room for <see cref="PaintBorder"/>.</summary>
    public static void Style(Form form, int padding)
    {
        form.FormBorderStyle = FormBorderStyle.None;
        form.BackColor = SystemColors.Window;
        form.Padding = new Padding(padding + 1);
    }

    public static readonly bool Windows11 = Environment.OSVersion.Version.Build >= 22000;

    /// <summary>A 1 px border on Windows 10. Windows 11 draws its own rounded one (see <see cref="RoundCorners"/>).</summary>
    public static void PaintBorder(Form form, Graphics g)
    {
        if (Windows11) return;
        using var pen = new Pen(SystemColors.ControlDark);
        g.DrawRectangle(pen, 0, 0, form.Width - 1, form.Height - 1);
    }

    /// <summary>Windows 11: rounded corners and a quiet border. Windows 10 ignores both and keeps square corners.</summary>
    public static void RoundCorners(IntPtr handle)
    {
        if (!Windows11) return;
        NativeMethods.TrySetWindowAttribute(handle, NativeMethods.DWMWA_WINDOW_CORNER_PREFERENCE, 2); // DWMWCP_ROUND
        NativeMethods.TrySetWindowAttribute(handle, NativeMethods.DWMWA_BORDER_COLOR, ColorTranslator.ToWin32(SystemColors.ControlDark));
    }

    public static GraphicsPath RoundedRect(Rectangle r, int radius)
    {
        var d = radius * 2;
        var p = new GraphicsPath();
        p.AddArc(r.Left, r.Top, d, d, 180, 90);
        p.AddArc(r.Right - d, r.Top, d, d, 270, 90);
        p.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
        p.AddArc(r.Left, r.Bottom - d, d, d, 90, 90);
        p.CloseFigure();
        return p;
    }

    [DllImport("user32.dll")] private static extern bool ReleaseCapture();
    [DllImport("user32.dll")] private static extern IntPtr SendMessage(IntPtr hWnd, int msg, IntPtr wParam, IntPtr lParam);

    /// <summary>Lets the user drag the form by this control, as the Mac panel can be dragged by its background.</summary>
    public static void DragFormBy(Control handle)
    {
        handle.MouseDown += (_, e) =>
        {
            if (e.Button != MouseButtons.Left || handle.FindForm() is not { } form) return;
            ReleaseCapture();
            SendMessage(form.Handle, 0xA1 /* WM_NCLBUTTONDOWN */, (IntPtr)2 /* HTCAPTION */, IntPtr.Zero);
        };
    }
}

/// <summary>The panel's title with a quiet close button on the right. The button does what Esc does.</summary>
internal sealed class PanelHeader : Panel
{
    private readonly CaptionLabel _title = new() { AutoSize = false, Dock = DockStyle.Fill, TextAlign = ContentAlignment.MiddleLeft };
    private readonly Button _close = new()
    {
        Text = "✕", ForeColor = SystemColors.GrayText, FlatStyle = FlatStyle.Flat, Cursor = Cursors.Hand,
        Dock = DockStyle.Right, Width = 26, TabStop = false, UseVisualStyleBackColor = false, BackColor = SystemColors.Window,
    };
    private readonly Font _titleFont;

    public event Action? CloseClicked;

    public PanelHeader(string title)
    {
        Dock = DockStyle.Top;
        Height = 28; // title row plus a small gap below
        Padding = new Padding(0, 0, 0, 6);
        _title.Text = title;
        _title.ForeColor = SystemColors.GrayText;
        _titleFont = new Font(Font, FontStyle.Bold);
        _title.Font = _titleFont;
        _close.FlatAppearance.BorderSize = 0;
        _close.FlatAppearance.MouseOverBackColor = SystemColors.ControlLight;
        Controls.Add(_title);
        Controls.Add(_close);
        _close.MouseEnter += (_, _) => _close.ForeColor = SystemColors.WindowText;
        _close.MouseLeave += (_, _) => _close.ForeColor = SystemColors.GrayText;
        _close.Click += (_, _) => CloseClicked?.Invoke();
        _close.AccessibleName = Strings.Close;
        _title.AccessibleRole = AccessibleRole.StaticText;
        PanelChrome.DragFormBy(_title);
        PanelChrome.DragFormBy(this);
    }

    protected override void Dispose(bool disposing)
    {
        base.Dispose(disposing);
        if (disposing) _titleFont.Dispose(); // after the title label that uses it
    }

    [System.ComponentModel.DesignerSerializationVisibility(System.ComponentModel.DesignerSerializationVisibility.Hidden)]
    public string Title { get => _title.Text; set => _title.Text = value; }
}

/// <summary>A flat, rounded button. The primary one is filled with the accent colour. Shows a ring while it has the keyboard focus.</summary>
internal sealed class PanelButton : Button
{
    private readonly bool _primary;

    public PanelButton(bool primary = false)
    {
        _primary = primary;
        FlatStyle = FlatStyle.Flat;
        FlatAppearance.BorderSize = 0;
        AutoSize = true;
        AutoSizeMode = AutoSizeMode.GrowAndShrink;
        Padding = new Padding(8, 2, 8, 2);
        MinimumSize = new Size(70, 28);
        Margin = new Padding(6, 0, 0, 0);
        UseVisualStyleBackColor = false;
        BackColor = primary ? SystemColors.Highlight : SystemColors.ControlLight;
        ForeColor = primary ? SystemColors.HighlightText : SystemColors.ControlText;
        FlatAppearance.MouseOverBackColor = primary ? ControlPaint.Dark(SystemColors.Highlight, 0.1f) : SystemColors.ControlDark;
    }

    protected override void OnSizeChanged(EventArgs e)
    {
        base.OnSizeChanged(e);
        Region?.Dispose();
        using var path = PanelChrome.RoundedRect(new Rectangle(0, 0, Width, Height), PanelChrome.Scale(this, 5));
        Region = new Region(path);
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        base.OnPaint(e);
        if (!Focused || !ShowFocusCues) return;
        using var pen = new Pen(_primary ? SystemColors.HighlightText : SystemColors.Highlight, 2);
        e.Graphics.DrawRectangle(pen, 2, 2, Width - 5, Height - 5);
    }

    protected override bool ShowFocusCues => true;
}

/// <summary>A small painted spinner, like the Mac's. Its timer runs only while it is visible on a live window.</summary>
internal sealed class Spinner : Control
{
    private readonly System.Windows.Forms.Timer _timer = new() { Interval = 80 };
    private int _angle;

    public Spinner()
    {
        SetStyle(ControlStyles.OptimizedDoubleBuffer | ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint, true);
        SetStyle(ControlStyles.Selectable, false); // never takes the keyboard focus
        TabStop = false;
        Size = new Size(16, 16);
        _timer.Tick += (_, _) => { _angle = (_angle + 30) % 360; Invalidate(); };
    }

    private void Sync()
    {
        if (Visible && IsHandleCreated && !IsDisposed) _timer.Start(); else _timer.Stop();
    }

    protected override void OnVisibleChanged(EventArgs e) { base.OnVisibleChanged(e); Sync(); }
    protected override void OnHandleCreated(EventArgs e) { base.OnHandleCreated(e); Sync(); }
    protected override void OnHandleDestroyed(EventArgs e) { _timer.Stop(); base.OnHandleDestroyed(e); }

    protected override void Dispose(bool disposing)
    {
        if (disposing) _timer.Dispose();
        base.Dispose(disposing);
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        e.Graphics.Clear(Parent?.BackColor ?? SystemColors.Window);
        e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
        var w = PanelChrome.Scale(this, 2); // pen width and inset grow with the DPI, so the ring keeps its look
        var box = Rectangle.Inflate(ClientRectangle, -w, -w);
        using var track = new Pen(Color.FromArgb(48, SystemColors.GrayText), w);
        using var arc = new Pen(SystemColors.GrayText, w) { StartCap = LineCap.Round, EndCap = LineCap.Round };
        e.Graphics.DrawEllipse(track, box);
        e.Graphics.DrawArc(arc, box, _angle, 90);
    }
}

/// <summary>A read-only text box that never shows a blinking text cursor, which is only noise in a result box.</summary>
internal sealed class ReadOnlyBox : RichTextBox
{
    [DllImport("user32.dll")] private static extern bool HideCaret(IntPtr hWnd);
    [DllImport("user32.dll")] private static extern bool ShowCaret(IntPtr hWnd);

    private bool _caretHidden = true;

    /// <summary>True while the box is empty or still filling; set false for a finished result, so a keyboard user can see where they are when selecting.</summary>
    [System.ComponentModel.DesignerSerializationVisibility(System.ComponentModel.DesignerSerializationVisibility.Hidden)]
    public bool CaretHidden
    {
        get => _caretHidden;
        set { _caretHidden = value; if (!value && IsHandleCreated && Focused) ShowCaret(Handle); }
    }

    [DllImport("user32.dll")] private static extern IntPtr SendMessage(IntPtr hWnd, int msg, IntPtr wParam, IntPtr lParam);

    // The text starts at the left edge of the box, so a title above it lines up (EM_SETMARGINS, left and right 0).
    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        SendMessage(Handle, 0x00D3 /* EM_SETMARGINS */, (IntPtr)3 /* EC_LEFTMARGIN | EC_RIGHTMARGIN */, IntPtr.Zero);
    }

    protected override void WndProc(ref Message m)
    {
        base.WndProc(ref m);
        // set focus, mouse down and up, key down and up: the moments the caret is shown again
        if (_caretHidden && m.Msg is 0x0007 or 0x0201 or 0x0202 or 0x0100 or 0x0101) HideCaret(Handle);
    }
}

/// <summary>
/// A label whose text starts exactly at the control's left edge. A normal Label leaves a pixel or two of padding that
/// scales with the DPI, so a title never lined up with the text box under it. Drawn with no padding, it starts where
/// <see cref="ReadOnlyBox"/> starts its text (margins 0).
/// </summary>
internal sealed class CaptionLabel : Label
{
    private const TextFormatFlags Flags = TextFormatFlags.NoPadding | TextFormatFlags.NoPrefix | TextFormatFlags.Left | TextFormatFlags.SingleLine;

    public CaptionLabel() { SetStyle(ControlStyles.UserPaint | ControlStyles.OptimizedDoubleBuffer, true); }

    public override Size GetPreferredSize(Size proposedSize) =>
        TextRenderer.MeasureText(Text, Font, new Size(int.MaxValue, int.MaxValue), Flags) + Padding.Size;

    protected override void OnPaint(PaintEventArgs e)
    {
        var area = new Rectangle(Padding.Left, Padding.Top, Math.Max(0, Width - Padding.Horizontal), Math.Max(0, Height - Padding.Vertical));
        var flags = Flags | TextFormatFlags.EndEllipsis | (TextAlign is ContentAlignment.MiddleLeft ? TextFormatFlags.VerticalCenter : TextFormatFlags.Top);
        TextRenderer.DrawText(e.Graphics, Text, Font, area, ForeColor, flags);
    }
}
