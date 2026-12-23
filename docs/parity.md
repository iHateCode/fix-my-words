# Mac and Windows parity checklist

This list compares what the Mac app does with what the Windows app does, one behaviour per row. It was written from the code at commit `765312e` (2026-12-08); row 2.8 includes the blank-selection fix (`80f2ddf`). The code read was the Mac app in `FixMyWords/` and `Packages/FixMyWordsCore/`, the Windows app in `windows/src/`, the installer in `windows/installer/`, and the tests on both sides. Where a README and the code disagree, this list follows the code. The Mac app is the reference (ADR 0003).

How to read the table:

- **Behaviour (Mac)** says what the Mac app does.
- **Windows** says "Same" and where it lives, or starts with **Differs** and says how. "On purpose" means a README or ADR says the difference was chosen. "Not stated" means nothing in the repo says whether it was chosen.
- **Check** says what tests the row. Several codes can apply.

| Code | Meaning |
| --- | --- |
| **S** | A shared test case in `shared/tests/`, run by both apps |
| **MU** | A Mac unit test (`Packages/FixMyWordsCore/Tests/`) |
| **MUI** | A Mac UI test (`FixMyWordsUITests/FixFlowTests.swift`) |
| **W** | A Windows core test (`windows/tests/FixMyWords.Core.Tests/`) |
| **manual** | The "first five things to check on a real PC" in `windows/README.md` (item number given) |
| **none** | Nothing checks it, on either app |

"(Mac only)" or "(Windows only)" after a code means the other app has nothing checking that row. The Windows shell (tray, panels, Settings, paste) has no automated tests and has never run on Windows, so its rows rely on the manual list or on nothing.

## 1. Shortcut and command list

| # | Behaviour (Mac) | Windows | Check |
| --- | --- | --- | --- |
| 1.1 | The main shortcut opens the command list. Default ⌘⇧W. | **Differs.** Default Ctrl+Shift+Space (`AppSettings.cs`). On purpose: Ctrl+Shift+W closes windows and is refused. | MUI (test18); W (`SafeShortcutsTests`); manual 1 |
| 1.2 | The main shortcut is changed with a recorder in Settings → General. | Same, recorded in a shortcut box in Settings → General (`ShortcutBox.cs`). **Differs:** Windows also has a Suggestions list of 12 safe shortcuts. On purpose. | W (`SafeShortcutsTests`); manual 1 |
| 1.3 | Any key combination the recorder takes is accepted. | **Differs.** A combination needs Ctrl or Alt, no Windows key, no AltGr, Shift with Ctrl or Alt unless it is F1 to F24, and is not Ctrl+Shift+W, Alt+F4 or Ctrl+F4 (`SafeShortcuts.cs`). On purpose. | W (`ShortcutParseTests`, `SafeShortcutsTests`); manual 1 |
| 1.4 | A shortcut already used by the app is refused: "This shortcut already opens the command list." or "already used by “X”". | Same, refused with a reason under the box, in its own words ("A command already uses that shortcut. Pick another.") (`SafeShortcuts.Taken`). | W (Windows only) |
| 1.5 | A shortcut taken by another app: Fix My Words shows no message of its own (not verified in the shortcut library). | **Differs.** A tray balloon says "That shortcut is in use by another app." (`HotkeyWindow.cs`). An unusable stored main shortcut falls back to the first suggestion. Not stated. | manual 1 (Windows only) |
| 1.6 | Each command can have its own shortcut, which skips the list. | Same, stored in `settings.json` (`CommandHotkeys`). | **none** |
| 1.7 | Command shortcuts are not in exported command files. | Same. Windows also says so in the Commands tab. | **none** |
| 1.8 | Pause in the menu turns off every shortcut, so the key reaches the app in front. | **Differs.** There is no Pause. Not stated. | MUI (Mac only) |
| 1.9 | A shortcut press while a fix runs cancels it and starts again. | **Differs.** The press is ignored and logged (`TrayApp.FixAsync`). Not stated. | manual 4 (Windows only) |
| 1.10 | The list is a floating panel that does not take focus from the app in front, and stays open if you click elsewhere. | **Differs.** A dialog that takes focus and closes when it loses focus (`CommandPicker.cs`). Not stated. | **none** |
| 1.11 | The list opens below the selection, or below the pointer when the app gives no position. | Same (`DpiPlacement.Near`). | **none** |
| 1.12 | Typing searches command names, ignoring capitals. "No matching command" when nothing matches. | **Differs (small).** The search is trimmed, and an unnamed command is shown and found as "Untitled"; the Mac does neither (`CommandPicker.cs`). Not stated. | **none** |
| 1.13 | Keys 1 to 9 pick that row; the digit is never typed into the search. | Same (`CommandPicker.cs`). | MUI (test03, test11) (Mac only) |
| 1.14 | Arrows move, Return or keypad Enter picks, Esc closes. | Same. | **none** |
| 1.15 | A ✕ in the header closes the list. | Same. | MUI (test21) (Mac only) |

