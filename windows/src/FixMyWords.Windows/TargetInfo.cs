using System.Runtime.InteropServices;
using static FixMyWords.Windows.NativeMethods;

namespace FixMyWords.Windows;

/// <summary>
/// The window and control that had the focus when the hotkey was pressed, and where its text caret was.
/// Used to place panels and to refuse a paste if the user has moved on.
/// </summary>
public readonly record struct TargetInfo(IntPtr Window, IntPtr Focus, Point? Caret)
{
    public static TargetInfo Capture()
    {
        var window = GetForegroundWindow();
        var info = Query(window);
        return new TargetInfo(window, info?.hwndFocus ?? IntPtr.Zero, CaretOnScreen(info));
    }

    /// <summary>True when the same window is in front and the same control inside it has the focus.</summary>
    public bool StillFocused()
    {
        if (Window == IntPtr.Zero || GetForegroundWindow() != Window) return false;
        // If the app reports no focused control, we cannot tell controls apart: compare the window only.
        return Focus == IntPtr.Zero || Query(Window)?.hwndFocus == Focus;
    }

    private static GUITHREADINFO? Query(IntPtr window)
    {
        if (window == IntPtr.Zero) return null;
        var thread = GetWindowThreadProcessId(window, out _);
        var info = new GUITHREADINFO { cbSize = Marshal.SizeOf<GUITHREADINFO>() };
        return GetGUIThreadInfo(thread, ref info) ? info : null;
    }

    // Many apps (browsers, Electron) draw their own caret and report none; the caller then uses the mouse.
    private static Point? CaretOnScreen(GUITHREADINFO? info)
    {
        if (info is not { } i || i.hwndCaret == IntPtr.Zero) return null;
        var p = new POINT { X = i.rcCaret.Left, Y = i.rcCaret.Bottom };
        if (!ClientToScreen(i.hwndCaret, ref p)) return null;
        return new Point(p.X, p.Y);
    }
}
