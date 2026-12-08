using System.Net;
using System.Text;
using System.Text.Json;
using FixMyWords.Core;
using Xunit;

namespace FixMyWords.Core.Tests;

/// Answers every request from a function. No network.
internal sealed class FakeHandler(Func<HttpRequestMessage, Task<HttpResponseMessage>> respond) : HttpMessageHandler
{
    public List<string> Bodies { get; } = new();
    public List<HttpRequestMessage> Requests { get; } = new();

    protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken ct)
    {
        Requests.Add(request);
        if (request.Content is not null) Bodies.Add(await request.Content.ReadAsStringAsync(ct));
        return await respond(request);
    }

    public static HttpResponseMessage Sse(params string[] lines) => new(HttpStatusCode.OK)
    {
        Content = new StringContent(string.Concat(lines.Select(l => l + "\n")), Encoding.UTF8, "text/event-stream"),
    };

    public static string Chunk(string? content, string? finish = null) =>
        "data: " + JsonSerializer.Serialize(new
        {
            choices = new[] { new { delta = content is null ? null : new { content }, finish_reason = finish } },
        });
}

internal sealed class HangingHandler : HttpMessageHandler
{
    protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken ct)
    {
        await Task.Delay(Timeout.Infinite, ct);
        return new HttpResponseMessage();
    }
}

public class OpenRouterClientTests
{
    private static OpenRouterClient Client(FakeHandler h, OpenRouterSettings? s = null) =>
        new(new HttpClient(h), s);

    private static async Task<string> Collect(IAiClient c, string key = "k", ModelChoice? model = null)
    {
        var sb = new StringBuilder();
        await foreach (var p in c.FixAsync(key, "text", "Fix.", model ?? new ModelChoice("m", null))) sb.Append(p);
        return sb.ToString();
    }

    private static async Task<AiException> Fails(IAiClient c, string key = "k")
    {
        var ex = await Assert.ThrowsAsync<AiException>(() => Collect(c, key));
        return ex;
    }

    [Fact]
    public async Task StreamsPiecesSkipsKeepAlivesAndUsageChunk()
    {
        var h = new FakeHandler(_ => Task.FromResult(FakeHandler.Sse(
            ": OPENROUTER PROCESSING", FakeHandler.Chunk("Hel"), "", FakeHandler.Chunk("lo"),
            FakeHandler.Chunk(null, "stop"), "data: {\"usage\":{\"total_tokens\":3}}", "data: [DONE]")));
        Assert.Equal("Hello", await Collect(Client(h)));
    }

    [Fact]
    public async Task SendsKeyHeadersAndBody()
    {
        var h = new FakeHandler(_ => Task.FromResult(FakeHandler.Sse(FakeHandler.Chunk("x", "stop"))));
        await Collect(Client(h), "secret", new ModelChoice("a/b", "low"));
        var req = h.Requests[0];
        Assert.Equal("https://openrouter.ai/api/v1/chat/completions", req.RequestUri!.ToString());
        Assert.Equal("Bearer secret", req.Headers.Authorization!.ToString());
        Assert.Equal("Fix My Words", req.Headers.GetValues("X-Title").Single());
        Assert.Equal("https://github.com/iHateCode/fix-my-words", req.Headers.GetValues("HTTP-Referer").Single());
        using var body = JsonDocument.Parse(h.Bodies[0]);
        Assert.Equal("a/b", body.RootElement.GetProperty("model").GetString());
        Assert.True(body.RootElement.GetProperty("stream").GetBoolean());
        Assert.Equal("low", body.RootElement.GetProperty("reasoning").GetProperty("effort").GetString());
        Assert.Equal("system", body.RootElement.GetProperty("messages")[0].GetProperty("role").GetString());
    }

    [Fact]
    public void ReasoningFieldIsLeftOutWithoutEffort() =>
        Assert.DoesNotContain("reasoning", OpenRouterClient.BuildBody("t", "i", new ModelChoice("m", null)));

    [Fact]
    public async Task MissingKeyFailsBeforeAnyRequest()
    {
        var h = new FakeHandler(_ => throw new InvalidOperationException("no request expected"));
        Assert.Equal(AiErrorKind.NoKey, (await Fails(Client(h), "")).Kind);
        Assert.Empty(h.Requests);
    }

