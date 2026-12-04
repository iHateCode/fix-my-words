using static FixMyWords.Windows.NativeMethods;

namespace FixMyWords.Windows;

/// <summary>Windows blocks input into windows of a higher-trust process, and the failure is silent. Detect it.</summary>
public static class ElevationCheck
{
    public const string Message = "Fix My Words can't read text from administrator windows.";

    /// <summary>True when the window's process is elevated and this one is not.</summary>
    public static bool IsBlocked(IntPtr window)
    {
        if (window == IntPtr.Zero || Environment.IsPrivilegedProcess) return false;
        GetWindowThreadProcessId(window, out var pid);
        if (pid == 0) return false;

        var process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
        if (process == IntPtr.Zero) return true; // access denied: a higher-trust process
        try
        {
            if (!OpenProcessToken(process, TOKEN_QUERY, out var token)) return true;
            try
            {
                return GetTokenInformation(token, TokenElevation, out var elevated, sizeof(int), out _) && elevated != 0;
            }
            finally { CloseHandle(token); }
        }
        finally { CloseHandle(process); }
    }
}
