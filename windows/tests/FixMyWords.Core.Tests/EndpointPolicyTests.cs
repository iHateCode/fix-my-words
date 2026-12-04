using Xunit;

namespace FixMyWords.Core.Tests;

public class EndpointPolicyTests
{
    [Theory]
    [InlineData("https://example.com/api/v1/", "https://example.com/api/v1/")]
    [InlineData("https://example.com/api/v1", "https://example.com/api/v1/")]
    [InlineData("http://localhost:8080/v1", "http://localhost:8080/v1/")]
    [InlineData("http://127.0.0.1:9000/", "http://127.0.0.1:9000/")]
    [InlineData("  https://example.com/x/  ", "https://example.com/x/")]
    public void AcceptsHttpsAndLocalHttp(string input, string expected) =>
        Assert.Equal(expected, EndpointPolicy.Accept(input)!.AbsoluteUri);

    [Theory]
    [InlineData("http://example.com/v1/")]
    [InlineData("http://192.168.1.5/v1/")]
    [InlineData("http://localhost.evil.com/")]
    [InlineData("http://127.0.0.1.evil.com/")]
    [InlineData("https://user:pass@example.com/")]
    [InlineData("http://user@localhost/")]
    [InlineData("file:///etc/passwd")]
    [InlineData("file:/etc/passwd")]
    [InlineData("javascript:alert(1)")]
    [InlineData("ftp://localhost/")]
    [InlineData("not a url")]
    [InlineData("//example.com/v1/")]
    public void RefusesEverythingElse(string input) => Assert.Null(EndpointPolicy.Accept(input));

    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData("   ")]
    public void IgnoresEmpty(string? input) => Assert.Null(EndpointPolicy.Accept(input));

    [Fact]
    public void SettingsKeepTheDefaultWhenTheValueIsRefused()
    {
        var def = new OpenRouterSettings().BaseUrl;
        Assert.Equal(def, EndpointPolicy.Settings("http://example.com/", overrideAllowed: true).BaseUrl);
        Assert.Equal(def, EndpointPolicy.Settings(null, overrideAllowed: true).BaseUrl);
        Assert.Equal(new Uri("http://localhost:1234/"), EndpointPolicy.Settings("http://localhost:1234", overrideAllowed: true).BaseUrl);
        Assert.True(EndpointPolicy.IsOverridden(EndpointPolicy.Settings("http://localhost:1234", overrideAllowed: true)));
        Assert.False(EndpointPolicy.IsOverridden(EndpointPolicy.Settings(null, overrideAllowed: true)));
    }

    [Theory]
    [InlineData("http://localhost:1234")]
    [InlineData("https://example.com/api/v1/")]
    public void AReleaseBuildIgnoresTheOverride(string value)
    {
        var settings = EndpointPolicy.Settings(value, overrideAllowed: false);
        Assert.Equal(new OpenRouterSettings().BaseUrl, settings.BaseUrl);
        Assert.False(EndpointPolicy.IsOverridden(settings));
    }
}
