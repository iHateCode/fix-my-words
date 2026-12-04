using FixMyWords.Core;
using Xunit;

namespace FixMyWords.Core.Tests;

public class TextCleanupTests
{
    [Theory]
    [InlineData("  hello \n", "hello")]
    [InlineData("<text>hello</text>", "hello")]
    [InlineData("\"hello\"", "hello")]
    [InlineData("“hello”", "hello")]
    [InlineData("```hello```", "hello")]
    [InlineData("\"\"", "\"\"")]   // nothing between the quotes: left alone
    [InlineData("say \"hi\" now", "say \"hi\" now")]
    public void CleanRemovesWrappers(string answer, string expected) =>
        Assert.Equal(expected, TextCleanup.Clean(answer));

    [Fact]
    public void SplitEdgesKeepsSurroundingWhitespace()
    {
        Assert.Equal(new Edges("  \n", "hi there", " \t"), TextCleanup.SplitEdges("  \nhi there \t"));
        Assert.Equal(new Edges("   ", "", ""), TextCleanup.SplitEdges("   "));
        Assert.Equal(new Edges("", "", ""), TextCleanup.SplitEdges(""));
    }

    [Fact]
    public void CleanIfSafeOnlyTrimsWhenTheOriginalWasWrapped()
    {
        Assert.Equal("\"yes\"", TextCleanup.CleanIfSafe(" \"yes\" ", "\"no\""));
        Assert.Equal("yes", TextCleanup.CleanIfSafe(" \"yes\" ", "no"));
    }

    [Fact]
    public void StraightenQuotesOnlyWhenTheOriginalHadNoCurlyOnes()
    {
        Assert.Equal("it's \"ok\"", TextCleanup.StraightenQuotes("it’s “ok”", "its fine"));
        Assert.Equal("it’s", TextCleanup.StraightenQuotes("it’s", "it’s fine"));
    }
}

public class WordDiffTests
{
    private static string Show(IEnumerable<DiffSpan> spans) =>
        string.Concat(spans.Select(s => s.Kind switch { DiffKind.Same => s.Text, DiffKind.Removed => $"[-{s.Text}-]", _ => $"[+{s.Text}+]" }));

    [Fact]
    public void ChangedWordIsRemovedThenAdded() =>
        Assert.Equal("I [-has-][+have+] a cat", Show(WordDiff.Spans("I has a cat", "I have a cat")));

    [Fact]
    public void IdenticalTextIsOneSameSpan() =>
        Assert.Equal(new[] { new DiffSpan(DiffKind.Same, "a b") }, WordDiff.Spans("a b", "a b"));

    [Fact]
    public void EmptyInputs()
    {
        Assert.Empty(WordDiff.Spans("", ""));
        Assert.Equal("[+new+]", Show(WordDiff.Spans("", "new")));
        Assert.Equal("[-old-]", Show(WordDiff.Spans("old", "")));
    }

    [Fact]
    public void SpacingChangesAreShown() =>
        Assert.Equal("a[-  -][+ +]b", Show(WordDiff.Spans("a  b", "a b")));

    [Fact]
    public void ResultsRebuildBothTexts()
    {
        const string a = "The quick brown fox jumps over the lazy dog.", b = "A quick red fox leaps over the very lazy dog!";
        var spans = WordDiff.Spans(a, b);
        Assert.Equal(a, string.Concat(spans.Where(s => s.Kind != DiffKind.Added).Select(s => s.Text)));
        Assert.Equal(b, string.Concat(spans.Where(s => s.Kind != DiffKind.Removed).Select(s => s.Text)));
    }

    [Fact]
    public void HugeDifferenceFallsBackToOneRemovedAndOneAddedSpan()
    {
        var a = string.Join(" ", Enumerable.Range(0, 3000).Select(i => "a" + i));
        var b = string.Join(" ", Enumerable.Range(0, 3000).Select(i => "b" + i));
        var spans = WordDiff.Spans(a, b);
        Assert.Equal(new[] { DiffKind.Removed, DiffKind.Added }, spans.Select(s => s.Kind));
        Assert.Equal(a, spans[0].Text);
        Assert.Equal(b, spans[1].Text);
    }

    [Fact]
    public void CharacterCountCountsTextElements() =>
        Assert.Equal(2, WordDiff.CharacterCount("éx"));
}
