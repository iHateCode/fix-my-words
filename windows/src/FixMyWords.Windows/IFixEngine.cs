using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>The one call the shell needs to fix text. <see cref="CoreFixEngine"/> is the real implementation.</summary>
public interface IFixEngine
{
    /// <summary>
    /// Runs a fix. <paramref name="partial"/> receives the answer so far. A failure comes back as a
    /// result with status Failed and its message and button, not as an exception.
    /// </summary>
    Task<Core.FixResult> FixAsync(string text, Core.Command command, string apiKey, bool quietRetry,
                                  IProgress<string>? partial, CancellationToken ct);
}
