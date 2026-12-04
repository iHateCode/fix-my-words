using System.Text.Json;
using System.Text.Json.Serialization;

namespace FixMyWords.Core;

/// The button an error message offers. `null` in a FixFailure means no button.
public enum FailureAction { OpenSettings, OpenOpenRouter, OpenSystemSettings, Retry }

/// An error turned into the message and button the preview panel shows.
public sealed record FixFailure(string Message, FailureAction? Action)
{
    /// This app's key in errors.json's `perSystem` maps.
    public const string SystemKey = "windows";

    public static FixFailure From(Exception error)
    {
        var reason = "";
        string kind;
        switch (error)
        {
            case AiException ai:
                switch (ai.Kind)
                {
                    case AiErrorKind.NoKey: kind = "noKey"; break;
                    case AiErrorKind.Unauthorized: kind = "unauthorized"; break;
                    case AiErrorKind.OutOfCredit: kind = "outOfCredit"; break;
                    case AiErrorKind.BadRequest or AiErrorKind.Blocked: kind = "refused"; reason = ai.Reason; break;
                    case AiErrorKind.TimedOut: kind = "timedOut"; break;
                    default: kind = "noAnswer"; break;
                }
                break;
            case CaptureException { Kind: CaptureErrorKind.NoPermission }: kind = "noPermission"; break;
            case CaptureException: kind = "nothingSelected"; break;
            default: kind = "other"; break;
        }
        return ErrorTable.Shared.Outcome(kind, reason, SystemKey);
    }
}

/// The error-to-message table in shared/errors.json.
public sealed class ErrorTable
{
    public sealed class SystemOutcome
    {
        [JsonPropertyName("message")] public string Message { get; set; } = "";
        [JsonPropertyName("action")] public string? Action { get; set; }
    }

    public sealed class Row
    {
        [JsonPropertyName("kind")] public string Kind { get; set; } = "";
        [JsonPropertyName("message")] public string? Message { get; set; }
        [JsonPropertyName("messageWithReason")] public string? MessageWithReason { get; set; }
        [JsonPropertyName("action")] public string? Action { get; set; }
        [JsonPropertyName("perSystem")] public Dictionary<string, SystemOutcome>? PerSystem { get; set; }
    }

    [JsonPropertyName("version")] public int Version { get; set; }
    [JsonPropertyName("errors")] public List<Row> Errors { get; set; } = new();

    public static ErrorTable Shared { get; } = JsonSerializer.Deserialize<ErrorTable>(SharedFiles.ReadText("errors.json"))
        ?? throw new InvalidDataException("errors.json is empty");

    public FixFailure Outcome(string kind, string reason, string system)
    {
        var row = Errors.FirstOrDefault(r => r.Kind == kind) ?? throw new InvalidDataException($"errors.json has no row {kind}");
        if (row.PerSystem is not null && row.PerSystem.TryGetValue(system, out var o))
            return new FixFailure(o.Message, ParseAction(o.Action));
        var message = reason.Length > 0 && row.MessageWithReason is not null
            ? row.MessageWithReason.Replace("{reason}", reason)
            : row.Message ?? throw new InvalidDataException($"errors.json row {kind} has no message");
        return new FixFailure(message, ParseAction(row.Action));
    }

    private static FailureAction? ParseAction(string? name) => name switch
    {
        null => null,
        "openSettings" => FailureAction.OpenSettings,
        "openOpenRouter" => FailureAction.OpenOpenRouter,
        "openSystemSettings" => FailureAction.OpenSystemSettings,
        "retry" => FailureAction.Retry,
        _ => throw new InvalidDataException($"errors.json has an unknown action {name}"),
    };
}
