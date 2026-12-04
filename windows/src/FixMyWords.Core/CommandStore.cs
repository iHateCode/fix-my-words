using System.Text.Json;

namespace FixMyWords.Core;

public enum CommandImportErrorKind { UnsupportedVersion, Empty, InvalidCommand, NotACommandFile }

public sealed class CommandImportException(CommandImportErrorKind kind, string detail = "")
    : Exception($"{kind} {detail}".Trim())
{
    public CommandImportErrorKind Kind { get; } = kind;
    /// The version number, or the name of the invalid command.
    public string Detail { get; } = detail;
}

/// The user's command list, kept in `commands.json` inside the folder given by the shell
/// (for example %APPDATA%\FixMyWords). Same file format as the Mac app, so exports import on both.
public sealed class CommandStore
{
    public const int MaxInstructionLength = 4_000;

    private readonly string _path;
    public IReadOnlyList<Command> Commands { get; private set; }

    public CommandStore(string directory)
    {
        Directory.CreateDirectory(directory);
        _path = Path.Combine(directory, "commands.json");
        try { Commands = Read(File.ReadAllText(_path)).Commands; }
        catch (Exception e) when (e is IOException or JsonException or CommandImportException or UnauthorizedAccessException)
        {
            Commands = BuiltInCommands.All;   // missing or broken file: start from the built-ins
        }
    }

    public void Save(IReadOnlyList<Command> updated)
    {
        WriteAtomic(_path, Serialize(updated));
        Commands = updated;
    }

    /// Puts a built-in command back to its default text, keeping its id so its hotkey survives.
    public void ResetToDefault(Command command)
    {
        if (command.BuiltInId is null || BuiltInCommands.DefaultFor(command.BuiltInId) is not { } fresh) return;
        Save(Commands.Select(c => c.Id == command.Id ? fresh with { Id = command.Id } : c).ToList());
    }

    /// Replaces the list with the file's commands (it does not merge).
    public void ImportFile(string path) => Save(Read(File.ReadAllText(path)).Commands);

    public void ExportFile(string path) => WriteAtomic(path, Serialize(Commands));

    /// Parses and checks a command file.
    public static CommandFile Read(string json)
    {
        CommandFile? file;
        try { file = JsonSerializer.Deserialize<CommandFile>(json); }
        catch (JsonException) { throw new CommandImportException(CommandImportErrorKind.NotACommandFile); }
        if (file is null) throw new CommandImportException(CommandImportErrorKind.NotACommandFile);
        if (file.Version != CommandFile.CurrentVersion)
            throw new CommandImportException(CommandImportErrorKind.UnsupportedVersion, file.Version.ToString());
        if (file.Commands.Count == 0) throw new CommandImportException(CommandImportErrorKind.Empty);
        // An empty name is allowed, as in the editor, which shows it as "Untitled"; so every export imports again.
        foreach (var c in file.Commands.Where(c => WordDiff.CharacterCount(c.Instruction) > MaxInstructionLength))
            throw new CommandImportException(CommandImportErrorKind.InvalidCommand, c.Name);
        return file;
    }

    public static string Serialize(IReadOnlyList<Command> commands) =>
        JsonSerializer.Serialize(new CommandFile { Version = CommandFile.CurrentVersion, Commands = commands.ToList() },
                                 CommandFile.Json);

    internal static void WriteAtomic(string path, string content)
    {
        var temp = path + ".tmp";
        File.WriteAllText(temp, content, new System.Text.UTF8Encoding(false));
        File.Move(temp, path, overwrite: true);   // a crash never leaves half a file
    }
}
