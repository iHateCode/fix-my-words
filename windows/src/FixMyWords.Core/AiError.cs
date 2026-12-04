namespace FixMyWords.Core;

public enum AiErrorKind
{
    NoKey, Unauthorized, OutOfCredit, BadRequest, Blocked, RateLimited, Server,
    TimedOut, Network, EmptyAnswer, Incomplete, BadResponse,
}

/// What the runner does after an error on the main model.
public enum NextStep { Stop, Backup, Retry }

/// An error from the AI call. `Reason` is OpenRouter's message: untrusted text, show it as plain text only.
public sealed class AiException : Exception
{
    public AiErrorKind Kind { get; }
    public string Reason { get; }
    public int Code { get; }

    public AiException(AiErrorKind kind, string reason = "", int code = 0)
        : base($"{kind}{(reason.Length > 0 ? ": " + reason : "")}")
    {
        Kind = kind; Reason = reason; Code = code;
    }

    /// Maps an OpenRouter error code (HTTP status, or `error.code` inside a stream). The message is cut to 200 characters.
    public static AiException FromCode(int code, string? message)
    {
        var reason = message is null ? "" : (message.Length > 200 ? message[..200] : message);
        return code switch
        {
            400 or 404 => new AiException(AiErrorKind.BadRequest, reason, code),
            401 => new AiException(AiErrorKind.Unauthorized, "", code),
            402 => new AiException(AiErrorKind.OutOfCredit, "", code),
            403 => new AiException(AiErrorKind.Blocked, reason, code),
            408 => new AiException(AiErrorKind.TimedOut, "", code),
            429 => new AiException(AiErrorKind.RateLimited, "", code),
            _ => new AiException(AiErrorKind.Server, "", code),
        };
    }

    public NextStep Next => Kind switch
    {
        AiErrorKind.NoKey or AiErrorKind.Unauthorized or AiErrorKind.OutOfCredit => NextStep.Stop,
        AiErrorKind.BadRequest or AiErrorKind.Blocked or AiErrorKind.TimedOut => NextStep.Backup,
        _ => NextStep.Retry,
    };
}

/// Errors from reading the selection, thrown by the Windows shell so the core can pick the message.
public enum CaptureErrorKind { NoPermission, NothingSelected, CopyTimedOut }

public sealed class CaptureException(CaptureErrorKind kind) : Exception(kind.ToString())
{
    public CaptureErrorKind Kind { get; } = kind;
}