    [Theory]
    [InlineData(400, AiErrorKind.BadRequest)]
    [InlineData(404, AiErrorKind.BadRequest)]
    [InlineData(401, AiErrorKind.Unauthorized)]
    [InlineData(402, AiErrorKind.OutOfCredit)]
    [InlineData(403, AiErrorKind.Blocked)]
    [InlineData(408, AiErrorKind.TimedOut)]
    [InlineData(429, AiErrorKind.RateLimited)]
    [InlineData(500, AiErrorKind.Server)]
    [InlineData(418, AiErrorKind.Server)]
    public async Task HttpStatusMapsToAnError(int status, AiErrorKind kind)
    {
        var h = new FakeHandler(_ => Task.FromResult(new HttpResponseMessage((HttpStatusCode)status)
            { Content = new StringContent("{\"error\":{\"code\":1,\"message\":\"why\"}}") }));
        var ex = await Fails(Client(h));
        Assert.Equal(kind, ex.Kind);
        if (kind is AiErrorKind.BadRequest or AiErrorKind.Blocked) Assert.Equal("why", ex.Reason);
    }

    [Fact]
    public async Task ErrorMessageIsCutTo200Characters()
    {
        var h = new FakeHandler(_ => Task.FromResult(new HttpResponseMessage(HttpStatusCode.BadRequest)
            { Content = new StringContent("{\"error\":{\"message\":\"" + new string('x', 500) + "\"}}") }));
        Assert.Equal(200, (await Fails(Client(h))).Reason.Length);
    }

    [Fact]
    public async Task MidStreamErrorWithStatus200IsAnError()
    {
        var h = new FakeHandler(_ => Task.FromResult(FakeHandler.Sse(FakeHandler.Chunk("a"),
            "data: {\"error\":{\"code\":402,\"message\":\"no credit\"}}")));
        Assert.Equal(AiErrorKind.OutOfCredit, (await Fails(Client(h))).Kind);
    }

    [Theory]
    [InlineData("data: not json", AiErrorKind.BadResponse)]
    [InlineData("data: [DONE]", AiErrorKind.EmptyAnswer)]
    public async Task BadOrEmptyStreams(string line, AiErrorKind kind)
    {
        var h = new FakeHandler(_ => Task.FromResult(FakeHandler.Sse(line)));
        Assert.Equal(kind, (await Fails(Client(h))).Kind);
    }

    [Fact]
    public async Task StreamWithoutStopIsIncomplete()
    {
        var h = new FakeHandler(_ => Task.FromResult(FakeHandler.Sse(FakeHandler.Chunk("a"), FakeHandler.Chunk(null, "length"))));
        Assert.Equal(AiErrorKind.Incomplete, (await Fails(Client(h))).Kind);
    }

    [Fact]
    public async Task ConnectionFailureIsANetworkError()
    {
        var h = new FakeHandler(_ => throw new HttpRequestException("down"));
        Assert.Equal(AiErrorKind.Network, (await Fails(Client(h))).Kind);
    }

    [Fact]
    public async Task SlowServerTimesOut()
    {
        var settings = new OpenRouterSettings { Timeout = TimeSpan.FromMilliseconds(100) };
        var client = new OpenRouterClient(new HttpClient(new HangingHandler()), settings);
        Assert.Equal(AiErrorKind.TimedOut, (await Fails(client)).Kind);
    }
}

public class FixRunnerTests
{
    /// Plays one scripted outcome per call: a string is the answer, an exception is thrown.
    private sealed class ScriptedAi(params object[] script) : IAiClient
    {
        public List<ModelChoice> Models { get; } = new();
        public List<string> Texts { get; } = new();

        public async IAsyncEnumerable<string> FixAsync(string apiKey, string text, string instruction, ModelChoice model,
            [System.Runtime.CompilerServices.EnumeratorCancellation] CancellationToken ct = default)
        {
            var step = script[Models.Count];
            Models.Add(model); Texts.Add(text);
            await Task.Yield();
            if (step is Exception e) throw e;
            foreach (var piece in ((string)step).Chunk(3)) yield return new string(piece);
        }
    }

