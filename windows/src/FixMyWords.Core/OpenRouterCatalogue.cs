using System.Net.Http.Headers;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace FixMyWords.Core;

/// One entry from `GET /api/v1/models`, cut down to what the model pickers need.
public sealed class CatalogueModel
{
    public sealed class ReasoningInfo
    {
        [JsonPropertyName("supported_efforts")] public List<string>? SupportedEfforts { get; set; }
        [JsonPropertyName("mandatory")] public bool? Mandatory { get; set; }
    }

    /// Highest first, like the catalogue.
    public static readonly IReadOnlyList<string> AllEfforts = new[] { "max", "xhigh", "high", "medium", "low", "minimal", "none" };

    [JsonPropertyName("id")] public string Id { get; set; } = "";
    [JsonPropertyName("name")] public string Name { get; set; } = "";
    [JsonPropertyName("reasoning")] public ReasoningInfo? Reasoning { get; set; }

    /// The thinking levels to offer. "none" (Off) only when listed and thinking isn't mandatory.
    /// A null `supported_efforts` means every value is accepted. Empty with no `reasoning` object.
    public IReadOnlyList<string> Efforts
    {
        get
        {
            if (Reasoning is null) return Array.Empty<string>();
            IReadOnlyList<string> listed = (IReadOnlyList<string>?)Reasoning.SupportedEfforts ?? AllEfforts;
            return Reasoning.Mandatory == true ? listed.Where(e => e != "none").ToList() : listed;
        }
    }

    /// "none" where allowed, otherwise the lowest listed level (the last entry); null with no `reasoning` object.
    public string? DefaultEffort => Efforts.Contains("none") ? "none" : Efforts.LastOrDefault();
}

/// The two OpenRouter calls the Settings screen makes besides fixing text: the model list and the key test.
/// Neither is sent any user text. Network failures (HttpRequestException) are left to the caller, as on the Mac,
/// where `FixFailure.From` turns them into "Something went wrong.".
public sealed class OpenRouterCatalogue(HttpClient http, OpenRouterSettings? settings = null)
{
    private readonly OpenRouterSettings _settings = settings ?? new OpenRouterSettings();

    private sealed class ModelList
    {
        [JsonPropertyName("data")] public List<CatalogueModel> Data { get; set; } = new();
    }

    /// `GET /api/v1/models`, sorted by name.
    public async Task<IReadOnlyList<CatalogueModel>> ModelsAsync(CancellationToken ct = default)
    {
        using var response = await http.GetAsync(new Uri(_settings.BaseUrl, "models"), ct);
        Check(response);
        var json = await response.Content.ReadAsStringAsync(ct);
        var list = JsonSerializer.Deserialize<ModelList>(json) ?? throw new JsonException("empty model list");
        return list.Data.OrderBy(m => m.Name, StringComparer.Ordinal).ToList();
    }

    /// `GET /api/v1/key` answers 200 for a working key. Throws AiException otherwise.
    public async Task TestKeyAsync(string apiKey, CancellationToken ct = default)
    {
        using var request = new HttpRequestMessage(HttpMethod.Get, new Uri(_settings.BaseUrl, "key"));
        request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", apiKey);
        using var response = await http.SendAsync(request, ct);
        Check(response);
    }

    // Deliberately not AiException.FromCode: this copies the Mac's AISettingsView.check, which maps only 401,
    // 402 and 429 and calls every other status a server error. Changing it here alone would make the two apps
    // answer "Test key" differently.
    private static void Check(HttpResponseMessage response)
    {
        var status = (int)response.StatusCode;
        switch (status)
        {
            case 200: return;
            case 401: throw new AiException(AiErrorKind.Unauthorized, "", status);
            case 402: throw new AiException(AiErrorKind.OutOfCredit, "", status);
            case 429: throw new AiException(AiErrorKind.RateLimited, "", status);
            default: throw new AiException(AiErrorKind.Server, "", status);
        }
    }
}