## 2. Reading the selection

| # | Behaviour (Mac) | Windows | Check |
| --- | --- | --- | --- |
| 2.1 | Nothing is read until a shortcut is pressed. | Same. | **none** |
| 2.2 | The selection is read through Accessibility. Chrome, Edge, Teams and other Chromium or Electron apps use a guarded ⌘C instead. | **Differs.** UI Automation is tried in every app; there is no app list. The guarded Ctrl+C runs when UI Automation gives nothing or takes over 800 ms (`UiaSelection.cs`). On purpose. | MUI (test19); manual 3 |
| 2.3 | An Accessibility read has no length limit. | **Differs.** Over 50,000 characters the app uses Ctrl+C, because UI Automation can cut text short silently (`SelectionLimit.cs`). On purpose. | W (`SelectionLimitTests`); manual 3 |
| 2.4 | The copy read first waits up to 1 s for held keys to be released, then copies anyway. | **Differs.** If a key is still held after 1 s, Windows stops instead and shows "Select some text first." (`ClipboardService.cs`). Not stated. | manual 4 (Windows only) |
| 2.5 | The copy read waits up to 1 s for the clipboard to change. If nothing changes, the app says "Select some text first." | Same (`ClipboardService.cs`). | **none** |
| 2.6 | The clipboard is saved before the copy read and put back after it. Items over 50 MB are not saved. | Same, without the 50 MB rule. **Differs:** Windows also deletes the copied text from Win+V history (best effort). On purpose. | MUI (test19); manual 4 |
| 2.7 | No selection: "Select some text first." in a panel that closes after 2 s. | Same message and timing (`TrayApp.cs`, `PreviewForm.cs`). | MU, W (message text from `errors.json`) |
| 2.8 | A selection of only spaces or line breaks counts as no selection: "Select some text first.", and nothing is sent. | Same, in `TextCleanup.IsBlank`, used by `FixRunner.cs` and `TrayApp.cs`. | W (`ClientAndRunnerTests`: `WhitespaceOnlySelectionIsRefusedWithoutARequest`, `IsBlankMatchesTheMacWhitespaceSet`) (Windows only) |
| 2.9 | Without Accessibility permission, a panel names the setting and offers to open it. | **Differs.** No permission is needed. An administrator window gives a balloon, "Fix My Words can't read text from administrator windows."; a window the app cannot read gives "Windows does not let Fix My Words type into this window." (`ElevationCheck.cs`). On purpose (ADR 0005). | MU, W (errors table); manual 5 |

## 3. The AI request, models, retry and backup

