using Xunit;

namespace FixMyWords.Core.Tests;

public class SafeShortcutsTests
{
    [Fact]
    public void EveryOfferedShortcutIsSafeAndHasAUniqueLabel()
    {
        Assert.All(SafeShortcuts.All, s => Assert.True(SafeShortcuts.IsSafe(s), s.Label));
        Assert.Equal(SafeShortcuts.All.Count, SafeShortcuts.All.Select(s => s.Label).Distinct().Count());
    }

    [Fact]
    public void LabelsReadAsTheKeysPressed()
    {
        Assert.Equal("Ctrl+Shift+Space", new Shortcut(ShortcutModifiers.Control | ShortcutModifiers.Shift, "Space").Label);
        Assert.Equal("Alt+Shift+1", new Shortcut(ShortcutModifiers.Alt | ShortcutModifiers.Shift, "D1").Label);
        Assert.Equal("Ctrl+Shift+F8", SafeShortcuts.Find("Ctrl+Shift+F8")!.Label);
    }

    [Theory]
    [InlineData(ShortcutModifiers.None, "A")]                                           // no modifier
    [InlineData(ShortcutModifiers.Control | ShortcutModifiers.Alt, "Space")]            // AltGr on many keyboards
    [InlineData(ShortcutModifiers.Control | ShortcutModifiers.Alt | ShortcutModifiers.Shift, "Y")]
    [InlineData(ShortcutModifiers.Windows, "Space")]                                    // reserved
    [InlineData(ShortcutModifiers.Windows | ShortcutModifiers.Shift, "S")]
    [InlineData(ShortcutModifiers.Control | ShortcutModifiers.Shift, "W")]              // closes the Chrome window
    public void RefusesUnsafeShortcuts(ShortcutModifiers modifiers, string key) =>
        Assert.False(SafeShortcuts.IsSafe(new Shortcut(modifiers, key)));

    [Fact]
    public void FindReturnsNullForAnUnknownLabel()
    {
        Assert.Null(SafeShortcuts.Find("Ctrl+Alt+Delete"));
        Assert.Null(SafeShortcuts.Find(null));
    }

    [Fact]
    public void DuplicatesReportsALabelUsedTwice()
    {
        var commands = new Dictionary<string, string> { ["a"] = "Ctrl+Shift+Y", ["b"] = "Ctrl+Shift+F6" };
        Assert.Empty(SafeShortcuts.Duplicates("Ctrl+Shift+Space", commands));

        commands["c"] = "Ctrl+Shift+Y";                                   // two commands
        Assert.Equal(new[] { "Ctrl+Shift+Y" }, SafeShortcuts.Duplicates("Ctrl+Shift+Space", commands));

        Assert.Equal(new[] { "Ctrl+Shift+Y" }, SafeShortcuts.Duplicates("Ctrl+Shift+Y", new Dictionary<string, string> { ["a"] = "Ctrl+Shift+Y" })); // picker and a command
    }

    [Fact]
    public void TakenListsThePickerAndOtherCommandsOnly()
    {
        var commands = new Dictionary<string, string> { ["a"] = "Ctrl+Shift+Y", ["b"] = "Ctrl+Shift+F6" };
        var taken = SafeShortcuts.Taken("Ctrl+Shift+Space", commands, exceptCommandId: "a");
        Assert.Contains("Ctrl+Shift+Space", taken);
        Assert.Contains("Ctrl+Shift+F6", taken);
        Assert.DoesNotContain("Ctrl+Shift+Y", taken); // the command being edited may keep its own
    }
}
