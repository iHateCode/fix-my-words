# Windows: read through UI Automation first, then a guarded Ctrl+C, and paste safely

On Windows, Fix My Words reads the selected text through UI Automation, Microsoft's accessibility interface. It tries that read in every app; there is no list of apps that skip it. It copies the selection with a guarded Ctrl+C instead when the UI Automation read gives nothing, takes longer than 800 ms, or finds more than 50,000 characters. A longer read is not used, because UI Automation cuts the text off without saying so, and the fix would then replace the whole selection. The Ctrl+C read has no length limit. The fix is always written back by pasting with Ctrl+V. This is the Windows twin of ADR 0002 and follows its reasoning: pasting is the one write path that works in every app.

Two guards come with it:

- **Held keys.** Sending a key press does not reset keys the user is still holding, so the copy first waits until every modifier key is released. Otherwise a stray letter can be typed into the document.
- **Paste safety.** The clipboard is saved before a capture or a paste and restored afterwards, with two exceptions: after a paste it is left alone if another app or the user changed it during the wait, and a saved clipboard marked secret (as password managers mark theirs) is not put back. The paste is sent only if the same window and text box still have focus, checked before the clipboard is set and again right before Ctrl+V. If not, or if Windows reports that it refused the key presses, nothing is pasted, the clipboard is left as it was, nothing is saved to history, and a panel offers the result for copying. Text the app puts on the clipboard carries the Windows markers that ask clipboard history and cloud sync to skip it.

The hotkey is registered with the system's hotkey call, not a keyboard hook. Windows blocks input into windows running at a higher trust level, and that failure is silent. The app detects such a window and says so in a tray balloon. It says so only when it can read the window's process and that process is elevated. A process it cannot read at all (a protected or system process) is not called an administrator window, because that refusal is no proof of elevation; the app logs it and relies on the paste guards. That message is written in the shell (`Strings.AdminWindow`), not taken from `shared/errors.json`, so the `windows` entry for `noPermission` there is not used.

## Consequences

- Sending Ctrl+C to other apps is something Microsoft warns against. It is the fallback, not the first choice.
- The Ctrl+C read leaks the user's text. The other app writes the selection to the clipboard with no marker, so clipboard history (Win+V) and cloud clipboard sync may keep it. The markers cover only what Fix My Words writes. This is worse than on the Mac. The app tries the UI Automation read first, and after a Ctrl+C read it deletes the captured item from clipboard history when Windows allows it. Both are built but untested, and neither can recall what cloud sync has already sent. The Windows README states this limit under "Privacy".
- Any clipboard change after the Ctrl+C is taken as the selection, whichever process made it. A strict check that the clipboard owner is the target's process would break apps that write the clipboard from another process (browsers, UWP apps, remote desktop), so the app does not refuse a mismatch. It logs the two process names instead (never the text). A clipboard manager writing at the same moment could therefore have its text fixed and pasted. PC tests of the log decide whether a strict or a descendant-process check is safe later.
- The clipboard cannot always be copied in full, because some formats are converted on demand. The fallback is to restore the formats that could be read.
- Some apps clear or change the selection when the panel takes focus. Then Ctrl+V inserts the fix at the cursor and the user has both versions. The panel takes focus and the app returns focus to the target before pasting.
- The default shortcut is still open. Ctrl+Shift+W closes the whole window in Chrome and Edge, and Ctrl+Alt combinations act as AltGr on many European keyboards.

## Not verified

- Nothing has run on Windows. Which apps give a correct UI Automation read is unknown for Word, Outlook, Notepad, VS Code and Teams; for Chrome and Edge, the first read may be empty.
- Whether Windows reports a refusal at all when it blocks the key presses into a higher-trust window. Microsoft's documentation says the return value does not show that this rule was the cause, and reports differ on whether the count of key presses taken drops. The administrator-window check usually catches this case first.
- Whether the hotkey fires while an administrator window has focus, whether the clipboard-history markers are respected, and whether the focus return keeps the selection are all untested.
- The README promises Word, Outlook and Teams. That promise is not yet checked on Windows.
