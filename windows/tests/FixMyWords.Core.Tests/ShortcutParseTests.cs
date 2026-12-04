using Xunit;

namespace FixMyWords.Core.Tests;

public class ShortcutParseTests
{
    private const ShortcutModifiers C = ShortcutModifiers.Control;
    private const ShortcutModifiers S = ShortcutModifiers.Shift;
    private const ShortcutModifiers A = ShortcutModifiers.Alt;
    private const ShortcutModifiers W = ShortcutModifiers.Windows;
    private const ShortcutModifiers N = ShortcutModifiers.None;

    private static Shortcut Parse(string label)
    {
        Assert.True(Shortcut.TryParse(label, out var s), label);
        return s!;
    }

    // ---- SafeShortcuts.Check ----

    [Theory]
    [InlineData(N, "K", ShortcutRefusal.NoCtrlOrAlt)]
    [InlineData(S, "K", ShortcutRefusal.NoCtrlOrAlt)]
    [InlineData(W, "K", ShortcutRefusal.NoCtrlOrAlt)]                     // Windows alone has no Ctrl or Alt: first rule wins
    [InlineData(W | C, "K", ShortcutRefusal.WindowsKey)]
    [InlineData(W | S, "S", ShortcutRefusal.NoCtrlOrAlt)]                // Shift+Win has no Ctrl or Alt: first rule wins
    [InlineData(C | A, "K", ShortcutRefusal.CtrlAlt)]
    [InlineData(C | A | S, "E", ShortcutRefusal.CtrlAlt)]
    [InlineData(C | S, "W", ShortcutRefusal.Denied)]
    [InlineData(C | S, "Tab", ShortcutRefusal.KeyNotAllowed)]
    [InlineData(A | S, "Enter", ShortcutRefusal.KeyNotAllowed)]
    [InlineData(C | S, "K", ShortcutRefusal.None)]
    [InlineData(A | S, "D1", ShortcutRefusal.None)]
    [InlineData(C, "K", ShortcutRefusal.NeedsShift)]
    [InlineData(A, "D1", ShortcutRefusal.NeedsShift)]
    [InlineData(C, "Space", ShortcutRefusal.NeedsShift)]
    [InlineData(C, "F7", ShortcutRefusal.None)]                          // F keys are fine with Ctrl alone
    [InlineData(A, "F9", ShortcutRefusal.None)]
    [InlineData(A, "F24", ShortcutRefusal.None)]
    [InlineData(A, "F4", ShortcutRefusal.Denied)]                        // closes the window
    [InlineData(C, "F4", ShortcutRefusal.Denied)]                        // closes the tab
    public void CheckNamesTheRuleThatFails(ShortcutModifiers modifiers, string key, ShortcutRefusal expected) =>
        Assert.Equal(expected, SafeShortcuts.Check(new Shortcut(modifiers, key)));

    [Fact]
    public void CheckHasAnExampleForEveryRefusal()
    {
        var seen = new[]
        {
            SafeShortcuts.Check(new Shortcut(N, "K")),
            SafeShortcuts.Check(new Shortcut(W | C, "K")),
            SafeShortcuts.Check(new Shortcut(C | A, "K")),
            SafeShortcuts.Check(new Shortcut(C | S, "W")),
            SafeShortcuts.Check(new Shortcut(C | S, "Tab")),
            SafeShortcuts.Check(new Shortcut(C, "K")),
            SafeShortcuts.Check(new Shortcut(C | S, "K")),
        };
        Assert.Equal(Enum.GetValues<ShortcutRefusal>().OrderBy(v => v), seen.OrderBy(v => v));
    }

    [Theory]
    [InlineData(W | C | A, "Tab", ShortcutRefusal.WindowsKey)]            // breaks Windows, Ctrl+Alt and the key rule
    [InlineData(C | A, "Tab", ShortcutRefusal.CtrlAlt)]                   // breaks Ctrl+Alt and the key rule
    [InlineData(N, "Tab", ShortcutRefusal.NoCtrlOrAlt)]                   // breaks the modifier rule and the key rule
    [InlineData(W | S, "Tab", ShortcutRefusal.NoCtrlOrAlt)]               // breaks the modifier rule, Windows and the key rule
    [InlineData(W | C | A | S, "W", ShortcutRefusal.WindowsKey)]          // Windows, Ctrl+Alt (and not exactly Ctrl+Shift)
    [InlineData(C, "Tab", ShortcutRefusal.KeyNotAllowed)]                 // breaks the key rule and needs Shift: key rule is first
    [InlineData(A, "Enter", ShortcutRefusal.KeyNotAllowed)]
    [InlineData(W | C, "K", ShortcutRefusal.WindowsKey)]                  // Windows and needs Shift
    public void CheckReturnsTheFirstRuleInEnumOrder(ShortcutModifiers modifiers, string key, ShortcutRefusal expected) =>
        Assert.Equal(expected, SafeShortcuts.Check(new Shortcut(modifiers, key)));

