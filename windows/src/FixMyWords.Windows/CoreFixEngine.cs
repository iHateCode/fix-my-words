using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>A failed fix, carrying the core's message and button.</summary>
public sealed class FixFailedException : Exception
{
    public Core.FixFailure Failure { get; }
    public FixFailedException(Core.FixFailure failure) : base(failure.Message) => Failure = failure;
}

/// <summary>Runs fixes through the core library: shared prompt, shared commands, retry and backup rules.</summary>
public sealed class CoreFixEngine : IFixEngine
{
    private readonly Core.FixRunner _runner;
    private readonly IReadOnlyList<Core.Command> _commands;
    private readonly Func<string> _backupModel;

    /// <param name="backupModel">Returns the backup model id from Settings; empty means the default.</param>
    public CoreFixEngine(HttpClient http, Func<string> backupModel)
    {
        _runner = new Core.FixRunner(new Core.OpenRouterClient(http));
        _commands = Core.BuiltInCommands.All;
        _backupModel = backupModel;
    }

    public IReadOnlyList<FixCommand> ListCommands() =>
        _commands.Select(c => new FixCommand(c.Id.ToString(), c.Name, c.Instruction)).ToList();

    public async Task<string> FixAsync(string text, FixCommand command, string apiKey, IProgress<string>? partial, CancellationToken ct)
    {
        var core = _commands.First(c => c.Id.ToString() == command.Id);
        var backupId = _backupModel().Trim();
        var backup = backupId.Length == 0 ? Core.ModelChoice.DefaultBackup : new Core.ModelChoice(backupId, null);

        var result = await _runner.RunAsync(apiKey, text, core, Core.ModelChoice.DefaultPrimary, backup,
            quietRetry: true, partial: partial, cancellationToken: ct);
        return result.Status switch
        {
            Core.FixStatus.Failed => throw new FixFailedException(result.Failure!),
            Core.FixStatus.NoChanges => text, // the preview then shows no changes
            _ => result.Result,
        };
    }

    public string ErrorMessage(Exception failure) =>
        failure is FixFailedException f ? f.Failure.Message : Core.FixFailure.From(failure).Message;
}

/// <summary>The core's word diff behind the shell's interface.</summary>
public sealed class CoreWordDiff : IWordDiff
{
    public IReadOnlyList<DiffPart> Diff(string original, string result)
    {
        // Over the core's limit it returns nothing to highlight; the preview then shows plain text.
        if (original.Length > Core.WordDiff.MaxHighlightLength || result.Length > Core.WordDiff.MaxHighlightLength)
            return new[] { new DiffPart(DiffKind.Added, result) };
        return Core.WordDiff.Spans(original, result)
            .Select(s => new DiffPart(s.Kind switch
            {
                Core.DiffKind.Removed => DiffKind.Removed,
                Core.DiffKind.Added => DiffKind.Added,
                _ => DiffKind.Same,
            }, s.Text)).ToList();
    }
}
