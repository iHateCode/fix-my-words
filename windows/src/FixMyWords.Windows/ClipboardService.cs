using System.Runtime.InteropServices;
using ClipboardHistoryItemsResultStatus = Windows.ApplicationModel.DataTransfer.ClipboardHistoryItemsResultStatus;
using StandardDataFormats = Windows.ApplicationModel.DataTransfer.StandardDataFormats;
using static FixMyWords.Windows.NativeMethods;
using WinClipboard = Windows.ApplicationModel.DataTransfer.Clipboard;

namespace FixMyWords.Windows;

/// <summary>
/// Reads the selection with a guarded Ctrl+C and pastes text back with Ctrl+V.
/// The user's clipboard is saved first and restored after. Call on the UI (STA) thread.
/// </summary>
public sealed class ClipboardService
{
    private static readonly ushort[] StrayKeys = { VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN };

    /// <summary>
    /// Returns the selected text, or null when nothing was selected. Tries UI Automation first, which
    /// leaves the clipboard alone, then falls back to a guarded Ctrl+C.
    /// </summary>
    public async Task<string?> ReadSelectionAsync()
    {
        if (await UiaSelection.TryReadAsync() is { Length: > 0 } viaUia) return viaUia;
        if (!await WaitForKeysUpAsync()) return null;

        var saved = Save();
        try
        {
            var before = GetClipboardSequenceNumber();
            SendChord(VK_CONTROL, VK_C);

            // Wait for the other app to write the clipboard. No change means no selection.
            for (var i = 0; i < 25 && GetClipboardSequenceNumber() == before; i++)
                await Task.Delay(20);
            if (GetClipboardSequenceNumber() == before) return null;

            var text = Retry(() => Clipboard.ContainsText() ? Clipboard.GetText() : null);
            if (text != null) await RemoveFromHistoryAsync(text);
            return text;
        }
        finally { Restore(saved); }
    }

    /// <summary>
    /// Pastes <paramref name="text"/> as plain text into the target, then restores the clipboard.
    /// Returns false, pasting nothing, when the target window or control no longer has the focus, or when
    /// Windows refuses the key presses. The user's clipboard is put back in every case.
    /// </summary>
    public async Task<bool> PasteTextAsync(string text, TargetInfo target)
    {
        if (target.Window != IntPtr.Zero) SetForegroundWindow(target.Window);
        await Task.Delay(80); // let focus settle before checking and sending keys
        if (!target.StillFocused()) return false;
        if (!await WaitForKeysUpAsync()) return false;

        var saved = Save();
        try
        {
            SetPlainText(text);
            if (!SendChord(VK_CONTROL, VK_V)) return false; // blocked, for example by a higher-trust window
            await Task.Delay(250); // let the target read the clipboard before we restore it
            return true;
        }
        finally { Restore(saved); }
    }

    /// <summary>Puts the result on the clipboard as plain text, kept out of clipboard history. Only when the user presses Copy.</summary>
    public void CopyText(string text) => SetPlainText(text);

    private static void SetPlainText(string text)
    {
        var data = new DataObject();
        data.SetText(text, TextDataFormat.UnicodeText); // plain text only, no rich formats
        ExcludeFromHistory(data);
        Retry(() => { Clipboard.SetDataObject(data, copy: true); return 0; });
    }

    /// <summary>
    /// The other app's Ctrl+C carries no history marker, so delete that item from Win+V history.
    /// Best effort: history may be off, or the API may refuse an unpackaged app.
    /// </summary>
    private static async Task RemoveFromHistoryAsync(string text)
    {
        try
        {
            if (!WinClipboard.IsHistoryEnabled()) return;
            var history = await WinClipboard.GetHistoryItemsAsync();
            if (history.Status != ClipboardHistoryItemsResultStatus.Success) return;
            foreach (var item in history.Items) // newest first
            {
                if (!item.Content.Contains(StandardDataFormats.Text)) continue;
                if (await item.Content.GetTextAsync() != text) continue;
                WinClipboard.DeleteItemFromHistory(item);
                return;
            }
        }
        catch (Exception e) { Log.Error("clipboard history cleanup", e); /* never block the fix because of it */ }
    }

    /// <summary>Marker formats that ask Windows to keep this item out of clipboard history and cloud sync.</summary>
    private static void ExcludeFromHistory(DataObject data)
    {
        data.SetData("ExcludeClipboardContentFromMonitorProcessing", new MemoryStream(new byte[4]));
        data.SetData("CanIncludeInClipboardHistory", new MemoryStream(new byte[4]));
        data.SetData("CanUploadToCloudClipboard", new MemoryStream(new byte[4]));
    }

    // Stray-key guard: SendInput does not reset keys already held, and the hotkey's own modifiers may still be down.
    private static async Task<bool> WaitForKeysUpAsync()
    {
        for (var i = 0; i < 50; i++)
        {
            if (!StrayKeys.Any(k => (GetAsyncKeyState(k) & 0x8000) != 0)) return true;
            await Task.Delay(20);
        }
        return false;
    }

    /// <summary>Returns false when Windows did not take every key press.</summary>
    private static bool SendChord(ushort modifier, ushort key)
    {
        INPUT Key(ushort vk, bool up) => new()
        {
            type = INPUT_KEYBOARD,
            u = new InputUnion { ki = new KEYBDINPUT { wVk = vk, dwFlags = up ? KEYEVENTF_KEYUP : 0 } },
        };
        var inputs = new[] { Key(modifier, false), Key(key, false), Key(key, true), Key(modifier, true) };
        return SendInput((uint)inputs.Length, inputs, Marshal.SizeOf<INPUT>()) == inputs.Length;
    }

    // Save every format that can be read. Formats converted on demand may fail; those are skipped.
    private static Dictionary<string, object> Save()
    {
        var saved = new Dictionary<string, object>();
        try
        {
            var data = Retry(() => Clipboard.GetDataObject());
            if (data == null) return saved;
            foreach (var format in data.GetFormats(autoConvert: false))
            {
                try { if (data.GetData(format, autoConvert: false) is { } value) saved[format] = value; }
                catch { /* unreadable format: skip */ }
            }
        }
        catch { /* clipboard busy: nothing saved */ }
        return saved;
    }

    private static void Restore(Dictionary<string, object> saved)
    {
        try
        {
            if (saved.Count == 0) { Retry(() => { Clipboard.Clear(); return 0; }); return; }
            var data = new DataObject();
            foreach (var (format, value) in saved)
            {
                if (value is MemoryStream ms) ms.Position = 0;
                data.SetData(format, false, value);
            }
            Retry(() => { Clipboard.SetDataObject(data, copy: true); return 0; });
        }
        catch (Exception e) { Log.Error("clipboard restore", e); /* best effort: never throw while restoring */ }
    }

    // The clipboard is shared and often briefly locked by another process.
    private static T Retry<T>(Func<T> action)
    {
        for (var attempt = 0; ; attempt++)
        {
            try { return action(); }
            catch (ExternalException) when (attempt < 9) { Thread.Sleep(30); }
        }
    }
}