    private static readonly ModelChoice Main = new("main", null), Backup = new("backup", null);
    private static readonly Command Cmd = new() { Name = "n", Instruction = "Fix." };

    private static Task<FixResult> Run(ScriptedAi ai, string selection = "I has a cat", Command? cmd = null,
        bool quietRetry = true, IProgress<string>? partial = null) =>
        new FixRunner(ai) { Pause = TimeSpan.Zero }.RunAsync("k", selection, cmd ?? Cmd, Main, Backup, quietRetry, partial);

    private static AiException E(AiErrorKind k) => new(k);

    [Fact]
    public async Task ChangedTextGoesToReviewWithDiffAndKeepsEdges()
    {
        var ai = new ScriptedAi("I have a cat");
        var r = await Run(ai, "  I has a cat\n");
        Assert.Equal(FixStatus.Review, r.Status);
        Assert.Equal("  I have a cat\n", r.Result);
        Assert.Equal("  I has a cat\n", r.Original);
        Assert.Equal("I has a cat", ai.Texts[0]);   // only the core is sent
        Assert.Contains(r.Diff, s => s.Kind == DiffKind.Added && s.Text == "have");
        Assert.False(r.UsedBackup);
    }

    // Spaces, tabs, line breaks, a no-break space, an em space, a line separator, NEL and a zero-width space:
    // all whitespace to the Mac's `.whitespacesAndNewlines`.
    [Theory]
    [InlineData("")]
    [InlineData(" ")]
    [InlineData("   \t\n")]
    [InlineData("\r\n\r\n")]
    [InlineData("\u00A0\u2003")]
    [InlineData("\u2028\u0085 ")]
    [InlineData("\u200B")]
    public async Task WhitespaceOnlySelectionIsRefusedWithoutARequest(string selection)
    {
        var ai = new ScriptedAi();   // any call would fail: the script is empty
        foreach (var instant in new[] { false, true })
        {
            var r = await Run(ai, selection, Cmd with { ApplyInstantly = instant });
            Assert.Equal(FixStatus.Failed, r.Status);
            Assert.Equal(selection, r.Original);
            Assert.Equal("", r.Result);
            Assert.Equal(new FixFailure("Select some text first.", null), r.Failure);
        }
        var manual = await Run(ai, selection, quietRetry: false);   // the Retry button
        Assert.Equal(FixStatus.Failed, manual.Status);
        Assert.Empty(ai.Models);
    }

    // The Mac's set, listed on macOS on 2026-12-08: U+0009-000D, 0020, 0085, 00A0, 1680, 2000-200B, 2028, 2029,
    // 202F, 205F, 3000.
    [Fact]
    public void IsBlankMatchesTheMacWhitespaceSet()
    {
        Assert.True(TextCleanup.IsBlank(null));
        Assert.True(TextCleanup.IsBlank(" \t\n\r\u000B\u000C\u0085\u00A0\u1680\u2000\u200A\u200B\u2028\u2029\u202F\u205F\u3000"));
        Assert.False(TextCleanup.IsBlank(" a "));
        Assert.False(TextCleanup.IsBlank("a\u200Bb"));   // a zero-width space between words: still sent
        Assert.False(TextCleanup.IsBlank("\u00A0word\u00A0"));   // no-break spaces around a word: still sent
        Assert.False(TextCleanup.IsBlank("\uFEFF"));   // zero-width no-break space: not whitespace on the Mac
        Assert.False(TextCleanup.IsBlank("\u180E"));   // Mongolian vowel separator: not whitespace on the Mac
        Assert.False(TextCleanup.IsBlank("\u00AD"));   // soft hyphen
    }

    [Fact]
    public async Task UnchangedTextIsNoChanges() =>
        Assert.Equal(FixStatus.NoChanges, (await Run(new ScriptedAi("\"I has a cat\""), "I has a cat")).Status);

    [Fact]
    public async Task InstantCommandIsApplied()
    {
        var r = await Run(new ScriptedAi("ok"), "no", Cmd with { ApplyInstantly = true });
        Assert.Equal(FixStatus.Applied, r.Status);
        Assert.Equal("ok", r.Result);
    }

