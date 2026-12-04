using System.Text.Json.Serialization;

namespace FixMyWords.Core;

/// One chat message in the request.
public sealed record ChatMessage(
    [property: JsonPropertyName("role")] string Role,
    [property: JsonPropertyName("content")] string Content);

public static class PromptBuilder
{
    /// The system prompt, from shared/system-prompt.txt.
    public static string SystemPrompt { get; } = SharedFiles.ReadText("system-prompt.txt");

    /// The two messages sent for one fix.
    public static IReadOnlyList<ChatMessage> Messages(string text, string instruction) => new[]
    {
        new ChatMessage("system", SystemPrompt),
        new ChatMessage("user", $"Instruction: {instruction}\n\n<text>\n{text}\n</text>"),
    };
}
