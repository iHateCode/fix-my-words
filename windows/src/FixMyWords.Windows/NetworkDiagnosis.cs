using System.Net;
using System.Net.Http;

namespace FixMyWords.Windows;

public enum NetworkProblem { None, Tls, Proxy, Connect }

/// <summary>
/// Sits in front of the HTTP handler and notes why a request failed to connect, so the app can say
/// "your company proxy or security tool is in the way" instead of a vague error. Sees no request or response body.
/// </summary>
public sealed class DiagnosticHandler(HttpMessageHandler inner) : DelegatingHandler(inner)
{
    private static int _last; // a NetworkProblem; an int so Interlocked can swap it

    /// <summary>The problem seen since the last call, then cleared.</summary>
    public static NetworkProblem Take() => (NetworkProblem)Interlocked.Exchange(ref _last, (int)NetworkProblem.None);

    protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken ct)
    {
        try
        {
            var response = await base.SendAsync(request, ct);
            if (response.StatusCode == HttpStatusCode.ProxyAuthenticationRequired) Record(NetworkProblem.Proxy);
            return response;
        }
        catch (HttpRequestException e)
        {
            var problem = e.HttpRequestError switch
            {
                HttpRequestError.SecureConnectionError => NetworkProblem.Tls,
                HttpRequestError.ProxyTunnelError => NetworkProblem.Proxy,
                HttpRequestError.NameResolutionError or HttpRequestError.ConnectionError => NetworkProblem.Connect,
                _ => NetworkProblem.None,
            };
            if (problem != NetworkProblem.None) Record(problem);
            throw;
        }
    }

    private static void Record(NetworkProblem problem)
    {
        Interlocked.Exchange(ref _last, (int)problem);
        Log.Note("network", "problem=" + problem);
    }

    /// <summary>The message to show for a problem, or null when there was none.</summary>
    public static string? Message(NetworkProblem problem) => problem switch
    {
        NetworkProblem.Tls => Strings.NetworkTls,
        NetworkProblem.Proxy => Strings.NetworkProxy,
        NetworkProblem.Connect => Strings.NetworkConnect,
        _ => null,
    };
}