    [Fact]
    public void EveryOfferedShortcutChecksAsNone() =>
        Assert.All(SafeShortcuts.All, s => Assert.Equal(ShortcutRefusal.None, SafeShortcuts.Check(s)));

    [Fact]
    public void AltGrIsRefused() =>
        Assert.Equal(ShortcutRefusal.CtrlAlt, SafeShortcuts.Check(new Shortcut(C | A, "E")));

    [Theory]
    [InlineData("K")]
    [InlineData("D7")]
    [InlineData("F13")]
    [InlineData("F24")]
    [InlineData("Space")]
    [InlineData("OemMinus")]
    [InlineData("Oemplus")]
    [InlineData("Oemcomma")]
    [InlineData("OemPeriod")]
    [InlineData("OemQuestion")]
    [InlineData("Oemtilde")]
    [InlineData("OemOpenBrackets")]
    [InlineData("OemCloseBrackets")]
    [InlineData("OemPipe")]
    [InlineData("OemSemicolon")]
    [InlineData("OemQuotes")]
    [InlineData("NumPad5")]
    [InlineData("Insert")]
    [InlineData("Home")]
    [InlineData("End")]
    [InlineData("PageUp")]
    [InlineData("PageDown")]
    [InlineData("Up")]
    [InlineData("Down")]
    [InlineData("Left")]
    [InlineData("Right")]
    public void AllowedKeysAreAcceptedWithCtrlShift(string key) =>
        Assert.Equal(ShortcutRefusal.None, SafeShortcuts.Check(new Shortcut(C | S, key)));

    [Fact]
    public void EveryLetterDigitFunctionAndNumPadKeyIsAllowed()
    {
        var keys = Enumerable.Range('A', 26).Select(c => ((char)c).ToString())
            .Concat(Enumerable.Range(0, 10).Select(i => $"D{i}"))
            .Concat(Enumerable.Range(1, 24).Select(i => $"F{i}"))
            .Concat(Enumerable.Range(0, 10).Select(i => $"NumPad{i}"))
            .Where(k => k != "W");                                        // Ctrl+Shift+W is on the denied list
        Assert.All(keys, k => Assert.Equal(ShortcutRefusal.None, SafeShortcuts.Check(new Shortcut(C | S, k))));
    }

    [Theory]
    [InlineData("Tab")]
    [InlineData("Enter")]
    [InlineData("Escape")]
    [InlineData("Back")]
    [InlineData("Delete")]
    [InlineData("PrintScreen")]
    [InlineData("CapsLock")]
    [InlineData("LWin")]
    [InlineData("Apps")]
    [InlineData("ShiftKey")]
    [InlineData("ControlKey")]
    [InlineData("Menu")]
    public void DisallowedKeysAreRefusedAsKeyNotAllowed(string key) =>
        Assert.Equal(ShortcutRefusal.KeyNotAllowed, SafeShortcuts.Check(new Shortcut(C | S, key)));

    [Theory]
    [InlineData(N, "K")]
    [InlineData(S, "K")]
    [InlineData(W, "K")]
    [InlineData(C | A, "K")]
    [InlineData(C | S, "W")]
    [InlineData(C | S, "Tab")]
    [InlineData(C | S, "K")]
    [InlineData(C, "K")]
    [InlineData(A, "F4")]
    [InlineData(A, "F13")]
    public void IsSafeAgreesWithCheck(ShortcutModifiers modifiers, string key)
    {
        var s = new Shortcut(modifiers, key);
        Assert.Equal(SafeShortcuts.Check(s) == ShortcutRefusal.None, SafeShortcuts.IsSafe(s));
    }

    // ---- Shortcut.TryParse ----

    [Fact]
    public void EveryOfferedShortcutRoundTrips() =>
        Assert.All(SafeShortcuts.All, s => Assert.Equal(s, Parse(s.Label)));

    [Theory]
    [InlineData("ctrl+shift+k")]
    [InlineData("CTRL+SHIFT+K")]
    [InlineData("ctrl + shift + k")]
    [InlineData("  Ctrl+Shift+K  ")]
    public void ParsingIgnoresCaseAndSpacing(string text) =>
        Assert.Equal("Ctrl+Shift+K", Parse(text).Label);