| # | Behaviour (Mac) | Windows | Check |
| --- | --- | --- | --- |
| 3.1 | The request holds the fixed system prompt, then the instruction and the selected text in `<text>` tags. | Same (`PromptBuilder.cs`). | S (ai-streams); MU; W |
| 3.2 | The request names the app in two headers, `HTTP-Referer` and `X-Title`. | Same (`OpenRouterClient.cs`). | S; W |
| 3.3 | Default models: main `openai/gpt-6-luna` with thinking off, backup `google/gemini-3.8-flash` with thinking low. | Same (`windows/src/FixMyWords.Core/OpenRouterClient.cs`). | **none** |
| 3.4 | The thinking field is left out when no level is set. | Same. | S; W |
| 3.5 | A temporary error gets one quiet retry on the main model, then the backup, with a 1 s pause. | Same (`FixRunner.cs`). | S (session); MUI (test06, test07, test15); W |
| 3.6 | No key, a bad key and no credit stop at once with a message. | Same. | S; W |
| 3.7 | A refused request, a blocked request and a timeout skip the retry and go to the backup. | Same. | S; MUI (test14, test16); W |
| 3.8 | The Retry button runs the main model once, then the backup. | Same. **Differs in look:** Windows closes the panel and opens a new one. | S; W |
| 3.9 | A request may take 60 s in all and 20 s with nothing new arriving. | Same (`OpenRouterClient.cs`). | MUI (test14); W |
| 3.10 | The streamed answer is read the same way: keep-alives skipped, a mid-stream error is an error, an empty or unfinished answer fails. | Same. | S; MUI (test13); W |
| 3.11 | HTTP status codes map to error kinds; the reason is cut to 200 characters. | Same (`AiError.cs`). | S; W |
| 3.12 | Error messages and their buttons come from `errors.json`. | Same, from the "windows" entries. Only the permission message differs, on purpose. | MU (`FixFailureTests`); W (`SharedFilesTests`); S |
| 3.13 | A network failure shows the table's message with Retry. | **Differs.** A TLS, proxy or connection failure shows its own message with a Close button (`NetworkDiagnosis.cs`). Not stated. | **none** |
| 3.14 | With no key, picking a command shows "No OpenRouter key yet." with Open Settings, and sends nothing. | **Differs.** Settings opens straight away, before the selection is read. Not stated. | MUI (test08) (Mac only) |
| 3.15 | The answer is cleaned: wrappers and added quotes removed, curly quotes straightened when the selection had none. | Same (`TextCleanup.cs`). | S (clean-up); MU; W |
| 3.16 | Spaces and line breaks around the selection are kept in the result. | Same. | S; MUI (test17); W |
| 3.17 | When nothing changed, "No changes needed." shows and closes after 1.5 s. | **Differs.** Closes after 2 s. Not stated. | S; MUI (test17) |
| 3.18 | Apply instantly pastes without review; the panel shows the streaming answer meanwhile. | Same paste. **Differs:** no panel while it runs. Not stated. | S; MUI (test04); W |
| 3.19 | A debug build can point at a test server with an environment value; any http or https address is taken. A release build ignores it. | Same idea (`FIXMYWORDS_OPENROUTER_BASE_URL`). **Differs:** only https, or http to localhost, is taken (`EndpointPolicy.cs`). On purpose. | W (Windows only) |
| 3.20 | An unexpected error shows "Something went wrong." in the panel, with Retry. | **Differs.** Same during the AI request ("Something went wrong." in the panel, with Retry). An unexpected error while reading the selection or pasting gives a tray balloon with no Retry (`TrayApp.cs`). Not stated. | **none** |
| 3.21 | Not applicable. | **Differs.** Windows only: when a test server is set, the tray tooltip adds " (test server)" (`TrayApp.cs`). | **none** |

## 4. Review panel

| # | Behaviour (Mac) | Windows | Check |
| --- | --- | --- | --- |
| 4.1 | While the answer streams: the text, a spinner with "Working…" and Cancel. | Same (`PreviewForm.cs`). | MUI (test22, test24) (Mac only) |
| 4.2 | Review shows "Changes" and "New version" side by side, 840 wide. | Same (`PreviewForm.cs`). | MUI (test23) (Mac only) |
| 4.3 | Removed words are struck through on red, added words are on green. | Same. | S (word-diff); MUI (test01); W |
| 4.4 | When two equally short diffs exist, Swift picks one. | **Differs.** The C# diff can pick the other in about one case in ten; both are correct. Known and accepted (ADR 0003). | W (`TextAndDiffTests`) |
| 4.5 | Over 20,000 characters: one box and "Too long to highlight changes". | Same. | S; W |
| 4.6 | New version shows the spaces the selection started and ended with. | **Differs.** Display drops them; Replace and Copy keep them. On purpose. | **none** |
| 4.7 | A result from the backup says "Written by the backup model because the main model failed." | Same. | MUI (test15) (Mac only) |
| 4.8 | Buttons in order: Discard, Copy, Replace. | Same. | **none** |
| 4.9 | Return or Enter replaces, Esc discards, ⌘C copies. | Same with Ctrl+C, except when text is selected inside a box. | MUI (test01, test02); manual 4 |
| 4.10 | The ✕ closes the panel and discards the result. | Same. | MUI (test21) (Mac only) |
| 4.11 | A discarded or closed result is not saved to history. | Same. | MUI (test02, test21) (Mac only) |
| 4.12 | Copy puts the result on the clipboard and saves it to history. | Same (`TrayApp.cs`). | **none** |
| 4.13 | The panel sits below the selection, or above it when 840×480 does not fit; it is moved onto the screen, never shrunk. | Same, 12 px from the caret or pointer. | MUI (test22, test24) (Mac only) |
| 4.14 | A dragged panel stays where it was put and follows its screen. | Same (`PanelChrome.DragFormBy`). | **none** |
| 4.15 | A failure shows the message and one action button in the same panel. | Same. | MUI (test06, test08) (Mac only) |
| 4.16 | The panel follows the system's light or dark look. | **Differs.** Light colours only. On purpose. | **none** |
| 4.17 | Cancel or Esc while the answer streams stops the request; nothing is saved. | Same (`TrayApp.cs`). | **none** |

