using System.Net;
using FixMyWords.Core;
using Xunit;

namespace FixMyWords.Core.Tests;

public class CatalogueTests
{
    private static HttpResponseMessage Json(string body, HttpStatusCode code = HttpStatusCode.OK) =>
        new(code) { Content = new StringContent(body) };

    [Fact]
    public async Task ModelsAreSortedByNameAndEffortsCutDown()
    {
        var h = new FakeHandler(_ => Task.FromResult(Json("""
            {"data":[
              {"id":"z/last","name":"Zed"},
              {"id":"a/one","name":"Alpha","reasoning":{"supported_efforts":["high","low","none"]}},
              {"id":"b/two","name":"Beta","reasoning":{"supported_efforts":["high","none"],"mandatory":true}},
              {"id":"c/three","name":"Gamma","reasoning":{}}
            ]}
            """)));
        var models = await new OpenRouterCatalogue(new HttpClient(h)).ModelsAsync();
        Assert.Equal("https://openrouter.ai/api/v1/models", h.Requests[0].RequestUri!.ToString());
        Assert.Equal(new[] { "a/one", "b/two", "c/three", "z/last" }, models.Select(m => m.Id));
        Assert.Equal(new[] { "high", "low", "none" }, models[0].Efforts);
        Assert.Equal("none", models[0].DefaultEffort);
        Assert.Equal(new[] { "high" }, models[1].Efforts);      // mandatory thinking: no "none"
        Assert.Equal("high", models[1].DefaultEffort);
        Assert.Equal(CatalogueModel.AllEfforts, models[2].Efforts);   // null list: everything accepted
        Assert.Empty(models[3].Efforts);                        // no reasoning object
        Assert.Null(models[3].DefaultEffort);
    }

    [Fact]
    public async Task NoneIsNotTheDefaultWhenNotListed()
    {
        var h = new FakeHandler(_ => Task.FromResult(Json("""
            {"data":[{"id":"m","name":"M","reasoning":{"supported_efforts":["high","medium"]}}]}
            """)));
        var m = (await new OpenRouterCatalogue(new HttpClient(h)).ModelsAsync())[0];
        Assert.Equal("medium", m.DefaultEffort);
    }

    [Fact]
    public async Task ModelsFailsOnStatusAndOnBadJson()
    {
        var bad = new FakeHandler(_ => Task.FromResult(Json("x", HttpStatusCode.InternalServerError)));
        Assert.Equal(AiErrorKind.Server, (await Assert.ThrowsAsync<AiException>(() => new OpenRouterCatalogue(new HttpClient(bad)).ModelsAsync())).Kind);
        var notJson = new FakeHandler(_ => Task.FromResult(Json("<html>")));
        await Assert.ThrowsAnyAsync<System.Text.Json.JsonException>(() => new OpenRouterCatalogue(new HttpClient(notJson)).ModelsAsync());
    }

    [Fact]
    public async Task TestKeySendsTheKeyAndAcceptsTheStatus200()
    {
        var h = new FakeHandler(_ => Task.FromResult(Json("{}")));
        await new OpenRouterCatalogue(new HttpClient(h)).TestKeyAsync("secret");
        Assert.Equal("https://openrouter.ai/api/v1/key", h.Requests[0].RequestUri!.ToString());
        Assert.Equal("Bearer secret", h.Requests[0].Headers.Authorization!.ToString());
    }

    [Theory]
    [InlineData(401, AiErrorKind.Unauthorized, "OpenRouter didn't accept your key.")]
    [InlineData(402, AiErrorKind.OutOfCredit, "Your OpenRouter credit or spending limit has run out.")]
    [InlineData(429, AiErrorKind.RateLimited, "OpenRouter didn't answer.")]
    [InlineData(403, AiErrorKind.Server, "OpenRouter didn't answer.")]
    [InlineData(500, AiErrorKind.Server, "OpenRouter didn't answer.")]
    public async Task TestKeyMapsStatusesAsTheMacAppDoes(int status, AiErrorKind kind, string message)
    {
        var h = new FakeHandler(_ => Task.FromResult(Json("{}", (HttpStatusCode)status)));
        var ex = await Assert.ThrowsAsync<AiException>(() => new OpenRouterCatalogue(new HttpClient(h)).TestKeyAsync("k"));
        Assert.Equal(kind, ex.Kind);
        Assert.Equal(message, FixFailure.From(ex).Message);
    }
}
