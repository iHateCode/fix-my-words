using System.Text.Json;
using System.Text.Json.Serialization;

namespace FixMyWords.Core;

/// One command. Same JSON shape as the Mac app: id, name, instruction, applyInstantly, builtInID.
public sealed record Command
{
    [JsonPropertyName("id")] public Guid Id { get; init; } = Guid.NewGuid();
    [JsonPropertyName("name")] public string Name { get; init; } = "";
    [JsonPropertyName("instruction")] public string Instruction { get; init; } = "";
    [JsonPropertyName("applyInstantly")] public bool ApplyInstantly { get; init; }
    [JsonPropertyName("builtInID")] public string? BuiltInId { get; init; }
}

/// The command file: `{ "version": 1, "commands": [...] }`.
public sealed record CommandFile
{
    public const int CurrentVersion = 1;
    [JsonPropertyName("version")] public int Version { get; init; }
    [JsonPropertyName("commands")] public List<Command> Commands { get; init; } = new();

    internal static readonly JsonSerializerOptions Json = new() { WriteIndented = true };
}

/// The five built-in commands, from shared/commands.json.
public static class BuiltInCommands
{
    public static IReadOnlyList<Command> All { get; } = Load();

    public static Command? DefaultFor(string builtInId) => All.FirstOrDefault(c => c.BuiltInId == builtInId);

    private static IReadOnlyList<Command> Load()
    {
        var file = JsonSerializer.Deserialize<CommandFile>(SharedFiles.ReadText("commands.json"))
                   ?? throw new InvalidDataException("commands.json is empty");
        return file.Commands;
    }
}
