using System.Text.Json;
using System.Text.Json.Serialization;

namespace FixMyWords.Core;

/// One command. Same JSON shape as the Mac app: id, name, instruction, applyInstantly, builtInID.
/// As on the Mac, every field but builtInID must be in a file, and none may be null.
public sealed record Command
{
    [JsonRequired, JsonPropertyName("id")] public Guid Id { get; init; } = Guid.NewGuid();
    [JsonRequired, JsonPropertyName("name")] public string Name { get; init; } = "";
    [JsonRequired, JsonPropertyName("instruction")] public string Instruction { get; init; } = "";
    [JsonRequired, JsonPropertyName("applyInstantly")] public bool ApplyInstantly { get; init; }
    /// Left out of a written file when null, as the Mac app does.
    [JsonPropertyName("builtInID"), JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public string? BuiltInId { get; init; }
}

/// The command file: `{ "version": 1, "commands": [...] }`.
public sealed record CommandFile
{
    public const int CurrentVersion = 1;
    [JsonRequired, JsonPropertyName("version")] public int Version { get; init; }
    [JsonRequired, JsonPropertyName("commands")] public List<Command> Commands { get; init; } = new();

    /// Reading: a null where the type allows none (an instruction, a name) is an error, not a crash later.
    internal static readonly JsonSerializerOptions Json = new() { WriteIndented = true, RespectNullableAnnotations = true };
}

/// The five built-in commands, from shared/commands.json.
public static class BuiltInCommands
{
    public static IReadOnlyList<Command> All { get; } = Load();

    public static Command? DefaultFor(string builtInId) => All.FirstOrDefault(c => c.BuiltInId == builtInId);

    private static IReadOnlyList<Command> Load()
    {
        var file = JsonSerializer.Deserialize<CommandFile>(SharedFiles.ReadText("commands.json"), CommandFile.Json)
                   ?? throw new InvalidDataException("commands.json is empty");
        return file.Commands;
    }
}
