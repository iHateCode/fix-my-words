namespace FixMyWords.Core;

public enum FixStatus { Review, NoChanges, Failed, Applied }

/// The outcome of one fix.
/// Review: show `Diff` (empty when the text is too long to highlight) and `Result`.
/// Applied: the command applies instantly, so paste `Result`.
public sealed record FixResult(
    FixStatus Status,
    string Original,
    string Result,
    IReadOnlyList<DiffSpan> Diff,
    bool UsedBackup,
    FixFailure? Failure);

/// Runs one fix: main model, one quiet retry of it, then the backup. Ported from the Mac app's FixSession.
public sealed class FixRunner(IAiClient ai)
{
    /// Pause before a retry or the backup. Tests set it to zero.
    public TimeSpan Pause { get; set; } = TimeSpan.FromSeconds(1);

    /// `quietRetry` false is the manual Retry button: main model once, then the backup.
    /// `partial` receives the answer so far; it gets an empty string when an attempt starts again.
    public async Task<FixResult> RunAsync(string apiKey, string selection, Command command,
        ModelChoice primary, ModelChoice backup, bool quietRetry = true,
        IProgress<string>? partial = null, CancellationToken cancellationToken = default)
    {
        // Only whitespace: refuse as "Select some text first." and send nothing, as the Mac does.
        if (TextCleanup.IsBlank(selection))
            return new FixResult(FixStatus.Failed, selection, "", Array.Empty<DiffSpan>(), false,
                FixFailure.From(new CaptureException(CaptureErrorKind.NothingSelected)));
        var edges = TextCleanup.SplitEdges(selection);
        var model = primary;
        var retriedPrimary = !quietRetry;
        while (true)
        {
            try
            {
                return await AttemptAsync(apiKey, selection, edges, command, model, primary, partial, cancellationToken);
            }
            catch (Exception error)
            {
                cancellationToken.ThrowIfCancellationRequested();   // Cancel: ignore the error it causes
                var next = (error as AiException)?.Next ?? NextStep.Stop;
                if (model == primary && next == NextStep.Retry && !retriedPrimary) retriedPrimary = true;
                else if (model == primary && next != NextStep.Stop && backup != primary) model = backup;
                else return new FixResult(FixStatus.Failed, selection, "", Array.Empty<DiffSpan>(), false, FixFailure.From(error));
                if (Pause > TimeSpan.Zero) await Task.Delay(Pause, cancellationToken);
            }
        }
    }

    private async Task<FixResult> AttemptAsync(string apiKey, string selection, Edges edges, Command command,
        ModelChoice model, ModelChoice primary, IProgress<string>? partial, CancellationToken ct)
    {
        partial?.Report("");   // drops partial text from a failed attempt
        var answer = new System.Text.StringBuilder();
        await foreach (var piece in ai.FixAsync(apiKey, edges.Core, command.Instruction, model, ct))
        {
            answer.Append(piece);
            partial?.Report(answer.ToString());
        }

        var fixedText = TextCleanup.CleanIfSafe(answer.ToString(), edges.Core);
        if (fixedText == edges.Core) return new FixResult(FixStatus.NoChanges, selection, selection, Array.Empty<DiffSpan>(), false, null);
        var result = edges.Lead + fixedText + edges.Trail;   // keep the surrounding spaces and line breaks
        var usedBackup = model != primary;
        if (command.ApplyInstantly) return new FixResult(FixStatus.Applied, selection, result, Array.Empty<DiffSpan>(), usedBackup, null);
        // Too long to highlight: an empty diff tells the preview to show the plain result.
        var diff = WordDiff.CharacterCount(edges.Core) > WordDiff.MaxHighlightLength
            ? Array.Empty<DiffSpan>()
            : WordDiff.Spans(edges.Core, fixedText);
        return new FixResult(FixStatus.Review, selection, result, diff, usedBackup, null);
    }
}
