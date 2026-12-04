namespace FixMyWords.Core;

[Flags]
public enum ShortcutModifiers { None = 0, Control = 1, Shift = 2, Alt = 4, Windows = 8 }

/// A global shortcut. `Key` is the name of a System.Windows.Forms.Keys value (for example "Space", "F6", "D1"),
/// so this file needs no Windows library and can be tested anywhere.
public sealed record Shortcut(ShortcutModifiers Modifiers, string Key)
{
    public string Label =>
        (Modifiers.HasFlag(ShortcutModifiers.Control) ? "Ctrl+" : "") +
        (Modifiers.HasFlag(ShortcutModifiers.Alt) ? "Alt+" : "") +
        (Modifiers.HasFlag(ShortcutModifiers.Shift) ? "Shift+" : "") +
        (Key.Length == 2 && Key[0] == 'D' && char.IsDigit(Key[1]) ? Key[1..] : Key);
}

/// The shortcuts the Windows app offers, and the rules that make them safe to offer.
public static class SafeShortcuts
{
    // Ctrl+Shift+W closes the whole window in Chrome and Edge.
    private static readonly Shortcut[] Denied = { new(ShortcutModifiers.Control | ShortcutModifiers.Shift, "W") };

    public static IReadOnlyList<Shortcut> All { get; } = new[]
    {
        new Shortcut(ShortcutModifiers.Control | ShortcutModifiers.Shift, "Space"),
        new Shortcut(ShortcutModifiers.Control | ShortcutModifiers.Shift, "Y"),
        new Shortcut(ShortcutModifiers.Control | ShortcutModifiers.Shift, "F6"),
        new Shortcut(ShortcutModifiers.Control | ShortcutModifiers.Shift, "F7"),
        new Shortcut(ShortcutModifiers.Control | ShortcutModifiers.Shift, "F8"),
        new Shortcut(ShortcutModifiers.Control | ShortcutModifiers.Shift, "F9"),
        new Shortcut(ShortcutModifiers.Alt | ShortcutModifiers.Shift, "Space"),
        new Shortcut(ShortcutModifiers.Alt | ShortcutModifiers.Shift, "D1"),
        new Shortcut(ShortcutModifiers.Alt | ShortcutModifiers.Shift, "D2"),
        new Shortcut(ShortcutModifiers.Alt | ShortcutModifiers.Shift, "D3"),
        new Shortcut(ShortcutModifiers.Alt | ShortcutModifiers.Shift, "D4"),
        new Shortcut(ShortcutModifiers.Alt | ShortcutModifiers.Shift, "D5"),
    };

    public static Shortcut? Find(string? label) => All.FirstOrDefault(s => s.Label == label);

    /// Safe: has a modifier; no Windows key (reserved); not Ctrl+Alt (AltGr on many keyboards);
    /// not on the denied list.
    public static bool IsSafe(Shortcut s) =>
        s.Modifiers != ShortcutModifiers.None
        && !s.Modifiers.HasFlag(ShortcutModifiers.Windows)
        && !(s.Modifiers.HasFlag(ShortcutModifiers.Control) && s.Modifiers.HasFlag(ShortcutModifiers.Alt))
        && !Denied.Contains(s);

    /// Labels that more than one owner uses. `picker` opens the command list; `commands` maps a command id to its label.
    public static IReadOnlyList<string> Duplicates(string picker, IReadOnlyDictionary<string, string> commands) =>
        commands.Values.Append(picker).GroupBy(l => l).Where(g => g.Count() > 1).Select(g => g.Key).ToList();

    /// Labels already used by the picker and by every command except `exceptCommandId`.
    public static IReadOnlySet<string> Taken(string picker, IReadOnlyDictionary<string, string> commands, string? exceptCommandId = null) =>
        commands.Where(kv => kv.Key != exceptCommandId).Select(kv => kv.Value).Append(picker).ToHashSet();
}
