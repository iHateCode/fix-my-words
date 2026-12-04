namespace FixMyWords.Core;

/// Decides which OpenRouter address the app accepts from the environment (for a test server).
/// The API key travels to that address, so only https, or plain http to this PC, is allowed. As on the Mac,
/// only a debug build allows the override at all; a release build always uses OpenRouter.
public static class EndpointPolicy
{
    /// The environment variable the Windows shell reads.
    public const string Variable = "FIXMYWORDS_OPENROUTER_BASE_URL";

    /// The address to use, with a trailing slash, or null to ignore the value (use the default).
    public static Uri? Accept(string? value)
    {
        if (string.IsNullOrWhiteSpace(value) || !Uri.TryCreate(value.Trim(), UriKind.Absolute, out var url)) return null;
        var local = url.Host is "localhost" or "127.0.0.1";
        var allowed = url.Scheme == Uri.UriSchemeHttps || (url.Scheme == Uri.UriSchemeHttp && local);
        if (!allowed) return null;
        if (url.UserInfo.Length > 0) return null;   // no user:password@ tricks
        // The client joins "models" and "key" onto this, so it must end with a slash.
        return url.AbsoluteUri.EndsWith('/') ? url : new Uri(url.AbsoluteUri + "/");
    }

    /// The default settings, with the address replaced when the override is allowed (debug builds) and the
    /// value is acceptable.
    public static OpenRouterSettings Settings(string? value, bool overrideAllowed)
    {
        var settings = new OpenRouterSettings();
        if (overrideAllowed && Accept(value) is { } url) settings.BaseUrl = url;
        return settings;
    }

    /// True when the settings point somewhere other than OpenRouter, so the shell can say so.
    public static bool IsOverridden(OpenRouterSettings settings) => settings.BaseUrl != new OpenRouterSettings().BaseUrl;
}
