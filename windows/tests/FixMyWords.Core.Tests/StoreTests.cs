using FixMyWords.Core;
using Xunit;

namespace FixMyWords.Core.Tests;

public sealed class TempDir : IDisposable
{
    public string Path { get; } = System.IO.Path.Combine(System.IO.Path.GetTempPath(), "fmw-" + Guid.NewGuid().ToString("N"));
    public TempDir() => Directory.CreateDirectory(Path);
    public void Dispose() { try { Directory.Delete(Path, true); } catch (IOException) { } }
}

public class CommandStoreTests
{
    [Fact]
    public void StartsWithBuiltInsAndSaveSurvivesReopen()
    {
        using var dir = new TempDir();
        var store = new CommandStore(dir.Path);
        Assert.Equal(5, store.Commands.Count);
        var mine = BuiltInCommands.All.Append(new Command { Name = "Mine", Instruction = "Do it." }).ToList();
        store.Save(mine);
        Assert.Equal(mine, new CommandStore(dir.Path).Commands);
    }

    [Fact]
    public void BrokenFileFallsBackToBuiltIns()
    {
        using var dir = new TempDir();
        File.WriteAllText(Path.Combine(dir.Path, "commands.json"), "{ nope");
        Assert.Equal(BuiltInCommands.All, new CommandStore(dir.Path).Commands);
        Assert.True(File.Exists(Path.Combine(dir.Path, "commands.json.bad")));
    }

    [Fact]
    public void ExportThenImportRoundTrips()
    {
        using var dir = new TempDir();
        var a = new CommandStore(Path.Combine(dir.Path, "a"));
        a.Save(new[] { new Command { Name = "", Instruction = "x", ApplyInstantly = true } });   // empty name is allowed
        var file = Path.Combine(dir.Path, "export.json");
        a.ExportFile(file);
        var b = new CommandStore(Path.Combine(dir.Path, "b"));
        b.ImportFile(file);
        Assert.Equal(a.Commands, b.Commands);
    }

    [Fact]
    public void ImportsTheMacAppFormat()
    {
        const string mac = "{\n  \"commands\" : [\n    {\n      \"applyInstantly\" : false,\n      \"builtInID\" : \"shorter\",\n      \"id\" : \"5F1C0001-0000-4000-8000-000000000005\",\n      \"instruction\" : \"Make this shorter.\",\n      \"name\" : \"Shorter\"\n    }\n  ],\n  \"version\" : 1\n}";
        var file = CommandStore.Read(mac);
        Assert.Equal("shorter", file.Commands[0].BuiltInId);
        Assert.Equal(Guid.Parse("5F1C0001-0000-4000-8000-000000000005"), file.Commands[0].Id);
    }

    private const string OneCommand = "{\"id\":\"AAAAAAAA-0000-4000-8000-000000000001\",\"name\":\"a\",\"instruction\":\"b\",\"applyInstantly\":false}";

    [Theory]
    [InlineData("{\"version\":2,\"commands\":[" + OneCommand + "]}", CommandImportErrorKind.UnsupportedVersion)]
    [InlineData("{\"version\":1,\"commands\":[]}", CommandImportErrorKind.Empty)]
    [InlineData("not json", CommandImportErrorKind.NotACommandFile)]
    [InlineData("{\"commands\":[" + OneCommand + "]}", CommandImportErrorKind.NotACommandFile)]          // no version
    [InlineData("{\"version\":1}", CommandImportErrorKind.NotACommandFile)]                              // no commands
    [InlineData("{\"version\":1,\"commands\":null}", CommandImportErrorKind.NotACommandFile)]
    [InlineData("{\"version\":1,\"commands\":[null]}", CommandImportErrorKind.NotACommandFile)]
    [InlineData("{\"version\":1,\"commands\":[{\"id\":\"AAAAAAAA-0000-4000-8000-000000000001\",\"name\":\"a\",\"instruction\":null,\"applyInstantly\":false}]}", CommandImportErrorKind.NotACommandFile)]
    [InlineData("{\"version\":1,\"commands\":[{\"id\":\"AAAAAAAA-0000-4000-8000-000000000001\",\"name\":null,\"instruction\":\"b\",\"applyInstantly\":false}]}", CommandImportErrorKind.NotACommandFile)]
    public void BadFilesAreRefused(string json, CommandImportErrorKind kind) =>
        Assert.Equal(kind, Assert.Throws<CommandImportException>(() => CommandStore.Read(json)).Kind);

