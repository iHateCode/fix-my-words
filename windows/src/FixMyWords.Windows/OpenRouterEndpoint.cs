using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>
/// Makes the OpenRouter settings for the client, the model list and the key test. The environment variable
/// FIXMYWORDS_OPENROUTER_BASE_URL points them at a test server.
/// </summary>
public static class OpenRouterEndpoint
{
    public const string Variable = "FIXMYWORDS_OPENROUTER_BASE_URL";

    public static Core.OpenRouterSettings Settings() => Settings(Environment.GetEnvironmentVariable(Variable));

    internal static Core.OpenRouterSettings Settings(string? value)
    {
        var settings = new Core.OpenRouterSettings();
        if (Accept(value) is { } url) settings.BaseUrl = url;
        return settings;
    }

    // Only https, or plain http to this PC. Anything else is ignored, so a stray variable can never
    // send the API key to another machine over an unencrypted connection.
    internal static Uri? Accept(string? value)
    {
        if (string.IsNullOrWhiteSpace(value) || !Uri.TryCreate(value.Trim(), UriKind.Absolute, out var url)) return null;
        var local = url.Host is "localhost" or "127.0.0.1";
        if (!(url.Scheme == Uri.UriSchemeHttps || (url.Scheme == Uri.UriSchemeHttp && local))) return null;
        if (url.UserInfo.Length > 0) return null; // no user:password@ tricks
        // The core joins "models" and "key" onto this, so it must end with a slash.
        return url.AbsoluteUri.EndsWith('/') ? url : new Uri(url.AbsoluteUri + "/");
    }
}
