using System.ComponentModel;

namespace FixMyWords.Windows;

/// <summary>Hidden window that owns the global hotkeys. Uses RegisterHotKey, no keyboard hook.</summary>
public sealed class HotkeyWindow : NativeWindow, IDisposable
{
    private readonly HashSet<int> _registered = new();

    /// <summary>Raised with the id the hotkey was registered under.</summary>
    public event Action<int>? Pressed;

    public HotkeyWindow() => CreateHandle(new CreateParams());

    /// <summary>Returns null on success, or a message for the user.</summary>
    public string? Register(int id, Keys modifiers, Keys key)
    {
        uint mods = NativeMethods.MOD_NOREPEAT;
        if (modifiers.HasFlag(Keys.Control)) mods |= NativeMethods.MOD_CONTROL;
        if (modifiers.HasFlag(Keys.Shift)) mods |= NativeMethods.MOD_SHIFT;
        if (modifiers.HasFlag(Keys.Alt)) mods |= NativeMethods.MOD_ALT;

        if (NativeMethods.RegisterHotKey(Handle, id, mods, (uint)key))
        {
            _registered.Add(id);
            return null;
        }
        var error = new Win32Exception().NativeErrorCode;
        return error == NativeMethods.ERROR_HOTKEY_ALREADY_REGISTERED
            ? "That shortcut is in use by another app. Pick a different one in Settings."
            : "Could not register the shortcut (error " + error + ").";
    }

    public void UnregisterAll()
    {
        foreach (var id in _registered) NativeMethods.UnregisterHotKey(Handle, id);
        _registered.Clear();
    }

    protected override void WndProc(ref Message m)
    {
        if (m.Msg == NativeMethods.WM_HOTKEY && _registered.Contains(m.WParam.ToInt32())) Pressed?.Invoke(m.WParam.ToInt32());
        else base.WndProc(ref m);
    }

    public void Dispose()
    {
        UnregisterAll();
        if (Handle != IntPtr.Zero) DestroyHandle();
    }
}
