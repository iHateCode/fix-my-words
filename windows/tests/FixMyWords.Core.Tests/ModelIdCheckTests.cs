using FixMyWords.Core;
using Xunit;

namespace FixMyWords.Core.Tests;

public class ModelIdCheckTests
{
    [Theory]
    [InlineData("anthropic/claude-sonnet-4.5", "anthropic/claude-sonnet-4.5")]
    [InlineData("  openai/gpt-5:free ", "openai/gpt-5:free")]
    [InlineData("", "(default)")]
    [InlineData(null, "(default)")]
    [InlineData("sk-or-v1-0123456789abcdef0123456789abcdef", "(custom)")]
    [InlineData("sk-or/v1-abc", "(custom)")]
    [InlineData("x/sk-or-abc", "(custom)")]
    [InlineData("x/SK-or-abc", "(custom)")]
    [InlineData("my secret note", "(custom)")]
    [InlineData("no-slash-here", "(custom)")]
    [InlineData("a/b c", "(custom)")]
    [InlineData("a/b/c", "(custom)")]
    public void Only_model_shaped_text_is_shown(string? typed, string expected) =>
        Assert.Equal(expected, ModelIdCheck.ForLog(typed));

    [Fact]
    public void Too_long_text_is_custom() =>
        Assert.Equal("(custom)", ModelIdCheck.ForLog("a/" + new string('b', ModelIdCheck.MaxLength)));
}
