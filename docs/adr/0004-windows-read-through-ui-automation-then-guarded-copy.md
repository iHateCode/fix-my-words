# Windows: read through UI Automation first, then a guarded Ctrl+C, and paste safely

On Windows, Fix My Words reads the selected text through UI Automation, Microsoft's accessibility interface, in apps where that read is trusted. In Chromium- and Electron-based apps (Chrome, Edge, Teams, Slack, VS Code), and wherever the UI Automation read comes back empty, it copies the selection with a guarded Ctrl+C instead. The fix is always written back by pasting with Ctrl+V. This is the Windows twin of ADR 0002 and follows its reasoning: pasting is the one write path that works in every app.

Two guards come with it:

- **Held keys.** Sending a key press does not reset keys the user is still holding, so the copy first waits until every modifier key is released. Otherwise a stray letter can be typed into the document.
- **Paste safety.** The clipboard is saved before a capture or a paste and restored afterwards. The paste is sent only if the same window and text box still have focus; if not, nothing is pasted and the result is offered for copying instead. Text the app puts on the clipboard carries the Windows markers that ask clipboard history and cloud sync to skip it.

The hotkey is registered with the system's hotkey call, not a keyboard hook. Windows blocks input into windows running at a higher trust level, and that failure is silent. The app must detect such a window and say so, with the message from `shared/errors.json`.

## Consequences

- Sending Ctrl+C to other apps is something Microsoft warns against. It is the fallback, not the first choice.
- The Ctrl+C read leaks the user's text. The other app writes the selection to the clipboard with no marker, so clipboard history (Win+V) and cloud clipboard sync may keep it. The markers cover only what Fix My Words writes. This is worse than on the Mac. Possible fixes are deleting the captured item from clipboard history, or preferring the UI Automation read; neither is built or tested. The Windows privacy text must state the limit.
- The clipboard cannot always be copied in full, because some formats are converted on demand. The fallback is to restore the formats that could be read.
- Some apps clear or change the selection when the panel takes focus. Then Ctrl+V inserts the fix at the cursor and the user has both versions. The panel takes focus and the app returns focus to the target before pasting.
- The default shortcut is still open. Ctrl+Shift+W closes the whole window in Chrome and Edge, and Ctrl+Alt combinations act as AltGr on many European keyboards.

## Not verified

- Nothing has run on Windows. Which apps give a correct UI Automation read is unknown for Word, Outlook, Notepad, VS Code and Teams; for Chrome and Edge, the first read may be empty.
- Whether the hotkey fires while an administrator window has focus, whether the clipboard-history markers are respected, and whether the focus return keeps the selection are all untested.
- The README promises Word, Outlook and Teams. That promise is not yet checked on Windows.