## 5. Paste, focus check and clipboard

| # | Behaviour (Mac) | Windows | Check |
| --- | --- | --- | --- |
| 5.1 | Before pasting, the panel hides and the target app is brought back (up to 1 s). | Same idea, with an 80 ms wait (`ClipboardService.cs`). | manual 4 (Windows only) |
| 5.2 | The paste goes ahead only if the same text box still has focus. | Same; Windows checks again just before the keys are sent. | MUI (test05); manual 4 |
| 5.3 | The pasted text is plain and marked so clipboard managers can skip it. | Same, with the Windows history-exclusion markers. | manual 4 (Windows only) |
| 5.4 | The paste key never leaves a modifier key held down. | Same; Windows waits for held keys to be released first. | MUI (test01); manual 4 |
| 5.5 | The clipboard is put back 400 ms after the paste, unless another app changed it. | **Differs.** Waits 600 ms, and leaves the result in place when the old clipboard was marked secret (`ClipboardRestore.cs`). Not stated. | MUI (test09); W (`ClipboardRestoreTests`); manual 2 |
| 5.6 | A paste either happened or was refused. | **Differs.** A third outcome: when only some keys went through, a balloon says "The fix may not have been pasted. Check your text." and nothing is saved. On purpose. | **none** |
| 5.7 | A paste that worked is saved to history. | Same. | S (session); MUI (test10) |

## 6. Refused paste

| # | Behaviour (Mac) | Windows | Check |
| --- | --- | --- | --- |
| 6.1 | Nothing is pasted, the clipboard is untouched, nothing is saved, and a panel says "Nothing was pasted, because your text box changed or couldn't be confirmed." with the result and Copy. | Same. **Differs:** the text adds "Press X to go to this panel." On purpose. | S (refusal only); MUI (test05); manual 4 |
| 6.2 | Copy in the "Nothing was pasted" panel copies the result and saves it to history. | Same. | manual 4 (Windows only) |
| 6.3 | Only the ✕ or Esc closes it. | **Differs.** Also has a Close button. On purpose. | **none** |
| 6.4 | The panel takes keyboard focus. | **Differs.** It opens without focus so typing elsewhere cannot press Copy; the main shortcut brings it forward. On purpose. | manual 4 (Windows only) |

## 7. Settings and key storage