    [Fact]
    public void ANullInstructionInTheSavedFileDoesNotStopTheAppAndIsSetAside()
    {
        using var dir = new TempDir();
        var path = Path.Combine(dir.Path, "commands.json");
        const string broken = "{\"version\":1,\"commands\":[{\"id\":\"AAAAAAAA-0000-4000-8000-000000000001\",\"name\":\"a\",\"instruction\":null,\"applyInstantly\":false}]}";
        File.WriteAllText(path, broken);
        var store = new CommandStore(dir.Path);   // must not throw: it runs at app start
        Assert.Equal(BuiltInCommands.All, store.Commands);
        Assert.False(File.Exists(path));
        Assert.Equal(broken, File.ReadAllText(path + ".bad"));   // the user's file is kept, not overwritten by the next save
    }

    [Fact]
    public void ExportLeavesOutANullBuiltInId()
    {
        var json = CommandStore.Serialize(new[] { new Command { Name = "Mine", Instruction = "x" } });
        Assert.DoesNotContain("builtInID", json);
        Assert.Contains("\"builtInID\": \"proofread\"", CommandStore.Serialize(BuiltInCommands.All));
    }

    [Fact]
    public void LongInstructionIsRefused()
    {
        var json = CommandStore.Serialize(new[] { new Command { Name = "Big", Instruction = new string('x', 4_001) } });
        var ex = Assert.Throws<CommandImportException>(() => CommandStore.Read(json));
        Assert.Equal(CommandImportErrorKind.InvalidCommand, ex.Kind);
        Assert.Equal("Big", ex.Detail);
    }

    [Fact]
    public void TrimInstructionCountsEmojiAndGraphemesLikeImport()
    {
        // 4,000 surrogate-pair emoji = 8,000 UTF-16 units, 4,000 text elements: kept whole and accepted by Read.
        var fourThousandEmoji = string.Concat(Enumerable.Repeat("😀", CommandStore.MaxInstructionLength));
        Assert.Equal(8_000, fourThousandEmoji.Length);
        Assert.Equal(fourThousandEmoji, CommandStore.TrimInstruction(fourThousandEmoji));
        var json = CommandStore.Serialize(new[] { new Command { Name = "Emoji", Instruction = fourThousandEmoji } });
        Assert.Equal(fourThousandEmoji, CommandStore.Read(json).Commands[0].Instruction);

        // One more emoji trims cleanly on the text-element boundary without splitting a surrogate pair or ZWJ cluster.
        var over = fourThousandEmoji + "👨‍👩‍👧‍👦";
        var trimmed = CommandStore.TrimInstruction(over, out var trimmedCount);
        Assert.Equal(fourThousandEmoji, trimmed);
        Assert.Equal(CommandStore.MaxInstructionLength, trimmedCount);
        Assert.Equal(CommandStore.MaxInstructionLength, WordDiff.CharacterCount(trimmed));

        // Combining marks, ZWJ family emoji and CRLF each count as one text element.
        var mixed = "e\u0301👨‍👩‍👧‍👦\r\nx";
        Assert.Equal("e\u0301👨‍👩‍👧‍👦\r\n", CommandStore.TrimToTextElements(mixed, 3, out var mixedCount));
        Assert.Equal(3, mixedCount);
        Assert.Equal(3, WordDiff.CharacterCount(CommandStore.TrimToTextElements(mixed, 3, out _)));

        // Boundary cases: empty input, zero cap, and under-limit passthrough.
        Assert.Equal("", CommandStore.TrimToTextElements("", 3, out var emptyCount));
        Assert.Equal(0, emptyCount);
        Assert.Equal("", CommandStore.TrimToTextElements("abc", 0, out var zeroCount));
        Assert.Equal(0, zeroCount);
        const string under = "abc";
        var same = CommandStore.TrimToTextElements(under, 5, out var underCount);
        Assert.Same(under, same);
        Assert.Equal(3, underCount);
    }

