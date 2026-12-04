using System.Windows.Automation;

namespace FixMyWords.Windows;

/// <summary>
/// Reads the selection through UI Automation (TextPattern.GetSelection on the focused element).
/// Leaves the clipboard alone. Returns null when the app does not offer it, so the caller falls back to Ctrl+C.
/// </summary>
public static class UiaSelection
{
    private const int MaxChars = 50_000;
    private static readonly TimeSpan Timeout = TimeSpan.FromMilliseconds(800);

    public static async Task<string?> TryReadAsync()
    {
        // UI Automation calls cross into another process: run them off the UI thread and give up on a slow app.
        var read = Task.Run(Read);
        var done = await Task.WhenAny(read, Task.Delay(Timeout));
        return done == read ? await read : null;
    }

    private static string? Read()
    {
        try
        {
            var element = AutomationElement.FocusedElement;
            if (element is null) return null;
            if (element.Current.IsPassword) return null; // never read a password box

            if (!element.TryGetCurrentPattern(TextPattern.Pattern, out var pattern)) return null;
            var ranges = ((TextPattern)pattern).GetSelection();
            if (ranges.Length == 0) return null;

            var text = string.Concat(ranges.Select(r => r.GetText(MaxChars)));
            return text.Length > 0 ? text : null;
        }
        catch { return null; } // element went away, access denied, pattern not really supported: fall back
    }
}
