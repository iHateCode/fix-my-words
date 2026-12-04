using static FixMyWords.Windows.NativeMethods;

namespace FixMyWords.Windows;

/// <summary>Windows blocks input into windows of a higher-trust process, and the failure is silent. Detect it.</summary>
public static class ElevationCheck
{
    /// <summary>
    /// True only when the window's process is known to be elevated and this one is not. A same-user elevated
    /// process still lets us read its token, so a refusal is no proof of elevation: protected and system
    /// processes refuse too. When the process cannot be read, this says false and logs it; the paste is then
    /// guarded by the usual checks (focus, and Windows' count of key presses taken).
    /// </summary>
    public static bool IsBlocked(IntPtr window)
    {
        if (window == IntPtr.Zero || Environment.IsPrivilegedProcess) return false;
        GetWindowThreadProcessId(window, out var pid);
        if (pid == 0) return false;

        var process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
        if (process == IntPtr.Zero) return Unknown("process");
        try
        {
            if (!OpenProcessToken(process, TOKEN_QUERY, out var token)) return Unknown("token");
            try
            {
                return GetTokenInformation(token, TokenElevation, out var elevated, sizeof(int), out _) && elevated != 0;
            }
            finally { CloseHandle(token); }
        }
        finally { CloseHandle(process); }
    }

    private static bool Unknown(string what)
    {
        Log.Note("elevation", $"could not read the target's {what} (error {System.Runtime.InteropServices.Marshal.GetLastPInvokeError()}); not treated as administrator");
        return false;
    }
}
