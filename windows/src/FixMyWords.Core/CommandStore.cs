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
/// (for example %LOCALAPPDATA%\FixMyWords). Same file format as the Mac app, so exports import on both.
public sealed class CommandStore
{
    public const int MaxInstructionLength = 4_000;

    /// Truncates an instruction to at most <see cref="MaxInstructionLength"/> text elements (the same unit import counts).
    public static string TrimInstruction(string text) => TrimToTextElements(text, MaxInstructionLength, out _);

    /// Single bounded pass: returns the instruction capped at <see cref="MaxInstructionLength"/> text elements and its final count.
    public static string TrimInstruction(string text, out int count) => TrimToTextElements(text, MaxInstructionLength, out count);

    internal static string TrimToTextElements(string text, int maxElements, out int count)
    {
        count = 0;
        if (string.IsNullOrEmpty(text) || maxElements <= 0) return "";
        var index = 0;
        while (index < text.Length)
        {
            if (count == maxElements) return text[..index];
            index += System.Globalization.StringInfo.GetNextTextElementLength(text, index);
            count++;
        }
        return text;
    }

    private readonly string _path;
    public IReadOnlyList<Command> Commands { get; private set; }

    public CommandStore(string directory)
    {
        Directory.CreateDirectory(directory);
        _path = Path.Combine(directory, "commands.json");
        Commands = BuiltInCommands.All;   // missing or broken file: start from the built-ins
        if (!File.Exists(_path)) return;
        try { Commands = Read(File.ReadAllText(_path)).Commands; }
        catch (CommandImportException)
        {
            // Set a broken file aside so the next save does not overwrite the user's commands. Unlike the Mac,
            // one `.bad` file is kept and no message is shown (see the README gap table).
            try { File.Move(_path, _path + ".bad", overwrite: true); } catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }   // unreadable just now: leave it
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

    /// Parses and checks a command file. Every problem is a CommandImportException: anything that cannot be
    /// read as a command file (not JSON, a missing, null or wrong-typed field, a bad id) is NotACommandFile.
    public static CommandFile Read(string json)
    {
        CommandFile? file;
        try { file = JsonSerializer.Deserialize<CommandFile>(json, CommandFile.Json); }
        catch (Exception e) when (e is JsonException or NotSupportedException or ArgumentException)
        {
            throw new CommandImportException(CommandImportErrorKind.NotACommandFile);
        }
        if (file is null || file.Commands.Any(c => c is null)) throw new CommandImportException(CommandImportErrorKind.NotACommandFile);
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

    // A crash never leaves half a file.
    private static void WriteAtomic(string path, string content) => StoredFile.Write(path, content, FileProtector.None);
}
