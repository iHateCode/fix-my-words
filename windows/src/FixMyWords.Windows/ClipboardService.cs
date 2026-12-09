using System.Runtime.InteropServices;
using ClipboardHistoryItemsResultStatus = Windows.ApplicationModel.DataTransfer.ClipboardHistoryItemsResultStatus;
using StandardDataFormats = Windows.ApplicationModel.DataTransfer.StandardDataFormats;
using static FixMyWords.Windows.NativeMethods;
using Core = FixMyWords.Core;
using WinClipboard = Windows.ApplicationModel.DataTransfer.Clipboard;

namespace FixMyWords.Windows;

/// <summary>
/// Reads the selection with a guarded Ctrl+C and pastes text back with Ctrl+V.
/// The user's clipboard is saved first and restored after, with the exceptions in Core.ClipboardRestore.
/// Call on the UI (STA) thread.
/// </summary>
public sealed class ClipboardService
{
    /// <summary>What happened to a paste.</summary>
    public enum PasteOutcome
    {
        /// <summary>Windows took every key press of Ctrl+V.</summary>
        Pasted,
        /// <summary>Nothing was sent: the target lost the focus, a key was held, or Windows reported that it took none of the key presses.</summary>
        Refused,
        /// <summary>Windows took only some of the key presses. The target may or may not have pasted.</summary>
        MayHavePasted,
    }

    private enum Sent { All, None, Partly }

    private static readonly ushort[] StrayKeys = { VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN };

    /// <summary>
    /// When Alt is held as a global shortcut fires, Windows swallows the letter key so the target app only sees
    /// Alt down and Alt up — which activates the app's File/Edit menu bar and steals the next Ctrl+C. Tapping a
    /// harmless unassigned key while Alt is still down cancels that lone-Alt menu trigger.
    /// </summary>
    public static void MaskAltMenu()
    {
        if ((GetAsyncKeyState(VK_MENU) & 0x8000) == 0) return;
        SendTap(VK_MENU_MASK);
    }

    /// <summary>
    /// Returns the selected text, or null when nothing was selected. Tries UI Automation first, which
    /// leaves the clipboard alone, then falls back to a guarded Ctrl+C. Any clipboard change after the
    /// Ctrl+C is taken as the copy, even one from another app (see NoteClipboardOwner).
    /// </summary>
    public async Task<string?> ReadSelectionAsync(IntPtr targetWindow)
    {
        if (await UiaSelection.TryReadAsync() is { Length: > 0 } viaUia)
        {
            Log.Info("read", $"via=UIAutomation chars={viaUia.Length}");
            return viaUia;
        }
        Log.Info("read", "UIAutomation gave no text; trying Ctrl+C");
        if (!await WaitForKeysUpAsync()) { Log.Note("read", "Ctrl+C skipped: a modifier key stayed down"); return null; }
        await ExitMenuBarModeAsync(targetWindow);

        var saved = Save();
        try
        {
            var before = GetClipboardSequenceNumber();
            SendChord(VK_CONTROL, VK_C);

            // Wait up to 1 s for the other app to write the clipboard (matches the Mac). No change means no selection.
            for (var i = 0; i < 50 && GetClipboardSequenceNumber() == before; i++)
                await Task.Delay(20);
            if (GetClipboardSequenceNumber() == before) { Log.Note("read", "Ctrl+C changed nothing on the clipboard"); return null; }
            NoteClipboardOwner(targetWindow);

            var text = Retry(() => Clipboard.ContainsText() ? Clipboard.GetText() : null);
            if (text != null) await RemoveFromHistoryAsync(text);
            Log.Info("read", $"via=Ctrl+C chars={text?.Length ?? 0}");
            return text;
        }
        finally { if (Restore(saved)) Log.Info("clipboard", "restored after Ctrl+C"); }
    }

