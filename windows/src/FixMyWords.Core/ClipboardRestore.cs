namespace FixMyWords.Core;

/// What to do with the user's saved clipboard after a paste.
public enum RestoreChoice
{
    /// Put the user's clipboard back.
    Restore,
    /// Leave the pasted result on the clipboard. The saved content was marked as secret (a password manager
    /// marks a copied password this way); putting it back where a slow app may still paste would risk
    /// pasting the password into the document.
    KeepResult,
    /// Leave the clipboard alone: something else has written to it since the result was put there,
    /// so it is newer than both the result and the saved content.
    LeaveAlone,
}

/// The rules for putting the clipboard back after a paste. The shell waits first (`Wait`), then asks `Decide`.
public static class ClipboardRestore
{
    /// The format a password manager sets on a copied secret, so clipboard monitors and history skip it.
    public const string SecretFormat = "ExcludeClipboardContentFromMonitorProcessing";

    /// How long the target gets to read the pasted text before the clipboard changes. Apps that read late
    /// (Remote Desktop, busy Electron apps) are why this is not shorter.
    public static readonly TimeSpan Wait = TimeSpan.FromMilliseconds(600);

    /// `savedFormats`: the formats the user's clipboard held before the paste.
    /// `sequenceAfterSet`: the clipboard sequence number right after the result was put on the clipboard.
    /// `sequenceNow`: the sequence number now.
    public static RestoreChoice Decide(IEnumerable<string> savedFormats, uint sequenceAfterSet, uint sequenceNow)
    {
        if (sequenceNow != sequenceAfterSet) return RestoreChoice.LeaveAlone;
        if (savedFormats.Contains(SecretFormat, StringComparer.OrdinalIgnoreCase)) return RestoreChoice.KeepResult;
        return RestoreChoice.Restore;
    }
}
