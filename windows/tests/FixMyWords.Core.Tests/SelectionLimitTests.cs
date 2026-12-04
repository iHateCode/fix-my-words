using Xunit;

namespace FixMyWords.Core.Tests;

public class SelectionLimitTests
{
    [Fact]
    public void ReadsOneCharacterPastTheLimit() =>
        Assert.Equal(SelectionLimit.UiaMaxChars + 1, SelectionLimit.UiaReadLength);

    [Fact]
    public void TextUpToTheLimitIsUsed()
    {
        var text = new string('a', SelectionLimit.UiaMaxChars);
        Assert.Equal(text, SelectionLimit.JoinUiaRanges(new[] { text }));
        Assert.Equal("ab", SelectionLimit.JoinUiaRanges(new[] { "a", "b" }));
    }

    [Fact]
    public void ARangeThatMayHaveBeenCutShortIsNotUsed() =>
        Assert.Null(SelectionLimit.JoinUiaRanges(new[] { new string('a', SelectionLimit.UiaReadLength) }));

    [Fact]
    public void SeveralRangesOverTheLimitTogetherAreNotUsed() =>
        Assert.Null(SelectionLimit.JoinUiaRanges(new[] { new string('a', SelectionLimit.UiaMaxChars), "b" }));

    [Fact]
    public void AnEmptyReadIsNotUsed() => Assert.Null(SelectionLimit.JoinUiaRanges(new[] { "", "" }));
}