    /// <summary>
    /// Pastes <paramref name="text"/> as plain text into the target, then restores the clipboard.
    /// Refused, pasting nothing, when the target window or control no longer has the focus (checked again
    /// right before Ctrl+V is sent), or if Windows
    /// reports that it refused the key presses. The user's clipboard is put back, unless it held a marked secret
    /// (the result stays instead) or another app wrote to the clipboard during the wait (that is left alone).
    /// </summary>
    public async Task<PasteOutcome> PasteTextAsync(string text, TargetInfo target)
    {
        if (target.Window != IntPtr.Zero) SetForegroundWindow(target.Window);
        await Task.Delay(80); // let focus settle before checking and sending keys
        if (!target.StillFocused()) { Log.Note("paste", "target no longer has the focus"); return PasteOutcome.Refused; }
        if (!await WaitForKeysUpAsync()) { Log.Note("paste", "a modifier key stayed down"); return PasteOutcome.Refused; }

        Dictionary<string, object>? saved = Save();
        try
        {
            SetPlainText(text);
            var afterSet = GetClipboardSequenceNumber();
            // Check again just before the keys go: the wait for held keys can take up to a second, and an
            // Alt+Tab in that time would send Ctrl+V, and the user's text, to another window.
            if (!target.StillFocused()) { Log.Note("paste", "target lost the focus before Ctrl+V"); return PasteOutcome.Refused; }
            var sent = SendChord(VK_CONTROL, VK_V);
            Log.Info("paste", $"Ctrl+V sent={sent}");
            if (sent == Sent.None) return PasteOutcome.Refused; // Windows reported it took no key press
            // Let the target read the clipboard before it changes. A partly sent Ctrl+V may still paste, so it waits too.
            await Task.Delay(Core.ClipboardRestore.Wait);
            switch (Core.ClipboardRestore.Decide(saved.Keys, afterSet, GetClipboardSequenceNumber()))
            {
                case Core.RestoreChoice.KeepResult: Log.Note("clipboard", "secret not put back"); break;
                case Core.RestoreChoice.LeaveAlone: Log.Note("clipboard", "changed by another app; left alone"); break;
                default: if (Restore(saved)) Log.Info("clipboard", "restored after paste"); break;
            }
            saved = null; // decided: the finally below must not restore again
            return sent == Sent.All ? PasteOutcome.Pasted : PasteOutcome.MayHavePasted;
        }
        finally { if (saved != null && Restore(saved)) Log.Info("clipboard", "restored after a refused paste"); } // refused before Ctrl+V: put the user's clipboard back now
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

    // Fallback if Alt was released faster than MaskAltMenu ran and the target app is already sitting in menu-bar mode:
    // exit menu-bar mode before Ctrl+C so the copy reaches the editor rather than the File/Edit menu.
    private static async Task ExitMenuBarModeAsync(IntPtr targetWindow)
    {
        if (!TargetInfo.IsInMenuBarMode(targetWindow)) return;
        PostMessage(targetWindow, WM_CANCELMODE, IntPtr.Zero, IntPtr.Zero);
        await Task.Delay(20);
        if (TargetInfo.IsInMenuBarMode(targetWindow))
        {
            // Consumed strictly by the active menu-bar loop; never sent unless GUI_INMENUMODE is confirmed.
            SendTap(VK_ESCAPE);
            await Task.Delay(20);
        }
        Log.Note("read", "exited menu bar mode before Ctrl+C");
    }

    private static void SendTap(ushort vk)
    {
        var inputs = new[]
        {
            new INPUT { type = INPUT_KEYBOARD, u = new InputUnion { ki = new KEYBDINPUT { wVk = vk } } },
            new INPUT { type = INPUT_KEYBOARD, u = new InputUnion { ki = new KEYBDINPUT { wVk = vk, dwFlags = KEYEVENTF_KEYUP } } },
        };
        SendInput((uint)inputs.Length, inputs, Marshal.SizeOf<INPUT>());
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

    /// <summary>
    /// Sends modifier down, key down, key up, modifier up, and says how many Windows reported it took.
    /// When it took only some, the key-up events for the keys left down are sent, so no key stays held.
    /// </summary>
    private static Sent SendChord(ushort modifier, ushort key)
    {
        INPUT Key(ushort vk, bool up) => new()
        {
            type = INPUT_KEYBOARD,
            u = new InputUnion { ki = new KEYBDINPUT { wVk = vk, dwFlags = up ? KEYEVENTF_KEYUP : 0 } },
        };
        var inputs = new[] { Key(modifier, false), Key(key, false), Key(key, true), Key(modifier, true) };
        var taken = SendInput((uint)inputs.Length, inputs, Marshal.SizeOf<INPUT>());
        if (taken == inputs.Length) return Sent.All;
        if (taken == 0) return Sent.None;

        // taken is 1 (modifier down), 2 (and key down) or 3 (and key up): release what is still down.
        var release = new List<INPUT>();
        if (taken == 2) release.Add(Key(key, true));
        release.Add(Key(modifier, true));
        SendInput((uint)release.Count, release.ToArray(), Marshal.SizeOf<INPUT>());
        return Sent.Partly;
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

    /// <summary>True when the clipboard was put back; false when it failed (an ERROR line says why).</summary>
    private static bool Restore(Dictionary<string, object> saved)
    {
        try
        {
            if (saved.Count == 0) { Retry(() => { Clipboard.Clear(); return 0; }); return true; }
            var data = new DataObject();
            foreach (var (format, value) in saved)
            {
                if (value is MemoryStream ms) ms.Position = 0;
                data.SetData(format, false, value);
            }
            Retry(() => { Clipboard.SetDataObject(data, copy: true); return 0; });
            return true;
        }
        catch (Exception e) { Log.Error("clipboard restore", e); return false; /* best effort: never throw while restoring */ }
    }

    // Evidence only, never a refusal: some apps write the clipboard from a different process from the window
    // that has the focus (browsers, UWP apps, remote desktop), so a strict owner check would break them. When
    // the owner is not the target's process, log both process names (never the text), so PC tests can show
    // whether a stricter check is safe. Until then a clipboard manager that writes at the same moment could
    // have its text taken as the selection.
    private static void NoteClipboardOwner(IntPtr targetWindow)
    {
        try
        {
            var owner = GetClipboardOwner();
            GetWindowThreadProcessId(targetWindow, out var targetPid);
            uint ownerPid = 0;
            if (owner != IntPtr.Zero) GetWindowThreadProcessId(owner, out ownerPid);
            if (ownerPid != 0 && ownerPid == targetPid) return;
            Log.Note("copy owner", $"owner {ProcessName(ownerPid)}, target {ProcessName(targetPid)}");
        }
        catch (Exception e) { Log.Error("copy owner", e); }
    }

    private static string ProcessName(uint pid)
    {
        if (pid == 0) return "(none)";
        try { using var p = System.Diagnostics.Process.GetProcessById((int)pid); return p.ProcessName; }
        catch (Exception e) when (e is ArgumentException or InvalidOperationException) { return "(gone)"; }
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
