namespace FixMyWords.Core;

/// <summary>
/// The limit on the UI Automation read of the selection. UI Automation's GetText(max) cuts the text
/// off without saying so, and the fix is pasted over the whole selection, so a cut-short read would
/// delete the rest of the user's text. The shell reads one character more than the limit and treats a
/// read that reaches it as unusable, then falls back to the Ctrl+C read, which has no limit (nor does the Mac).
/// </summary>
public static class SelectionLimit
{
    /// <summary>The longest selection taken from UI Automation.</summary>
    public const int UiaMaxChars = 50_000;

    /// <summary>The length to pass to GetText for each range: one more than the limit, so a longer range shows itself.</summary>
    public const int UiaReadLength = UiaMaxChars + 1;

    /// <summary>
    /// Joins the ranges read with <see cref="UiaReadLength"/>. Returns null when the result is empty or
    /// longer than <see cref="UiaMaxChars"/>, which may mean a range was cut short: never use that text.
    /// </summary>
    public static string? JoinUiaRanges(IEnumerable<string> ranges)
    {
        var text = string.Concat(ranges);
        return text.Length is > 0 and <= UiaMaxChars ? text : null;
    }
}