| # | Behaviour (Mac) | Windows | Check |
| --- | --- | --- | --- |
| 7.1 | Settings has three tabs, General, AI and Commands, in a window that does not block the app. | **Differs.** Two tabs, General (with the key and models) and Commands, in a dialog that must be closed before the app's other windows can be used. Not stated. | **none** |
| 7.2 | Each setting is saved as it is changed. | **Differs.** One Save button for the General tab. On purpose. | **none** |
| 7.3 | The key is kept in the login Keychain, on this Mac only. | Same idea: Windows Credential Manager, this PC only (`CredentialStore.cs`). | manual 2 (Windows only) |
| 7.4 | Key flow: paste, then Add key (Replace key when one is saved), which tests the key first; a key OpenRouter rejects is not saved. Test key works on the pasted key and on the saved one, which shows its last four characters. | **Differs.** Paste, Save, then Test key, which works only on a saved key. Not stated. | MUI (test20); manual 2 |
| 7.5 | The key test reports inline, for example "Key works". | **Differs.** A message box, for example "The key works." Not stated. | MUI (test20); W (`CatalogueTests`, request only) |
| 7.6 | Remove deletes the saved key, with a confirmation. | Same (Remove key). | **none** |
| 7.7 | The model list is fetched only after a key is saved. | Same. | manual 2 (Windows only) |
| 7.8 | Models are picked from a menu of model names. | **Differs.** An editable box of model ids; empty means the default. Not stated. | MUI (test20); W (`CatalogueTests`) |
| 7.9 | Thinking levels offered are the ones the model supports; "Off" is hidden when thinking cannot be turned off. | Same (`OpenRouterCatalogue.cs`). **Differs:** labels, for example "Xhigh" against "Extra high". Not stated. | MUI (test20); W |
| 7.10 | If the model list cannot load, every thinking level is offered and the saved level is kept. | Same, in `ThinkingOptions.For` (`OpenRouterCatalogue.cs`) and `SettingsForm.cs`. | W (`CatalogueTests`: `ThinkingOptionsKeepsSavedLevelWhenCatalogueIsEmpty`) (Windows only) |
| 7.11 | Settings are kept in the system's preferences store, unencrypted. | **Differs.** `settings.json`, encrypted for the user; a damaged file keeps history off until saved again. On purpose (ADR 0005). | W (`StoreTests`) |
| 7.12 | The AI tab links to openrouter.ai/keys and says the key is stored in the Keychain. | **Differs.** Windows links to it too, and adds "Nothing is sent until you save a key." (`SettingsForm.cs`). | **none** |
| 7.13 | For a saved model the list does not know, the thinking choice includes "Not sent". | Same, in `ThinkingOptions.For` (`OpenRouterCatalogue.cs`) and `SettingsForm.cs`. | W (`CatalogueTests`: `ThinkingOptionsForUnknownModelOffersNotSentAndKeepsCustomSavedLevel`) (Windows only) |

## 8. Commands, import and export

| # | Behaviour (Mac) | Windows | Check |
| --- | --- | --- | --- |
| 8.1 | Five built-in commands with fixed ids, names and instructions. | Same, from `shared/commands.json`. | MU, W (`SharedFilesTests`) |
| 8.2 | + adds a command, edited in place; edits save at once. | **Differs.** Add opens an editor dialog with Save and Cancel. Not stated. | MUI (test11) (Mac only) |
| 8.3 | An empty instruction is allowed. | **Differs.** Refused: "Write an instruction first." Not stated. | **none** |
| 8.4 | Instructions are capped at 4,000 characters, with a counter. | Same: `CommandEditForm.cs` enforces 4,000 text elements via `CommandStore.TrimInstruction` and shows an "n / 4,000" counter. | S (import cases); W (`StoreTests`: `TrimInstructionCountsEmojiAndGraphemesLikeImport`) |
| 8.5 | − deletes with no confirmation; every command can be deleted. | **Differs.** Asks first, and keeps at least one command. Not stated. | **none** |
| 8.6 | Commands can be dragged into a new order. | **Differs.** No reordering. Not stated. | **none** |
| 8.7 | A built-in command can be reset to its default. | Same ("Reset this one"). | S; W |
| 8.8 | Reset all replaces all commands with the built-ins after confirmation. | Same (`SettingsForm.cs`). | **none** |
| 8.9 | Apply instantly can be set per command. | Same, worded "paste without the review step". | MUI (test04) (Mac only) |
| 8.10 | Import warns first that it replaces all commands, offering Choose File…, Export First… or Cancel. | **Differs.** The file is chosen first, then a Yes/No confirmation; no Export First. Not stated. | MUI (test12) (Mac only) |
| 8.11 | Import refuses another version, an empty list, an over-long instruction or a file that is not a commands file, and leaves the commands as they were. | Same checks; also needs every field. **Differs:** the error wording. Not stated. | S (command-files); MUI (test12); W |
| 8.12 | Export writes pretty JSON, default name "Fix My Words commands.json". | Same format. **Differs:** default name "fix-my-words-commands.json". Not stated. | S (export-shape); W |
| 8.13 | A broken `commands.json` at launch is renamed `commands.broken-<time>.json`, the built-ins are used, and an alert says a copy was kept. | **Differs.** Moved to `commands.json.bad` with no message. Not stated. | S (broken-file); W |

## 9. History

