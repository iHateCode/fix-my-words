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

    /// <summary>The process name of the window's owner, for the log: never the title. "(none)" or "(gone)" when unknown.</summary>
    public string ProcessName()
    {
        if (Window == IntPtr.Zero) return "(none)";
        try
        {
            GetWindowThreadProcessId(Window, out var pid);
            using var p = System.Diagnostics.Process.GetProcessById((int)pid);
            return Log.Safe(p.ProcessName);
        }
        catch (Exception e) when (e is ArgumentException or InvalidOperationException or System.ComponentModel.Win32Exception) { return "(gone)"; }
    }

    /// <summary>True when the same window is in front and the same control inside it has the focus.</summary>
    public bool StillFocused()
    {
        if (Window == IntPtr.Zero || GetForegroundWindow() != Window) return false;
        // If the app reports no focused control, we cannot tell controls apart: compare the window only.
        return Focus == IntPtr.Zero || Query(Window)?.hwndFocus == Focus;
    }

    /// <summary>
    /// True when the target window's thread is in bare menu-bar mode (for example after releasing Alt in an Alt-based
    /// shortcut) and not in a real dropdown or context menu.
    /// </summary>
    public static bool IsInMenuBarMode(IntPtr window)
    {
        if (Query(window) is not { } info) return false;
        return (info.flags & GUI_INMENUMODE) != 0 && (info.flags & GUI_POPUPMENUMODE) == 0;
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
