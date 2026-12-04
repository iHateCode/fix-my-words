using System.Text.Json;
using FixMyWords.Core;
using Xunit;

namespace FixMyWords.Core.Tests;

/// The repo's shared/ folder, found by walking up from the test output folder.
internal static class Repo
{
    public static string Shared { get; } = FindShared();

    // The build copies shared/*.json next to the core library (bin/.../shared), so look for shared/tests,
    // which only the repo's own folder has. Otherwise the copy would be compared with itself.
    private static string FindShared()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir is not null && !File.Exists(Path.Combine(dir.FullName, "shared", "tests", "README.md")))
            dir = dir.Parent;
        return Path.Combine(dir!.FullName, "shared");
    }
}

public class SharedFilesTests
{
    [Theory]
    [InlineData("system-prompt.txt")]
    [InlineData("commands.json")]
    [InlineData("errors.json")]
    public void CopiedFileMatchesRepoSharedFile(string name) =>
        Assert.Equal(File.ReadAllBytes(Path.Combine(Repo.Shared, name)), SharedFiles.ReadBytes(name));

    [Fact]
    public void SystemPromptIsTheSharedText() =>
        Assert.Equal(File.ReadAllText(Path.Combine(Repo.Shared, "system-prompt.txt")), PromptBuilder.SystemPrompt);

    [Fact]
    public void BuiltInCommandsKeepIdsNamesAndInstructions()
    {
        var expected = new[]
        {
            ("5F1C0001-0000-4000-8000-000000000001", "Proofread", "Fix spelling, grammar and punctuation only. Do not change wording, tone or meaning.", "proofread"),
            ("5F1C0001-0000-4000-8000-000000000002", "Rewrite", "Rewrite this to read more clearly. Keep the meaning and roughly the same length.", "rewrite"),
            ("5F1C0001-0000-4000-8000-000000000003", "Friendlier", "Make this warmer and friendlier. Keep the meaning.", "friendlier"),
            ("5F1C0001-0000-4000-8000-000000000004", "More professional", "Make this more professional and polished. Keep the meaning.", "professional"),
            ("5F1C0001-0000-4000-8000-000000000005", "Shorter", "Make this shorter. Keep every important point.", "shorter"),
        };
        Assert.Equal(expected.Length, BuiltInCommands.All.Count);
        for (var i = 0; i < expected.Length; i++)
        {
            var c = BuiltInCommands.All[i];
            Assert.Equal(Guid.Parse(expected[i].Item1), c.Id);
            Assert.Equal(expected[i].Item2, c.Name);
            Assert.Equal(expected[i].Item3, c.Instruction);
            Assert.Equal(expected[i].Item4, c.BuiltInId);
            Assert.False(c.ApplyInstantly);
            Assert.Same(c, BuiltInCommands.DefaultFor(expected[i].Item4));
        }
    }

    [Fact]
    public void PromptMessagesHaveSystemThenUser()
    {
        var m = PromptBuilder.Messages("hi", "Fix it.");
        Assert.Equal("system", m[0].Role);
        Assert.Equal(PromptBuilder.SystemPrompt, m[0].Content);
        Assert.Equal("user", m[1].Role);
        Assert.Equal("Instruction: Fix it.\n\n<text>\nhi\n</text>", m[1].Content);
    }

    [Fact]
    public void WindowsFailureMessagesMatchTheTable()
    {
        Assert.Equal(new FixFailure("No OpenRouter key yet.", FailureAction.OpenSettings),
                     FixFailure.From(new AiException(AiErrorKind.NoKey)));
        Assert.Equal(new FixFailure("OpenRouter refused this request: Model gone", FailureAction.OpenSettings),
                     FixFailure.From(new AiException(AiErrorKind.BadRequest, "Model gone")));
        Assert.Equal(new FixFailure("OpenRouter refused this request.", FailureAction.OpenSettings),
                     FixFailure.From(new AiException(AiErrorKind.Blocked)));
        Assert.Equal(new FixFailure("OpenRouter didn't answer.", FailureAction.Retry),
                     FixFailure.From(new AiException(AiErrorKind.Network)));
        Assert.Equal(new FixFailure("OpenRouter took longer than 60 seconds.", FailureAction.Retry),
                     FixFailure.From(new AiException(AiErrorKind.TimedOut)));
        Assert.Equal(new FixFailure("Select some text first.", null),
                     FixFailure.From(new CaptureException(CaptureErrorKind.CopyTimedOut)));
        Assert.Equal(new FixFailure("Something went wrong.", FailureAction.Retry), FixFailure.From(new InvalidOperationException()));
        var permission = FixFailure.From(new CaptureException(CaptureErrorKind.NoPermission));
        Assert.Contains("administrator", permission.Message);
        Assert.Null(permission.Action);
    }

    [Fact]
    public void EveryErrorKindHasARow()
    {
        var kinds = ErrorTable.Shared.Errors.Select(r => r.Kind).ToArray();
        Assert.Equal(new[] { "noKey", "unauthorized", "outOfCredit", "refused", "noAnswer", "timedOut",
                             "noPermission", "nothingSelected", "other" }, kinds);
        foreach (var k in Enum.GetValues<AiErrorKind>())
            Assert.False(string.IsNullOrEmpty(FixFailure.From(new AiException(k)).Message));
    }
}
