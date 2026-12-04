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

    [Theory]
    [InlineData("{\"version\":2,\"commands\":[{\"name\":\"a\",\"instruction\":\"b\"}]}", CommandImportErrorKind.UnsupportedVersion)]
    [InlineData("{\"version\":1,\"commands\":[]}", CommandImportErrorKind.Empty)]
    [InlineData("not json", CommandImportErrorKind.NotACommandFile)]
    public void BadFilesAreRefused(string json, CommandImportErrorKind kind) =>
        Assert.Equal(kind, Assert.Throws<CommandImportException>(() => CommandStore.Read(json)).Kind);

    [Fact]
    public void LongInstructionIsRefused()
    {
        var json = CommandStore.Serialize(new[] { new Command { Name = "Big", Instruction = new string('x', 4_001) } });
        var ex = Assert.Throws<CommandImportException>(() => CommandStore.Read(json));
        Assert.Equal(CommandImportErrorKind.InvalidCommand, ex.Kind);
        Assert.Equal("Big", ex.Detail);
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
        var h = new HistoryStore(dir.Path, () => now);
        h.Add("a", "A", "Proofread");
        now = now.AddMinutes(1);
        h.Add("b", "B", "Rewrite");
        Assert.Equal(new[] { "b", "a" }, h.Entries.Select(e => e.Original));
        Assert.Equal(new[] { "b", "a" }, new HistoryStore(dir.Path, () => now).Entries.Select(e => e.Original));
    }

    [Fact]
    public void EntriesOlderThan30DaysAreRemoved()
    {
        using var dir = new TempDir();
        var now = Day0;
        var h = new HistoryStore(dir.Path, () => now);
        h.Add("old", "O", "c");
        now = Day0.AddDays(30).AddSeconds(-1);
        h.Add("mid", "M", "c");
        Assert.Equal(2, h.Entries.Count);                       // 30 days minus a second: both kept
        now = Day0.AddDays(30).AddSeconds(1);
        Assert.Single(new HistoryStore(dir.Path, () => now).Entries);   // pruned when the store opens
        h.Add("new", "N", "c");                                 // pruned when one is added
        Assert.Equal(new[] { "new", "mid" }, h.Entries.Select(e => e.Original));
    }

    [Fact]
    public void DisabledStoreAddsNothingButKeepsSavedEntries()
    {
        using var dir = new TempDir();
        var h = new HistoryStore(dir.Path, () => Day0);
        h.Add("a", "A", "c");
        h.IsEnabled = false;
        h.Add("b", "B", "c");
        Assert.Single(h.Entries);
    }

    [Fact]
    public void ClearAndSearch()
    {
        using var dir = new TempDir();
        var h = new HistoryStore(dir.Path, () => Day0);
        h.Add("Hello World", "hello there", "c");
        h.Add("Other", "stuff", "c");
        Assert.Single(h.Search("WORLD"));
        Assert.Single(h.Search("there"));
        Assert.Equal(2, h.Search("").Count);
        h.Clear();
        Assert.Empty(new HistoryStore(dir.Path, () => Day0).Entries);
    }

    [Fact]
    public void BrokenFileStartsEmpty()
    {
        using var dir = new TempDir();
        File.WriteAllText(Path.Combine(dir.Path, "history.json"), "###");
        Assert.Empty(new HistoryStore(dir.Path, () => Day0).Entries);
    }
}
