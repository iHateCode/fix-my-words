using System.Net.Http.Headers;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Threading.Channels;

namespace FixMyWords.Core;

/// One model and its own thinking level.
/// `Effort` goes to OpenRouter's `reasoning.effort`; null sends no `reasoning` field.
public sealed record ModelChoice(string Id, string? Effort)
{
    public static ModelChoice DefaultPrimary { get; } = new("openai/gpt-6-luna", "none");
    public static ModelChoice DefaultBackup { get; } = new("google/gemini-3.8-flash", "low");
}

public interface IAiClient
{
    /// Streams the answer text piece by piece, from one model. Throws AiException.
    /// The stream ends without an error only when the model said it finished normally.
    /// The key is passed in by the caller; the core never stores it.
    IAsyncEnumerable<string> FixAsync(string apiKey, string text, string instruction, ModelChoice model,
                                      CancellationToken cancellationToken = default);
}

public sealed class OpenRouterSettings
{
    public Uri BaseUrl { get; set; } = new("https://openrouter.ai/api/v1/");
    /// Whole request, keep-alives included.
    public TimeSpan Timeout { get; set; } = TimeSpan.FromSeconds(60);
    /// No bytes at all, not even a keep-alive.
    public TimeSpan IdleTimeout { get; set; } = TimeSpan.FromSeconds(20);
}

/// Streaming chat client for OpenRouter (server-sent events over HttpClient).
public sealed class OpenRouterClient(HttpClient http, OpenRouterSettings? settings = null) : IAiClient
{
    private readonly OpenRouterSettings _settings = settings ?? new OpenRouterSettings();

    public async IAsyncEnumerable<string> FixAsync(string apiKey, string text, string instruction, ModelChoice model,
        [EnumeratorCancellation] CancellationToken cancellationToken = default)
    {
        var channel = Channel.CreateUnbounded<string>();
        using var cts = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
        _ = Task.Run(() => ProduceAsync(apiKey, text, instruction, model, channel.Writer, cancellationToken, cts.Token));
        try
        {
            // Rethrows the error the producer completed the channel with, after the pieces before it.
            await foreach (var piece in channel.Reader.ReadAllAsync(cancellationToken)) yield return piece;
        }
        finally { cts.Cancel(); }   // the caller stopped early: stop the request
    }