| # | Behaviour (Mac) | Windows | Check |
| --- | --- | --- | --- |
| 9.1 | History is on by default and keeps 30 days. | Same (`HistoryStore.cs`). | S (history); W |
| 9.2 | Entries over 30 days are hidden at launch and removed from disk on the next save. | **Differs.** Hidden on every read, not only at launch, so they also disappear while the app runs. Removed from disk at the next save, as on the Mac. Not stated. | S; W |
| 9.3 | Turning history off asks "History is now off. Delete the fixes already stored?" when entries exist. | Same (`SettingsForm.cs`). | S; W |
| 9.4 | Search covers the original and the result, ignoring capitals, not the command name. | Same. | S |
| 9.5 | The History window lists command, date, original and result, each with a Copy button, and can stay open beside other windows. | **Differs.** A blocking dialog with a list and a detail box, and no Copy buttons. Not stated. | MUI (test10) (Mac only) |
| 9.6 | Clear history, with a confirmation, is in Settings → General. | **Differs.** In the History window, with a confirmation. Not stated. | S (clear) |
| 9.7 | With history off, saved entries are still listed. "No fixes yet" shows only when there are none. | Saved entries are still listed and there is no "History is off" notice (`HistoryForm.cs`). **Differs (small):** when there are no entries, Windows shows a blank list with no "No fixes yet" text. Not stated. | **none** |
| 9.8 | The history file is plain text readable only by the user. | **Differs.** Encrypted for the user, in a folder closed to others. On purpose (ADR 0005). | W; manual 5 |
| 9.9 | An unreadable history file counts as empty and is overwritten by the next save. | **Differs.** It is set aside as `history.json.bad`, never overwritten. On purpose (ADR 0005). | S (broken-file); W |

## 10. Start at login, tray or menu bar, first run

| # | Behaviour (Mac) | Windows | Check |
| --- | --- | --- | --- |
| 10.1 | Runs from a menu bar icon, with no Dock icon. | Same, from a tray icon. | **none** |
| 10.2 | Menu: Settings…, History…, Pause, Quit. | **Differs.** A hint ("Select text, then press X"), History, Settings, About, Quit. Not stated. | MUI (uses the menu) (Mac only) |
| 10.3 | No About window. | **Differs.** About shows the version, licence and notices. Not stated. | **none** |
| 10.4 | Start at login is turned on at first launch of a Release build. | Same: on by default in the installer and on first Release launch (`FixMyWords.iss`, `TrayApp.cs`). | manual 5 (Windows only) |
| 10.5 | Start at login can be turned off in Settings → General. | Same, a per-user registry entry (`StartupRegistration.cs`). | manual 5 (Windows only) |
| 10.6 | First launch shows a window asking for Accessibility permission, which closes itself once granted. | **Differs.** No permission window; with no key, Settings opens on the key box. On purpose (no such permission on Windows). | **none** |
| 10.7 | No check for a second copy in the app's code. | **Differs.** A second launch says "Fix My Words is already running" and exits. Not stated. | **none** |
| 10.8 | Data lives in a folder only the user can open. | Same, `%LOCALAPPDATA%\FixMyWords` (`PrivateFolder.cs`). | manual 5 (Windows only) |
| 10.9 | The menu has keyboard shortcuts: ⌘, opens Settings, ⌘Q quits. | **Differs.** The tray menu has none. Not stated. | **none** |

## 11. Logging and diagnostics

| # | Behaviour (Mac) | Windows | Check |
| --- | --- | --- | --- |
| 11.1 | `log.txt` in Application Support records core steps (startup, exit, hotkeys, capture, request, outcome, review, paste, Settings key/models) without user text, rolling over at 1 MB (`AppLog.swift`). | Same core steps (`Log.cs`). **Differs (small):** Windows also logs clipboard restore and Settings Save details. Not stated. | **none** |
| 11.2 | Copy diagnostics and Open log folder in Settings → General (`Diagnostics.swift`). | Same (`SettingsForm.cs`). | **none** |
| 11.3 | A model id is written to the log only when it looks like `provider/name` and does not contain `sk-` (`AppLog.safeModelID`). | Same (`ModelIdCheck.cs`). | W (`ModelIdCheckTests`) (Windows only) |
| 11.4 | Not applicable. | **Differs.** Windows only: when the clipboard owner differs from the target app after a copy read, both process names are logged. | manual 5 |

## 12. Install, update and uninstall

