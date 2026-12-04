using static FixMyWords.Windows.NativeMethods;

namespace FixMyWords.Windows;

/// <summary>What Windows will let this app do with the target window.</summary>
public enum WindowAccess
{
    /// <summary>A normal window: read and paste as usual.</summary>
    Allowed,
    /// <summary>The window's process is elevated and this one is not.</summary>
    Administrator,
    /// <summary>The window's process or its token cannot be read (a protected or system process, or an elevated
    /// window run as another account). Windows almost always blocks typing into these too, without an error.</summary>
    Unreadable,
}

/// <summary>Windows blocks input into windows of a higher-trust process, and the failure is silent. Detect it.</summary>
public static class ElevationCheck
{
    /// <summary>
    /// Administrator only when the window's process is known to be elevated and this one is not. A process that
    /// refuses to be read is Unreadable, not Administrator: the refusal is no proof of elevation, but Windows
    /// would still drop the key presses silently, so the caller must not paste there either.
    /// </summary>
    public static WindowAccess Check(IntPtr window)
    {
        if (window == IntPtr.Zero || Environment.IsPrivilegedProcess) return WindowAccess.Allowed;
        GetWindowThreadProcessId(window, out var pid);
        if (pid == 0) return WindowAccess.Allowed;

        var process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
        if (process == IntPtr.Zero) return Unreadable("process");
        try
        {
            if (!OpenProcessToken(process, TOKEN_QUERY, out var token)) return Unreadable("token");
            try
            {
                return GetTokenInformation(token, TokenElevation, out var elevated, sizeof(int), out _) && elevated != 0
                    ? WindowAccess.Administrator
                    : WindowAccess.Allowed;
            }
            finally { CloseHandle(token); }
        }
        finally { CloseHandle(process); }
    }

    private static WindowAccess Unreadable(string what)
    {
        Log.Note("elevation", $"could not read the target's {what} (error {System.Runtime.InteropServices.Marshal.GetLastPInvokeError()}); not pasting");
        return WindowAccess.Unreadable;
    }
}
