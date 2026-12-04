using Core = FixMyWords.Core;

namespace FixMyWords.Windows;

/// <summary>Edit one command: name, instruction, apply instantly, optional hotkey.</summary>
public sealed class CommandEditForm : Form
{
    private readonly TextBox _name = new() { Left = 12, Top = 28, Width = 396 };
    private readonly TextBox _instruction = new()
    {
        Left = 12, Top = 76, Width = 396, Height = 110, Multiline = true, ScrollBars = ScrollBars.Vertical,
        MaxLength = Core.CommandStore.MaxInstructionLength,
    };
    private readonly CheckBox _instant = new() { Left = 12, Top = 194, Width = 396, Text = Strings.ApplyInstantly };
    private readonly ShortcutBox _hotkey;
    private readonly IReadOnlySet<string> _taken;
    private readonly Core.Command? _existing;

    public Core.Command Result { get; private set; } = new();

    /// <summary>The chosen shortcut label, or null for none.</summary>
    public string? HotkeyLabel { get; private set; }

    /// <param name="taken">Shortcuts already used by the picker or another command.</param>
    public CommandEditForm(Core.Command? existing, string? hotkeyLabel, IReadOnlySet<string> taken)
    {
        _existing = existing;
        _taken = taken;
        AutoScaleDimensions = new SizeF(96F, 96F); // scale with the DPI of the screen it opens on
        AutoScaleMode = AutoScaleMode.Dpi;
        Text = existing is null ? Strings.NewCommand : Strings.EditCommand;
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = MinimizeBox = false;
        StartPosition = FormStartPosition.CenterParent;
        ClientSize = new Size(420, 352);

        _hotkey = new ShortcutBox(Strings.LabelCommandShortcut, hotkeyLabel) { Left = 12, Top = 244, AllowEmpty = true, Taken = taken };
        _name.Text = existing?.Name ?? "";
        _instruction.Text = existing?.Instruction ?? "";
        _instant.Checked = existing?.ApplyInstantly ?? false;

        var ok = new Button { Text = Strings.Save, Left = 252, Top = 312, Width = 75 };
        var cancel = new Button { Text = Strings.Cancel, Left = 333, Top = 312, Width = 75, DialogResult = DialogResult.Cancel };
        ok.Click += (_, _) => Accept();
        AcceptButton = ok;
        CancelButton = cancel;

        _name.Named(Strings.LabelName);
        _instruction.Named(Strings.LabelInstruction);
        _instant.Named(Strings.ApplyInstantly);
        ok.Named(Strings.Save);
        cancel.Named(Strings.Cancel);
        A11y.Order(_name, _instruction, _instant, _hotkey.Stops[0], _hotkey.Stops[1], ok, cancel);

        Controls.AddRange(new Control[]
        {
            new Label { Left = 12, Top = 10, AutoSize = true, Text = Strings.LabelName }, _name,
            new Label { Left = 12, Top = 58, AutoSize = true, Text = Strings.LabelInstruction }, _instruction,
            _instant,
            new Label { Left = 12, Top = 226, AutoSize = true, Text = Strings.LabelCommandShortcut }, _hotkey,
            ok, cancel,
        });
    }

    private void Accept()
    {
        if (_instruction.Text.Trim().Length == 0) { MessageBox.Show(Strings.WriteInstruction, Strings.AppName); return; }
        var label = _hotkey.Value;
        if (label is not null && _taken.Contains(label))
        {
            MessageBox.Show(Strings.ShortcutUsed, Strings.AppName);
            return;
        }
        Result = (_existing ?? new Core.Command()) with
        {
            Name = _name.Text.Trim(),
            Instruction = _instruction.Text,
            ApplyInstantly = _instant.Checked,
        };
        HotkeyLabel = label;
        DialogResult = DialogResult.OK;
    }
}
