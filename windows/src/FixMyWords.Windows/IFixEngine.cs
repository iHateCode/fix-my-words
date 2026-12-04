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

    /// <summary>
    /// Fixes <paramref name="text"/> with the command. Throws on failure.
    /// <paramref name="partial"/> receives the full text so far, each time it grows; the return value is the final text.
    /// </summary>
    Task<string> FixAsync(string text, FixCommand command, string apiKey, IProgress<string>? partial, CancellationToken ct);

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

    public async Task<string> FixAsync(string text, FixCommand command, string apiKey, IProgress<string>? partial, CancellationToken ct)
    {
        var words = (text + " [stub: " + command.Name + "]").Split(' ');
        var sofar = new System.Text.StringBuilder();
        foreach (var w in words)
        {
            await Task.Delay(80, ct);
            if (sofar.Length > 0) sofar.Append(' ');
            sofar.Append(w);
            partial?.Report(sofar.ToString());
        }
        return sofar.ToString();
    }

    public string ErrorMessage(Exception failure) => failure switch
    {
        OperationCanceledException => "Cancelled.",
        _ => "Something went wrong: " + failure.Message,
    };
}
