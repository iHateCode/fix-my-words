using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>
/// Records a shortcut: click the box (or tab into it) and press the keys. A box with a drop-down of the suggested
/// shortcuts, and a line under it that says why a combination was refused. While the box has the focus the app's own
/// global hotkeys are switched off (<see cref="RecordingChanged"/>), or pressing one would run it instead of recording it.
/// </summary>
public sealed class ShortcutBox : Panel
{
    /// <summary>True while a box has the focus, false when it lets go. TrayApp (un)registers its global hotkeys.</summary>
    public static event Action<bool>? RecordingChanged;

    private readonly Recorder _box = new() { Left = 0, Top = 0, Width = 200 };
    private readonly Button _suggest = new() { Left = 206, Top = 0, Width = 110, Height = 23, Text = Strings.Suggestions };
    private readonly Label _message = new() { Left = 0, Top = 27, Width = 365, Height = 32, AccessibleRole = AccessibleRole.StaticText };
    private readonly ContextMenuStrip _menu = new();
    private string? _committed;
    private string? _saved; // what SetValue was given: Backspace on a box that cannot be empty puts this back

    /// <summary>The shortcut shown, as a label, or null for none.</summary>
    public string? Value => _committed;

    /// <summary>Whether Backspace or Delete may leave the box empty. When not, they put back the saved shortcut.</summary>
    [System.ComponentModel.DesignerSerializationVisibility(System.ComponentModel.DesignerSerializationVisibility.Hidden)] public bool AllowEmpty { get; init; }

    /// <summary>Labels used by something else, and the message shown when one is picked.</summary>
    [System.ComponentModel.DesignerSerializationVisibility(System.ComponentModel.DesignerSerializationVisibility.Hidden)] public IReadOnlySet<string> Taken { get; set; } = new HashSet<string>();
    [System.ComponentModel.DesignerSerializationVisibility(System.ComponentModel.DesignerSerializationVisibility.Hidden)] public string TakenMessage { get; init; } = Strings.ShortcutUsed;

    public ShortcutBox(string accessibleName, string? initialLabel)
    {
        Width = 365;
        Height = 60;
        _box.Named(accessibleName, Strings.ShortcutPressKeys);
        _suggest.Named(Strings.Suggestions + ": " + accessibleName);
        _box.PlaceholderText = Strings.ShortcutRecorderHint;
        _box.TabIndex = 0; // tab order inside this panel; the panel itself is ordered by the form
        _suggest.TabIndex = 1;
        SetValue(initialLabel);

        foreach (var s in Core.SafeShortcuts.All)
        {
            var label = s.Label;
            _menu.Items.Add(label, null, (_, _) => Commit(s));
        }
        _suggest.Click += (_, _) => _menu.Show(_suggest, new Point(0, _suggest.Height));

        _box.Pressed += OnPressed;
        _box.GotFocus += (_, _) => RecordingChanged?.Invoke(true);
        _box.LostFocus += (_, _) => RecordingChanged?.Invoke(false);
        Controls.AddRange(new Control[] { _box, _suggest, _message });
    }

    /// <summary>Shows a saved label. One that is not safe is not shown.</summary>
    public void SetValue(string? label)
    {
        _committed = label is not null && Core.Shortcut.TryParse(label, out var s) && Core.SafeShortcuts.IsSafe(s!) ? s!.Label : null;
        _saved = _committed;
        _box.Text = _committed ?? "";
        _message.Text = "";
    }

    private void OnPressed(Keys keyData)
    {
        var key = keyData & Keys.KeyCode;
        var plain = (keyData & Keys.Modifiers) == 0;
        if (plain && key == Keys.Escape) { Reset(); SelectNextControlOut(); return; }
        if (plain && (key == Keys.Back || key == Keys.Delete))
        {
            if (AllowEmpty) { _committed = null; _box.Text = ""; _message.Text = ""; }
            else { _committed = _saved; Reset(); }
            return;
        }

        var modifiers = Core.ShortcutModifiers.None;
        if (keyData.HasFlag(Keys.Control)) modifiers |= Core.ShortcutModifiers.Control;
        if (keyData.HasFlag(Keys.Alt)) modifiers |= Core.ShortcutModifiers.Alt;
        if (keyData.HasFlag(Keys.Shift)) modifiers |= Core.ShortcutModifiers.Shift;
        if (WindowsKeyDown()) modifiers |= Core.ShortcutModifiers.Windows;
        Commit(new Core.Shortcut(modifiers, KeyName(key)));
    }

    // Some Keys values have two names and ToString picks one the spec does not use.
    private static string KeyName(Keys key) => key switch
    {
        Keys.PageDown => "PageDown",
        Keys.OemQuestion => "OemQuestion",
        Keys.OemOpenBrackets => "OemOpenBrackets",
        Keys.OemCloseBrackets => "OemCloseBrackets",
        _ => key.ToString(),
    };

    // The Windows key does not reach ProcessCmdKey, so ask the keyboard state.
    private static bool WindowsKeyDown() =>
        (NativeMethods.GetAsyncKeyState((int)Keys.LWin) & 0x8000) != 0 || (NativeMethods.GetAsyncKeyState((int)Keys.RWin) & 0x8000) != 0;

    private void Commit(Core.Shortcut s)
    {
        var refusal = Core.SafeShortcuts.Check(s);
        if (refusal != Core.ShortcutRefusal.None) { Say(Strings.ShortcutRefusalText(refusal, s)); return; }
        if (s.Label != _committed && Taken.Contains(s.Label)) { Say(TakenMessage); return; }
        _committed = s.Label;
        _box.Text = s.Label;
        _message.Text = "";
    }

    private void Reset()
    {
        _box.Text = _committed ?? "";
        _message.Text = "";
    }

    private void Say(string text)
    {
        _message.Text = text;
        A11y.Announce(_message, text);
    }

    private void SelectNextControlOut() => FindForm()?.SelectNextControl(_box, true, true, true, true);

    protected override void Dispose(bool disposing)
    {
        if (disposing) _menu.Dispose();
        base.Dispose(disposing);
    }

    /// <summary>A read-only box that hands every key combination to <see cref="Pressed"/> instead of using it.</summary>
    private sealed class Recorder : TextBox
    {
        public event Action<Keys>? Pressed;

        public Recorder()
        {
            ReadOnly = true;
            ShortcutsEnabled = false;
            BackColor = SystemColors.Window; // a read-only box is grey otherwise, which looks disabled
        }

        protected override bool ProcessCmdKey(ref Message msg, Keys keyData)
        {
            var key = keyData & Keys.KeyCode;
            var plain = (keyData & Keys.Modifiers) == 0;
            // Moving on and pressing the default button stay as they are.
            if (plain && (key == Keys.Tab || key == Keys.Enter)) return base.ProcessCmdKey(ref msg, keyData);
            if (keyData == (Keys.Shift | Keys.Tab)) return base.ProcessCmdKey(ref msg, keyData);
            // A modifier on its own is the start of a combination, not an attempt.
            if (key is Keys.ControlKey or Keys.ShiftKey or Keys.Menu or Keys.LWin or Keys.RWin) return true;
            Pressed?.Invoke(keyData);
            return true;
        }
    }
}