| # | Behaviour (Mac) | Windows | Check |
| --- | --- | --- | --- |
| 12.1 | No download; built from source, signed ad hoc or with your own team. | **Differs.** A per-user installer and zips, unsigned, x64 and arm64 (`FixMyWords.iss`). Never tried. On purpose (ADR 0005). | **none** |
| 12.2 | No update check. | **Differs.** An optional daily check of GitHub releases, off by default, with a tray balloon (`UpdateCheck.cs`). Not stated. | **none** |
| 12.3 | No uninstaller; data and key stay. | **Differs.** The uninstaller removes start at login and asks (default No) whether to delete the data and the key. Not stated. | **none** |
| 12.4 | No command-line options. | **Differs.** `--remove-key` deletes the stored key. Used by the uninstaller. | **none** |
| 12.5 | Tests run by hand only. | **Differs.** A GitHub workflow builds and runs the core tests on every change under `windows/` or `shared/`. | **none** |

## 13. Accessibility

| # | Behaviour (Mac) | Windows | Check |
| --- | --- | --- | --- |
| 13.1 | A screen reader reads the changes as `[-old-]{+new+}`. | **Differs.** The result is announced: "Result ready. Press Enter to replace your text, or Escape to discard." plus the text. Not stated. | MUI (test01) (Mac only) |
| 13.2 | Every control has a label a screen reader can read, and the panels work with the keyboard only. | Same (`A11y.cs`). | manual 4 (Windows only) |
| 13.3 | Not applicable (the refused panel takes focus). | **Differs.** Windows only: the refused panel text and the screen reader say the shortcut brings it forward. | manual 4 |
| 13.4 | Panels scale on every screen. | Same, per-monitor DPI awareness. | **none** |

## Known differences

"Windows only" means a Windows feature with no Mac counterpart, where the repo does not say whether that was chosen.

| Row | On purpose? |
| --- | --- |
| 1.1 | Yes |
| 1.2 | Yes |
| 1.3 | Yes |
| 1.5 | Not stated |
| 1.8 | Not stated |
| 1.9 | Not stated |
| 1.10 | Not stated |
| 1.12 | Not stated |
| 2.2 | Yes |
| 2.3 | Yes |
| 2.4 | Not stated |
| 2.6 | Yes |
| 2.9 | Yes |
| 3.8 | Not stated (look only) |
| 3.13 | Not stated |
| 3.14 | Not stated |
| 3.17 | Not stated |
| 3.18 | Not stated |
| 3.19 | Yes |
| 3.20 | Not stated |
| 3.21 | Windows only |
| 4.4 | Yes (accepted) |
| 4.6 | Yes |
| 4.16 | Yes |
| 5.5 | Not stated |
| 5.6 | Yes |
| 6.1 | Yes |
| 6.3 | Yes |
| 6.4 | Yes |
| 7.1 | Not stated |
| 7.2 | Yes |
| 7.5 | Not stated |
| 7.6 | Yes |
| 7.8 | Not stated |
| 7.9 | Not stated |
| 7.11 | Yes |
| 7.12 | Windows only |
| 8.2 | Not stated |
| 8.3 | Not stated |
| 8.5 | Not stated |
| 8.6 | Not stated |
| 8.10 | Not stated |
| 8.11 | Not stated |
| 8.12 | Not stated |
| 8.13 | Not stated |
| 9.2 | Not stated |
| 9.5 | Not stated |
| 9.6 | Not stated |
| 9.7 | Not stated |
| 9.8 | Yes |
| 9.9 | Yes |
| 10.2 | Not stated |
| 10.3 | Not stated |
| 10.6 | Yes |
| 10.7 | Not stated |
| 10.9 | Not stated |
| 11.1 | Not stated (Windows logs extra steps) |
| 11.4 | Windows only |
| 12.1 | Yes |
| 12.2 | Not stated |
| 12.3 | Not stated |
| 12.4 | Not stated |
| 12.5 | Not stated |
| 13.1 | Not stated |
| 13.3 | Yes |

## Not checked by anything

1.6, 1.7, 1.10, 1.11, 1.12, 1.14, 2.1, 2.5, 3.3, 3.13, 3.20, 3.21, 4.6, 4.8, 4.12, 4.14, 4.16, 4.17, 5.6, 6.3, 7.1, 7.2, 7.6, 7.12, 8.3, 8.5, 8.6, 8.8, 9.7, 10.1, 10.3, 10.6, 10.7, 10.9, 11.1, 11.2, 12.1, 12.2, 12.3, 12.4, 12.5, 13.4
