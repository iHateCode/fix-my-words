namespace FixMyWords.Core;

[Flags]
public enum ShortcutModifiers { None = 0, Control = 1, Shift = 2, Alt = 4, Windows = 8 }

/// Why a shortcut was refused, in the order the rules are checked.
public enum ShortcutRefusal { None, NoCtrlOrAlt, WindowsKey, CtrlAlt, Denied, KeyNotAllowed, NeedsShift }

/// A global shortcut. `Key` is the name of a System.Windows.Forms.Keys value (for example "Space", "F6", "D1"),
/// so this file needs no Windows library and can be tested anywhere.
public sealed record Shortcut(ShortcutModifiers Modifiers, string Key)
{
    public string Label =>
        (Modifiers.HasFlag(ShortcutModifiers.Control) ? "Ctrl+" : "") +
        (Modifiers.HasFlag(ShortcutModifiers.Alt) ? "Alt+" : "") +
        (Modifiers.HasFlag(ShortcutModifiers.Shift) ? "Shift+" : "") +
        (Key.Length == 2 && Key[0] == 'D' && char.IsDigit(Key[1]) ? Key[1..] : Key);

    // Key names a label can carry. Matching ignores case and gives back this spelling, so TryParse needs no Windows library.
    private static readonly Dictionary<string, string> KeyNames = BuildKeyNames();

    private static Dictionary<string, string> BuildKeyNames()
    {
        var names = new List<string>
        {
            "Tab", "Enter", "Escape", "Back", "Delete", "PrintScreen", "CapsLock", "NumLock", "Scroll",
            "ControlKey", "ShiftKey", "Menu", "LWin", "RWin", "Apps",
        };
        names.AddRange(SafeShortcuts.AllowedKeys);
        return names.ToDictionary(n => n, n => n, StringComparer.OrdinalIgnoreCase);
    }

    /// Reads what <see cref="Label"/> writes: modifier words Ctrl, Alt, Shift (any case or order, joined by +), then the key.
    /// A single digit means D0..D9. Does not check that the shortcut is safe.
    public static bool TryParse(string? label, out Shortcut? shortcut)
    {
        shortcut = null;
        if (string.IsNullOrWhiteSpace(label)) return false;
        var parts = label.Split('+').Select(p => p.Trim()).ToArray();
        if (parts.Any(p => p.Length == 0)) return false;
        var modifiers = ShortcutModifiers.None;
        foreach (var word in parts[..^1])
        {
            var m = word.ToLowerInvariant() switch
            {
                "ctrl" => ShortcutModifiers.Control,
                "alt" => ShortcutModifiers.Alt,
                "shift" => ShortcutModifiers.Shift,
                _ => ShortcutModifiers.None,
            };
            if (m == ShortcutModifiers.None || modifiers.HasFlag(m)) return false;
            modifiers |= m;
        }
        var key = parts[^1];
        if (key.Equals("ctrl", StringComparison.OrdinalIgnoreCase) || key.Equals("alt", StringComparison.OrdinalIgnoreCase)
            || key.Equals("shift", StringComparison.OrdinalIgnoreCase)) return false;
        if (key.Length == 1 && char.IsAsciiDigit(key[0])) key = "D" + key;
        else if (key.Length == 1 && char.IsAsciiLetter(key[0])) key = key.ToUpperInvariant();
        else if (KeyNames.TryGetValue(key, out var known)) key = known;
        else key = char.ToUpperInvariant(key[0]) + key[1..];
        shortcut = new Shortcut(modifiers, key);
        return true;
    }
}

/// The shortcuts the Windows app offers, and the rules that make them safe to offer.
public static class SafeShortcuts
{
    // Ctrl+Shift+W closes the whole window in Chrome and Edge; Alt+F4 and Ctrl+F4 close a window or a tab.
    private static readonly Shortcut[] Denied =
    {
        new(ShortcutModifiers.Control | ShortcutModifiers.Shift, "W"),
        new(ShortcutModifiers.Alt, "F4"),
        new(ShortcutModifiers.Control, "F4"),
    };

    /// The key names a shortcut may use (names of System.Windows.Forms.Keys values).
    internal static readonly IReadOnlySet<string> AllowedKeys = BuildAllowedKeys();

    private static HashSet<string> BuildAllowedKeys()
    {
        var keys = new HashSet<string>
        {
            "Space", "OemMinus", "Oemplus", "Oemcomma", "OemPeriod", "OemQuestion", "Oemtilde",
            "OemOpenBrackets", "OemCloseBrackets", "OemPipe", "OemSemicolon", "OemQuotes",
            "Insert", "Home", "End", "PageUp", "PageDown", "Up", "Down", "Left", "Right",
        };
        for (var c = 'A'; c <= 'Z'; c++) keys.Add(c.ToString());
        for (var i = 0; i <= 9; i++) { keys.Add("D" + i); keys.Add("NumPad" + i); }
        for (var i = 1; i <= 24; i++) keys.Add("F" + i);
        return keys;
    }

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

    /// One of the suggested shortcuts, by its label.
    public static Shortcut? Find(string? label) => All.FirstOrDefault(s => s.Label == label);

    /// The first rule the shortcut breaks, or None. Safe means: Ctrl or Alt is held; no Windows key (reserved);
    /// not Ctrl+Alt (AltGr on many keyboards); not on the denied list; the key is an ordinary one; and Ctrl or Alt comes with Shift unless the key is F1..F24.
    public static ShortcutRefusal Check(Shortcut s)
    {
        if (!s.Modifiers.HasFlag(ShortcutModifiers.Control) && !s.Modifiers.HasFlag(ShortcutModifiers.Alt)) return ShortcutRefusal.NoCtrlOrAlt;
        if (s.Modifiers.HasFlag(ShortcutModifiers.Windows)) return ShortcutRefusal.WindowsKey;
        if (s.Modifiers.HasFlag(ShortcutModifiers.Control) && s.Modifiers.HasFlag(ShortcutModifiers.Alt)) return ShortcutRefusal.CtrlAlt;
        if (Denied.Contains(s)) return ShortcutRefusal.Denied;
        if (!AllowedKeys.Contains(s.Key)) return ShortcutRefusal.KeyNotAllowed;
        // Ctrl or Alt alone belongs to other apps (Ctrl+C), except with a function key.
        if (!s.Modifiers.HasFlag(ShortcutModifiers.Shift) && !IsFunctionKey(s.Key)) return ShortcutRefusal.NeedsShift;
        return ShortcutRefusal.None;
    }

    private static bool IsFunctionKey(string key) =>
        key.Length >= 2 && key[0] == 'F' && int.TryParse(key.AsSpan(1), out var n) && n is >= 1 and <= 24;

    public static bool IsSafe(Shortcut s) => Check(s) == ShortcutRefusal.None;

    /// Labels that more than one owner uses. `picker` opens the command list; `commands` maps a command id to its label.
    public static IReadOnlyList<string> Duplicates(string picker, IReadOnlyDictionary<string, string> commands) =>
        commands.Values.Append(picker).GroupBy(l => l).Where(g => g.Count() > 1).Select(g => g.Key).ToList();

    /// Labels already used by the picker and by every command except `exceptCommandId`.
    public static IReadOnlySet<string> Taken(string picker, IReadOnlyDictionary<string, string> commands, string? exceptCommandId = null) =>
        commands.Where(kv => kv.Key != exceptCommandId).Select(kv => kv.Value).Append(picker).ToHashSet();
}