    private async Task ProduceAsync(string apiKey, string text, string instruction, ModelChoice model,
        ChannelWriter<string> writer, CancellationToken caller, CancellationToken stop)
    {
        try
        {
            if (string.IsNullOrEmpty(apiKey)) throw new AiException(AiErrorKind.NoKey);
            using var total = CancellationTokenSource.CreateLinkedTokenSource(stop);
            total.CancelAfter(_settings.Timeout);

            using var request = MakeRequest(apiKey, text, instruction, model);
            using var response = await http.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, total.Token);
            if ((int)response.StatusCode != 200) throw await ErrorFromBody(response, total.Token);

            using var reader = new StreamReader(await response.Content.ReadAsStreamAsync(total.Token), Encoding.UTF8);
            var gotText = false;
            string? finishReason = null;
            while (true)
            {
                using var idle = CancellationTokenSource.CreateLinkedTokenSource(total.Token);
                idle.CancelAfter(_settings.IdleTimeout);
                var line = await reader.ReadLineAsync(idle.Token);
                if (line is null) break;
                if (!line.StartsWith("data: ", StringComparison.Ordinal)) continue;   // skips ": OPENROUTER PROCESSING" keep-alives
                var payload = line[6..];
                if (payload == "[DONE]") break;

                using var doc = ParseChunk(payload);
                var root = doc.RootElement;
                // A mid-stream error arrives with HTTP 200, as a chunk carrying `error`.
                if (root.TryGetProperty("error", out var error) && error.ValueKind == JsonValueKind.Object)
                    throw ErrorFromJson(error);
                if (!root.TryGetProperty("choices", out var choices) || choices.ValueKind != JsonValueKind.Array
                    || choices.GetArrayLength() == 0) continue;   // the final usage chunk has no choices
                var choice = choices[0];
                if (choice.TryGetProperty("delta", out var delta) && delta.ValueKind == JsonValueKind.Object
                    && delta.TryGetProperty("content", out var content) && content.ValueKind == JsonValueKind.String
                    && content.GetString() is { Length: > 0 } piece)
                {
                    gotText = true;
                    await writer.WriteAsync(piece, stop);
                }
                if (choice.TryGetProperty("finish_reason", out var fr) && fr.ValueKind == JsonValueKind.String)
                    finishReason = fr.GetString();
            }
            if (!gotText) throw new AiException(AiErrorKind.EmptyAnswer);
            if (finishReason != "stop") throw new AiException(AiErrorKind.Incomplete);   // "length", "error", or cut off
            writer.TryComplete();
        }
        catch (OperationCanceledException) when (!caller.IsCancellationRequested && !stop.IsCancellationRequested)
        {
            writer.TryComplete(new AiException(AiErrorKind.TimedOut));
        }
        catch (OperationCanceledException e) { writer.TryComplete(e); }
        catch (Exception e) when (e is HttpRequestException or IOException)
        {
            writer.TryComplete(new AiException(AiErrorKind.Network));
        }
        catch (Exception e) { writer.TryComplete(e); }
    }

    internal HttpRequestMessage MakeRequest(string apiKey, string text, string instruction, ModelChoice model)
    {
        var request = new HttpRequestMessage(HttpMethod.Post, new Uri(_settings.BaseUrl, "chat/completions"));
        request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", apiKey);
        request.Headers.TryAddWithoutValidation("HTTP-Referer", "https://github.com/iHateCode/fix-my-words");
        request.Headers.TryAddWithoutValidation("X-Title", "Fix My Words");
        request.Content = new StringContent(BuildBody(text, instruction, model), Encoding.UTF8, "application/json");
        return request;
    }

    internal static string BuildBody(string text, string instruction, ModelChoice model) =>
        JsonSerializer.Serialize(new ChatRequest
        {
            Model = model.Id,
            Messages = PromptBuilder.Messages(text, instruction),
            Stream = true,
            Reasoning = model.Effort is null ? null : new ReasoningField { Effort = model.Effort },
        });

    /// Reads at most 8 KB of the error body for OpenRouter's message.
    private static async Task<AiException> ErrorFromBody(HttpResponseMessage response, CancellationToken token)
    {
        var buffer = new byte[8_192];
        var count = 0;
        await using var stream = await response.Content.ReadAsStreamAsync(token);
        while (count < buffer.Length)
        {
            var n = await stream.ReadAsync(buffer.AsMemory(count), token);
            if (n == 0) break;
            count += n;
        }
        string? message = null;
        try
        {
            using var doc = JsonDocument.Parse(buffer.AsMemory(0, count));
            if (doc.RootElement.TryGetProperty("error", out var e) && e.TryGetProperty("message", out var m)
                && m.ValueKind == JsonValueKind.String) message = m.GetString();
        }
        catch (JsonException) { }
        return AiException.FromCode((int)response.StatusCode, message);
    }

    private static AiException ErrorFromJson(JsonElement error)
    {
        if (!error.TryGetProperty("code", out var code) || !code.TryGetInt32(out var c))
            return new AiException(AiErrorKind.BadResponse);
        var message = error.TryGetProperty("message", out var m) && m.ValueKind == JsonValueKind.String ? m.GetString() : null;
        return AiException.FromCode(c, message);
    }

    private static JsonDocument ParseChunk(string payload)
    {
        try { return JsonDocument.Parse(payload); }
        catch (JsonException) { throw new AiException(AiErrorKind.BadResponse); }
    }

    private sealed class ChatRequest
    {
        [JsonPropertyName("model")] public string Model { get; set; } = "";
        [JsonPropertyName("messages")] public IReadOnlyList<ChatMessage> Messages { get; set; } = Array.Empty<ChatMessage>();
        [JsonPropertyName("stream")] public bool Stream { get; set; }
        [JsonPropertyName("reasoning"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
        public ReasoningField? Reasoning { get; set; }
    }

    private sealed class ReasoningField
    {
        [JsonPropertyName("effort")] public string Effort { get; set; } = "";
    }
}