    [Fact]
    public void ResetKeepsTheIdAndRestoresTheText()
    {
        using var dir = new TempDir();
        var store = new CommandStore(dir.Path);
        var edited = store.Commands[0] with { Instruction = "changed" };
        store.Save(new[] { edited }.Concat(store.Commands.Skip(1)).ToList());
        store.ResetToDefault(edited);
        Assert.Equal(BuiltInCommands.All[0], store.Commands[0]);
    }

    [Fact]
    public void ResetIgnoresUserCommands()
    {
        using var dir = new TempDir();
        var store = new CommandStore(dir.Path);
        var mine = new Command { Name = "Mine", Instruction = "x" };
        store.Save(new[] { mine });
        store.ResetToDefault(mine);
        Assert.Equal(new[] { mine }, store.Commands);
    }
}

public class HistoryStoreTests
{
    private static readonly DateTimeOffset Day0 = new(2026, 12, 4, 9, 0, 0, TimeSpan.Zero);

    [Fact]
    public void AddsNewestFirstAndSurvivesReopen()
    {
        using var dir = new TempDir();
        var now = Day0;
        var h = new HistoryStore(dir.Path, FileProtector.None, () => now);
        h.Add("a", "A", "Proofread");
        now = now.AddMinutes(1);
        h.Add("b", "B", "Rewrite");
        Assert.Equal(new[] { "b", "a" }, h.Entries.Select(e => e.Original));
        Assert.Equal(new[] { "b", "a" }, new HistoryStore(dir.Path, FileProtector.None, () => now).Entries.Select(e => e.Original));
    }

    [Fact]
    public void EntriesOlderThan30DaysAreRemoved()
    {
        using var dir = new TempDir();
        var now = Day0;
        var h = new HistoryStore(dir.Path, FileProtector.None, () => now);
        h.Add("old", "O", "c");
        now = Day0.AddDays(30).AddSeconds(-1);
        h.Add("mid", "M", "c");
        Assert.Equal(2, h.Entries.Count);                       // 30 days minus a second: both kept
        now = Day0.AddDays(30).AddSeconds(1);
        Assert.Single(new HistoryStore(dir.Path, FileProtector.None, () => now).Entries);   // pruned when the store opens
        h.Add("new", "N", "c");                                 // pruned when one is added
        Assert.Equal(new[] { "new", "mid" }, h.Entries.Select(e => e.Original));
    }

    [Fact]
    public void DisabledStoreAddsNothingButKeepsSavedEntries()
    {
        using var dir = new TempDir();
        var h = new HistoryStore(dir.Path, FileProtector.None, () => Day0);
        h.Add("a", "A", "c");
        h.IsEnabled = false;
        h.Add("b", "B", "c");
        Assert.Single(h.Entries);
    }

    [Fact]
    public void ClearAndSearch()
    {
        using var dir = new TempDir();
        var h = new HistoryStore(dir.Path, FileProtector.None, () => Day0);
        h.Add("Hello World", "hello there", "c");
        h.Add("Other", "stuff", "c");
        Assert.Single(h.Search("WORLD"));
        Assert.Single(h.Search("there"));
        Assert.Equal(2, h.Search("").Count);
        h.Clear();
        Assert.Empty(new HistoryStore(dir.Path, FileProtector.None, () => Day0).Entries);
    }

    [Fact]
    public void BrokenFileStartsEmpty()
    {
        using var dir = new TempDir();
        File.WriteAllText(Path.Combine(dir.Path, "history.json"), "###");
        Assert.Empty(new HistoryStore(dir.Path, FileProtector.None, () => Day0).Entries);
    }
}