    [Fact]
    public void ParsingIgnoresModifierOrder()
    {
        var a = Parse("Shift+Ctrl+K");
        Assert.Equal(Parse("Ctrl+Shift+K"), a);
        Assert.Equal("Ctrl+Shift+K", a.Label);
        Assert.Equal(Parse("Alt+Ctrl+Shift+K"), Parse("Shift+Alt+Ctrl+K"));
    }

    [Fact]
    public void ADigitIsReadAsTheDigitKey()
    {
        var s = Parse("Alt+Shift+1");
        Assert.Equal("D1", s.Key);
        Assert.Equal("Alt+Shift+1", s.Label);
    }

    [Theory]
    [InlineData("Ctrl+F6", "F6")]
    [InlineData("Ctrl+f6", "F6")]
    [InlineData("Ctrl+space", "Space")]
    [InlineData("Ctrl+k", "K")]
    [InlineData("Ctrl+Oemcomma", "Oemcomma")]
    [InlineData("Ctrl+NumPad5", "NumPad5")]
    public void KeyNamesAreCaseInsensitive(string text, string key) =>
        Assert.Equal(key, Parse(text).Key);

    [Theory]
    [InlineData("ctrl+shift+pageup", "PageUp")]
    [InlineData("ctrl+shift+PAGEDOWN", "PageDown")]
    [InlineData("ctrl+shift+numpad5", "NumPad5")]
    [InlineData("ctrl+shift+oemopenbrackets", "OemOpenBrackets")]
    [InlineData("ctrl+shift+printscreen", "PrintScreen")]
    [InlineData("ctrl+shift+capslock", "CapsLock")]
    public void MultiWordKeyNamesGetTheirSpellingBack(string text, string key) =>
        Assert.Equal(key, Parse(text).Key);

    [Theory]
    [InlineData("Ctrl+Shift+K")]
    [InlineData("Alt+F6")]
    [InlineData("Ctrl+Alt+Shift+Space")]
    [InlineData("Shift+K")]
    [InlineData("Ctrl+Shift+W")]
    [InlineData("Ctrl+Tab")]
    public void ParsedLabelsWriteBackUnchanged(string label) =>
        Assert.Equal(label, Parse(label).Label);

    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData("   ")]
    [InlineData("Ctrl+")]
    [InlineData("Ctrl+Shift")]
    [InlineData("K+")]
    [InlineData("Hyper+K")]
    [InlineData("Ctrl+Ctrl+K")]
    [InlineData("Ctrl+Shift+Shift+K")]
    public void ParsingFailsForTextThatIsNotAShortcut(string? text)
    {
        Assert.False(Shortcut.TryParse(text, out var s));
        Assert.Null(s);
    }

    [Fact]
    public void EveryNonFunctionKeyNeedsShiftWithCtrlAloneOrAltAlone()
    {
        var keys = new[] { "K", "D1", "Space", "OemMinus", "NumPad5", "Up", "Home" };
        Assert.All(keys, k =>
        {
            Assert.Equal(ShortcutRefusal.NeedsShift, SafeShortcuts.Check(new Shortcut(C, k)));
            Assert.Equal(ShortcutRefusal.NeedsShift, SafeShortcuts.Check(new Shortcut(A, k)));
            Assert.Equal(ShortcutRefusal.None, SafeShortcuts.Check(new Shortcut(C | S, k)));
            Assert.Equal(ShortcutRefusal.None, SafeShortcuts.Check(new Shortcut(A | S, k)));
        });
    }

    [Fact]
    public void EveryFunctionKeyIsAllowedWithCtrlAloneAndAltAloneExceptF4()
    {
        var keys = Enumerable.Range(1, 24).Where(i => i != 4).Select(i => $"F{i}");
        Assert.All(keys, k =>
        {
            Assert.Equal(ShortcutRefusal.None, SafeShortcuts.Check(new Shortcut(C, k)));
            Assert.Equal(ShortcutRefusal.None, SafeShortcuts.Check(new Shortcut(A, k)));
        });
    }

    [Fact]
    public void ParsingDoesNotCheckSafety()
    {
        var s = Parse("Shift+K");
        Assert.Equal(new Shortcut(S, "K"), s);
        Assert.Equal(ShortcutRefusal.NoCtrlOrAlt, SafeShortcuts.Check(s));
    }
}



