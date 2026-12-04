using System.ComponentModel;

namespace FixMyWords.Windows;

/// <summary>Hidden window that owns the global hotkey. Uses RegisterHotKey, no keyboard hook.</summary>
public sealed class HotkeyWindow : NativeWindow, IDisposable
{
    private const int HotkeyId = 0x4657; // "FW"
    private bool _registered;

    public event Action? Pressed;

    public HotkeyWindow() => CreateHandle(new CreateParams());

    /// <summary>Returns null on success, or a message for the user.</summary>
    public string? Register(Keys modifiers, Keys key)
    {
        Unregister();
        uint mods = NativeMethods.MOD_NOREPEAT;
        if (modifiers.HasFlag(Keys.Control)) mods |= NativeMethods.MOD_CONTROL;
        if (modifiers.HasFlag(Keys.Shift)) mods |= NativeMethods.MOD_SHIFT;
        if (modifiers.HasFlag(Keys.Alt)) mods |= NativeMethods.MOD_ALT;

        if (NativeMethods.RegisterHotKey(Handle, HotkeyId, mods, (uint)key))
        {
            _registered = true;
            return null;
        }
        var error = new Win32Exception().NativeErrorCode;
        return error == NativeMethods.ERROR_HOTKEY_ALREADY_REGISTERED
            ? "That shortcut is in use by another app. Pick a different one in Settings."
            : "Could not register the shortcut (error " + error + ").";
    }

    public void Unregister()
    {
        if (_registered) NativeMethods.UnregisterHotKey(Handle, HotkeyId);
        _registered = false;
    }

    protected override void WndProc(ref Message m)
    {
        if (m.Msg == NativeMethods.WM_HOTKEY && m.WParam.ToInt32() == HotkeyId) Pressed?.Invoke();
        else base.WndProc(ref m);
    }

    public void Dispose()
    {
        Unregister();
        if (Handle != IntPtr.Zero) DestroyHandle();
    }
}