/// Stands in for DPAPI: reversible, not plain text, and refuses bytes it did not write.
internal sealed class FakeProtector : IFileProtector
{
    private static readonly byte[] Mark = "ENC:"u8.ToArray();
    public bool FailNextProtect { get; set; }

    public byte[] Protect(byte[] data)
    {
        if (FailNextProtect) { FailNextProtect = false; throw new IOException("disk full"); }
        return Mark.Concat(data.Select(b => (byte)(b ^ 0x5A))).ToArray();
    }

    public byte[] Unprotect(byte[] stored)
    {
        if (stored.Length < Mark.Length || !stored.Take(Mark.Length).SequenceEqual(Mark))
            throw new System.Security.Cryptography.CryptographicException("not ours");
        return stored.Skip(Mark.Length).Select(b => (byte)(b ^ 0x5A)).ToArray();
    }
}

public class StoredFileTests
{
    private sealed record Prefs(bool History = true, string Name = "");

    private static Prefs LoadPrefs(string path, IFileProtector protector) =>
        StoredFile.LoadSettings(path, protector, () => new Prefs(), () => new Prefs(History: false));

    [Fact]
    public void ADamagedSettingsFileKeepsHistoryOffOnEveryLaterLaunch()
    {
        using var dir = new TempDir();
        var path = Path.Combine(dir.Path, "settings.json");
        var protector = new FakeProtector();
        File.WriteAllText(path, "{ broken");

        Assert.False(LoadPrefs(path, protector).History); // first launch: set aside
        Assert.True(File.Exists(path + ".bad"));
        Assert.False(File.Exists(path));
        Assert.False(LoadPrefs(path, protector).History); // next launch: no file, but history still off
        Assert.False(LoadPrefs(path, protector).History);
    }

    [Fact]
    public void SavingSettingsAgainEndsTheHistoryOffRule()
    {
        using var dir = new TempDir();
        var path = Path.Combine(dir.Path, "settings.json");
        var protector = new FakeProtector();
        File.WriteAllText(path, "{ broken");
        LoadPrefs(path, protector);

        StoredFile.Write(path, System.Text.Json.JsonSerializer.Serialize(new Prefs(true, "saved")), protector);
        Assert.Equal(new Prefs(true, "saved"), LoadPrefs(path, protector));
    }

    [Fact]
    public void NoSettingsFileAndNothingSetAsideGivesTheDefaults()
    {
        using var dir = new TempDir();
        Assert.True(LoadPrefs(Path.Combine(dir.Path, "settings.json"), new FakeProtector()).History);
    }

    [Fact]
    public void MissingFileGivesTheMissingValueAndSetsNothingAside()
    {
        using var dir = new TempDir();
        var path = Path.Combine(dir.Path, "settings.json");
        var got = StoredFile.LoadJson(path, new FakeProtector(), () => new Prefs(Name: "missing"), () => new Prefs(false, "damaged"));
        Assert.Equal("missing", got.Name);
        Assert.False(File.Exists(path + ".bad"));
    }

    [Fact]
    public void WrittenFileReadsBackAndIsNotPlainText()
    {
        using var dir = new TempDir();
        var path = Path.Combine(dir.Path, "settings.json");
        var protector = new FakeProtector();
        StoredFile.Write(path, System.Text.Json.JsonSerializer.Serialize(new Prefs(false, "mine")), protector);
        Assert.DoesNotContain("mine", File.ReadAllText(path));
        Assert.Equal(new Prefs(false, "mine"), StoredFile.LoadJson(path, protector, () => new Prefs(), () => new Prefs()));
        Assert.False(File.Exists(path + ".tmp"));
    }