    [Fact]
    public async Task TemporaryErrorRetriesMainOnceThenUsesBackup()
    {
        var ai = new ScriptedAi(E(AiErrorKind.Server), E(AiErrorKind.Network), "I have a cat");
        var r = await Run(ai);
        Assert.Equal(new[] { Main, Main, Backup }, ai.Models);
        Assert.True(r.UsedBackup);
        Assert.Equal(FixStatus.Review, r.Status);
    }

    [Fact]
    public async Task QuietRetrySucceeds()
    {
        var ai = new ScriptedAi(E(AiErrorKind.RateLimited), "I have a cat");
        var r = await Run(ai);
        Assert.Equal(new[] { Main, Main }, ai.Models);
        Assert.False(r.UsedBackup);
    }

    [Theory]
    [InlineData(AiErrorKind.BadRequest)]
    [InlineData(AiErrorKind.Blocked)]
    [InlineData(AiErrorKind.TimedOut)]
    public async Task ErrorsThatWouldRepeatGoStraightToBackup(AiErrorKind kind)
    {
        var ai = new ScriptedAi(E(kind), "I have a cat");
        await Run(ai);
        Assert.Equal(new[] { Main, Backup }, ai.Models);
    }

    [Theory]
    [InlineData(AiErrorKind.NoKey, "No OpenRouter key yet.")]
    [InlineData(AiErrorKind.Unauthorized, "OpenRouter didn't accept your key.")]
    [InlineData(AiErrorKind.OutOfCredit, "Your OpenRouter credit or spending limit has run out.")]
    public async Task KeyAndCreditErrorsStopAtOnce(AiErrorKind kind, string message)
    {
        var ai = new ScriptedAi(E(kind));
        var r = await Run(ai);
        Assert.Equal(new[] { Main }, ai.Models);
        Assert.Equal(FixStatus.Failed, r.Status);
        Assert.Equal(message, r.Failure!.Message);
    }

    [Fact]
    public async Task BackupFailureEndsTheRun()
    {
        var ai = new ScriptedAi(E(AiErrorKind.BadRequest), E(AiErrorKind.Server));
        var r = await Run(ai);
        Assert.Equal(new[] { Main, Backup }, ai.Models);
        Assert.Equal(FixStatus.Failed, r.Status);
        Assert.Equal("OpenRouter didn't answer.", r.Failure!.Message);
    }

    [Fact]
    public async Task ManualRetryTriesMainOnceThenBackup()
    {
        var ai = new ScriptedAi(E(AiErrorKind.Server), "I have a cat");
        await Run(ai, quietRetry: false);
        Assert.Equal(new[] { Main, Backup }, ai.Models);
    }

    [Fact]
    public async Task PartialTextIsReportedAndResetOnRetry()
    {
        var seen = new List<string>();
        var ai = new ScriptedAi(E(AiErrorKind.Server), "abcdef");
        await Run(ai, "xyz", partial: new SyncProgress(seen.Add));
        Assert.Equal("", seen[0]);
        Assert.Contains("abc", seen);
        Assert.Equal("abcdef", seen[^1]);
    }

    [Fact]
    public async Task CancellingThrowsInsteadOfReportingAFailure()
    {
        using var cts = new CancellationTokenSource();
        cts.Cancel();
        var runner = new FixRunner(new ScriptedAi(E(AiErrorKind.Server))) { Pause = TimeSpan.Zero };
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
            runner.RunAsync("k", "text", Cmd, Main, Backup, cancellationToken: cts.Token));
    }

    [Fact]
    public async Task LongSelectionsSkipTheDiff()
    {
        var text = string.Join(" ", Enumerable.Repeat("word", 5_000));   // 24,999 characters
        var r = await Run(new ScriptedAi(text + " more"), text);
        Assert.Equal(FixStatus.Review, r.Status);
        Assert.Empty(r.Diff);
    }

    private sealed class SyncProgress(Action<string> report) : IProgress<string>
    {
        public void Report(string value) => report(value);
    }
}
