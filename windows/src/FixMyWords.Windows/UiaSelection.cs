using System.Windows.Automation;
using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>
/// Reads the selection through UI Automation (TextPattern.GetSelection on the focused element).
/// Leaves the clipboard alone. Returns null when the app does not offer it, or when the selection is longer
/// than Core.SelectionLimit.UiaMaxChars, so the caller falls back to Ctrl+C, which reads the whole selection.
/// </summary>
public static class UiaSelection
{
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

            // GetText(max) cuts the text off silently, and the fix is pasted over the whole selection.
            // Reading one character past the limit shows a longer selection; that read is never used.
            return Core.SelectionLimit.JoinUiaRanges(ranges.Select(r => r.GetText(Core.SelectionLimit.UiaReadLength)));
        }
        catch { return null; } // element went away, access denied, pattern not really supported: fall back
    }
}