    [Theory]
    [InlineData("{\"History\":false}")]   // plain JSON: never written by the app, so refused, not read
    [InlineData("garbage")]
    public void FileThatCannotBeDecryptedIsSetAsideAndGivesTheDamagedValue(string content)
    {
        using var dir = new TempDir();
        var path = Path.Combine(dir.Path, "settings.json");
        File.WriteAllText(path, content);
        var got = StoredFile.LoadJson(path, new FakeProtector(), () => new Prefs(Name: "missing"), () => new Prefs(false, "damaged"));
        Assert.Equal("damaged", got.Name);
        Assert.False(File.Exists(path));
        Assert.Equal(content, File.ReadAllText(path + ".bad"));
    }

    [Theory]
    [InlineData("{ broken")]
    [InlineData("null")]
    public void DecryptedButNotJsonIsSetAsideToo(string json)
    {
        using var dir = new TempDir();
        var path = Path.Combine(dir.Path, "settings.json");
        var protector = new FakeProtector();
        StoredFile.Write(path, json, protector);
        Assert.Equal("damaged", StoredFile.LoadJson(path, protector, () => new Prefs(), () => new Prefs(false, "damaged")).Name);
        Assert.True(File.Exists(path + ".bad"));
    }

    [Fact]
    public void TheNewTextGoesToATemporaryFileFirst()
    {
        using var dir = new TempDir();
        var path = Path.Combine(dir.Path, "settings.json");
        var protector = new FakeProtector();
        StoredFile.Write(path, "{\"Name\":\"old\"}", protector);
        Directory.CreateDirectory(path + ".tmp");   // the temporary file cannot be written
        Assert.ThrowsAny<Exception>(() => StoredFile.Write(path, "{\"Name\":\"new\"}", protector));   // IO or access error
        Assert.Equal("old", StoredFile.LoadJson(path, protector, () => new Prefs(), () => new Prefs()).Name);
    }

    [Fact]
    public void AFailedWriteLeavesTheOldFileWhole()
    {
        using var dir = new TempDir();
        var path = Path.Combine(dir.Path, "settings.json");
        var protector = new FakeProtector();
        StoredFile.Write(path, "{\"Name\":\"old\"}", protector);
        protector.FailNextProtect = true;
        Assert.Throws<IOException>(() => StoredFile.Write(path, "{\"Name\":\"new\"}", protector));
        Assert.Equal("old", StoredFile.LoadJson(path, protector, () => new Prefs(), () => new Prefs()).Name);
    }
}

public class ProtectedHistoryStoreTests
{
    private static readonly DateTimeOffset Day0 = new(2026, 12, 4, 9, 0, 0, TimeSpan.Zero);

    [Fact]
    public void HistoryIsStoredThroughTheProtector()
    {
        using var dir = new TempDir();
        var protector = new FakeProtector();
        new HistoryStore(dir.Path, protector, () => Day0).Add("secret text", "Secret text.", "Proofread");
        Assert.DoesNotContain("secret", File.ReadAllText(Path.Combine(dir.Path, "history.json")));
        Assert.Equal("secret text", new HistoryStore(dir.Path, protector, () => Day0).Entries.Single().Original);
    }

    [Fact]
    public void AnUnreadableHistoryFileIsSetAsideNotOverwritten()
    {
        using var dir = new TempDir();
        var path = Path.Combine(dir.Path, "history.json");
        File.WriteAllText(path, "written by another Windows user");
        var store = new HistoryStore(dir.Path, new FakeProtector(), () => Day0);
        Assert.Empty(store.Entries);
        store.Add("a", "A", "c");
        Assert.Equal("written by another Windows user", File.ReadAllText(path + ".bad"));
    }

    [Fact]
    public void OldEntriesDisappearWhileTheAppKeepsRunning()
    {
        using var dir = new TempDir();
        var now = Day0;
        var store = new HistoryStore(dir.Path, FileProtector.None, () => now);
        store.Add("a", "A", "c");
        now = Day0.AddDays(31);                // no restart, no new fix
        Assert.Empty(store.Entries);
        Assert.Empty(store.Search(""));
        Assert.Empty(store.Search("a"));
    }
}
