using FixMyWords.Core;
using Xunit;

namespace FixMyWords.Core.Tests;

public class ClipboardRestoreTests
{
    [Fact]
    public void AnOrdinaryClipboardIsPutBack() =>
        Assert.Equal(RestoreChoice.Restore, ClipboardRestore.Decide(new[] { "UnicodeText", "Rich Text Format" }, 7, 7));

    [Fact]
    public void AnEmptyClipboardIsPutBackEmpty() =>
        Assert.Equal(RestoreChoice.Restore, ClipboardRestore.Decide(Array.Empty<string>(), 7, 7));

    [Fact]
    public void AMarkedSecretIsNotPutBackWhereASlowAppCouldPasteIt() =>
        Assert.Equal(RestoreChoice.KeepResult,
            ClipboardRestore.Decide(new[] { "UnicodeText", "ExcludeClipboardContentFromMonitorProcessing" }, 7, 7));

    [Fact]
    public void ANewerClipboardIsLeftAlone()
    {
        Assert.Equal(RestoreChoice.LeaveAlone, ClipboardRestore.Decide(new[] { "UnicodeText" }, 7, 8));
        Assert.Equal(RestoreChoice.LeaveAlone, ClipboardRestore.Decide(new[] { ClipboardRestore.SecretFormat }, 7, 8));
    }

    [Fact]
    public void TheWaitIsLongerThanTheOldFixedTimer() => Assert.True(ClipboardRestore.Wait > TimeSpan.FromMilliseconds(250));
}
