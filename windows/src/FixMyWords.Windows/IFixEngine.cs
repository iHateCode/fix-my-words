namespace FixMyWords.Windows;

/// <summary>A command the user can run on selected text.</summary>
public sealed record FixCommand(string Id, string Name, string Instruction);

/// <summary>
/// The only calls the shell needs from the core library. Wiring the real core
/// later means writing one class that implements this.
/// </summary>
public interface IFixEngine
{
    IReadOnlyList<FixCommand> ListCommands();

    /// <summary>Fixes <paramref name="text"/> with the command. Throws on failure.</summary>
    Task<string> FixAsync(string text, FixCommand command, string apiKey, CancellationToken ct);

    /// <summary>The message to show the user for a failure.</summary>
    string ErrorMessage(Exception failure);
}

/// <summary>Stand-in until the core library is wired in. Returns the text with a marker.</summary>
public sealed class StubFixEngine : IFixEngine
{
    private static readonly FixCommand[] Commands =
    {
        new("proofread", "Proofread", "Fix spelling, grammar and punctuation only."),
        new("rewrite", "Rewrite", "Rewrite this to read more clearly."),
        new("friendlier", "Friendlier", "Make this warmer and friendlier."),
        new("professional", "More professional", "Make this more professional."),
    };

    public IReadOnlyList<FixCommand> ListCommands() => Commands;

    public async Task<string> FixAsync(string text, FixCommand command, string apiKey, CancellationToken ct)
    {
        await Task.Delay(300, ct);
        return text + " [stub: " + command.Name + "]";
    }

    public string ErrorMessage(Exception failure) => failure switch
    {
        OperationCanceledException => "Cancelled.",
        _ => "Something went wrong: " + failure.Message,
    };
}
