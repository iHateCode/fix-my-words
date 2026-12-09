# Windows app

## Status (2026-12-04)

**What exists.**

- `src/FixMyWords.Core`: the cross-platform C# core library (net10.0).
- `src/FixMyWords.Windows`: the WinForms tray app (the shell). It holds the hotkey, reading the selection, pasting, the panels, Settings, history, Credential Manager and start at login.
- `tests/FixMyWords.Core.Tests`: unit tests for the core.
- `tools/`: a fake OpenRouter server and a test pad window (both in `FixMyWords.sln`).
- `installer/`, `publish/`, `scripts/publish.ps1`: an Inno Setup script and publish profiles.
- `.github/workflows/windows.yml`: the CI build, test and package jobs.
- The shared data files and test cases in `shared/`, and three decision records (`docs/adr/0003` to `0005`).
- `docs/parity.md`: a row-by-row checklist of where the Mac and Windows apps match or differ, and what tests each row.

**What has been built and tested, and what has not (2026-12-04).**

- The core and its unit tests build and pass on a Mac: 297 tests on 2026-12-08, including the shared cases in `shared/tests/`.
- The shell compiles on a Mac (`EnableWindowsTargeting`), but it has never run. Nothing Windows-specific has run on Windows: the tray icon, the hotkey, reading the selection, pasting, the panels, Credential Manager, the encrypted files and start at login.
- The installer, the publish script and profiles, and the CI workflow have never been tried.
- The shared test cases in `shared/tests/` run against the C# core (`SharedCasesTests`). The parts of a session case that belong to the shell (the panel, the paste and the clipboard) are not covered.
- The Mac app's Stage 0 change (loading files from `shared/`) has not been built in a real Mac app, because the machine had no Xcode.

**The first five things to check on a real PC:**

1. **It builds and starts.** Build the solution, start the app, and see the tray icon. Check that the default shortcut registers and that a clashing shortcut gives the "in use" message. Record your own shortcut in Settings and in a command, and try AltGr, Shift alone, and Ctrl+Shift+W (all refused).
2. **A whole fix works in Notepad.** In Settings → General, paste the key, click Save (the key goes to Credential Manager and the model lists fill in), then click Test key (it is enabled once a key is saved and tests the saved key), select text, press the shortcut, pick Proofread, accept, and see the text replaced. Look at the clipboard afterwards: it must be back as it was.
3. **Reading the selection in the apps the README names.** Word, Outlook and Teams first, then Chrome, Edge, Slack and VS Code. For each: does the UI Automation read return the right text, and does the guarded Ctrl+C fallback run when it does not? Then select more than 50,000 characters and fix them: the Ctrl+C fallback must take the whole selection, and no text may be lost.
4. **Paste safety.** Do Accept, Cancel, Enter and Esc close the panel? Does focus return to the right window with the selection still selected? Is nothing typed if a modifier key is held when the shortcut is pressed? Does a refused paste show "Nothing was pasted" with a Copy button, leave the clipboard as it was, and save nothing to history until Copy is pressed? To get one, turn on Apply instantly for a command, run it, and switch to another window while the fix runs. (Moving away before pressing Accept does not do it: Accept brings the target window back first. Closing the target window, or clicking into another text box in the same window, before pressing Accept should.) The panel opens without the focus. Press the shortcut while it is open: the panel must come to the front with Copy focused, and the panel text and the screen reader must say that the shortcut does this. Check with the keyboard only and with Narrator. While the review panel is open, the shortcuts still do nothing and give no sign; note whether that confuses. Does Win+V clipboard history keep the captured text? When the "Nothing was pasted" panel appears while you are typing in another window, it must not take the focus: keep typing (Space, Enter) and check the panel's Copy is not pressed and your clipboard is unchanged. A click on Copy must still work.
5. **Administrator windows, and stored data.** Select text in an elevated window and check the app says so instead of failing silently. Then try a window whose process the app cannot read: an elevated window run as another account (for example, one started by typing an administrator's password at the Windows permission prompt). The app must paste nothing, save nothing to history, leave the clipboard as it was, and show "Windows does not let Fix My Words type into this window." (not the administrator message); the log gets an "elevation" note. Then check what happens if Windows blocks the paste into a higher-trust window: start a fix with Apply instantly in a normal window, and switch to an elevated window with a text box focused before the result arrives. Note whether the app shows "Nothing was pasted" (Windows reported that it refused the key presses) or shows nothing; either way, no text may land in the elevated window and the clipboard must be as it was. Then open `%LOCALAPPDATA%\FixMyWords\history.json` as another Windows user: the folder must be closed to them and the file encrypted. Check start at login in the registry and that turning it off removes it. Finally, force the Ctrl+C read (select more than 50,000 characters) in Outlook, Teams, a Remote Desktop window and a UWP app such as Sticky Notes, then use Copy diagnostics and look for "copy owner" lines: they show where the clipboard owner differs from the target, which decides whether a stricter owner check is safe.

---

`src/FixMyWords.Core` is the cross-platform C# core (net10.0). It holds everything that is not Windows-specific: prompt, commands, errors, the OpenRouter client, the retry rules, text clean-up, the word diff, command import/export, history, safe file storage, the clipboard restore rule, the test-server address rule, the safe shortcut list and the selection length limit. The WinForms shell in `src/FixMyWords.Windows` (tray, hotkey, reading and pasting text, panels, Settings, history, Credential Manager) is built on top of it.

```sh
dotnet test windows/tests/FixMyWords.Core.Tests   # 297 tests on 2026-12-08, no network
dotnet build windows/src/FixMyWords.Windows       # compiles on a Mac too; runs only on Windows
```

The core loads `shared/system-prompt.txt`, `commands.json` and `errors.json` from the repo's `shared/` folder. The csproj copies them to `shared/` next to `FixMyWords.Core.dll` (`SharedFiles.Folder`). A test checks the copies equal `shared/`. Change a prompt, command or message in `shared/` only.

**The core never stores the API key.** Pass it to each call. The shell keeps it in Credential Manager.

Namespace: `FixMyWords.Core`. All public types are listed here.

## Doing a fix: `FixRunner`

```csharp
var ai = new OpenRouterClient(new HttpClient());              // one per app, reuse the HttpClient
var runner = new FixRunner(ai);
FixResult r = await runner.RunAsync(
    apiKey, selectionText, command,
    ModelChoice.DefaultPrimary, ModelChoice.DefaultBackup,
    quietRetry: true,                 // false for the manual Retry button
    partial: progress,                // IProgress<string>: answer so far; "" when an attempt restarts
    cancellationToken: ct);           // cancel => OperationCanceledException, not a failure
```

`RunAsync` sends only the trimmed text, keeps the surrounding whitespace, cleans the answer, and applies the rules: main model, one quiet retry of it, then the backup. Key and credit errors stop at once; refused/blocked/timed-out requests go straight to the backup.

`FixResult(Status, Original, Result, Diff, UsedBackup, Failure)`:

| `Status` | Meaning | Use |
| --- | --- | --- |
| `Review` | Text changed | Show `Diff` (empty = too long, show plain `Result`) and `Result` |
| `Applied` | Text changed and the command has `ApplyInstantly` | Paste `Result` now |
| `NoChanges` | Nothing to change | Show "No changes needed." and close |
| `Failed` | Gave up | Show `Failure.Message` and the button `Failure.Action` (null: no button, close after 2 s) |

`runner.Pause` (default 1 s) is the wait before a retry.

## Errors and messages

- `FixFailure.From(Exception)` returns `FixFailure(Message, FailureAction?)`. `FailureAction`: `OpenSettings`, `OpenOpenRouter`, `OpenSystemSettings`, `Retry`. Messages come from `errors.json`; the `windows` entries are used.
- The shell throws `new CaptureException(CaptureErrorKind.NoPermission | NothingSelected | CopyTimedOut)` when reading the selection fails, then calls `FixFailure.From`. Today it uses only `NothingSelected`. The administrator-window message is `Strings.AdminWindow` in the shell, shown as a tray balloon; the `windows` entry for `noPermission` in `errors.json` is not used.
- `AiException` (`Kind`: `AiErrorKind`, `Reason`, `Code`, `Next`) comes from the AI call. `Reason` is OpenRouter's text: show it as plain text only.

## OpenRouter client

- `IAiClient.FixAsync(apiKey, text, instruction, ModelChoice, ct)` returns `IAsyncEnumerable<string>` (answer pieces). Implemented by `OpenRouterClient(HttpClient, OpenRouterSettings?)`.
- `OpenRouterSettings`: `BaseUrl`, `Timeout` (60 s, whole request), `IdleTimeout` (20 s, no bytes).
- `ModelChoice(Id, Effort)`; `Effort` null sends no `reasoning` field. `ModelChoice.DefaultPrimary` / `DefaultBackup`.
- Tests fake the `HttpClient` handler; use `IAiClient` to fake the whole client.

## Prompt and text

- `PromptBuilder.SystemPrompt`, `PromptBuilder.Messages(text, instruction)`.
- `TextCleanup`: `Clean`, `SplitEdges` (returns `Edges(Lead, Core, Trail)`), `CleanIfSafe`, `StraightenQuotes`. `FixRunner` already calls these.

## Word diff

`WordDiff.Spans(old, new)` returns `DiffSpan(Kind, Text)` with `Kind` = `Same | Removed | Added`, tokens split into words and whitespace, adjacent equal kinds merged. `WordDiff.MaxHighlightLength` = 20,000 characters. It uses Myers' algorithm; Swift's `difference(from:)` on the Mac may choose a different minimal diff when there are ties. Above 2,000 edits the changed middle is one removed span and one added span.

## Commands

- `BuiltInCommands.All`, `BuiltInCommands.DefaultFor(builtInId)`.
- `Command(Id, Name, Instruction, ApplyInstantly, BuiltInId)` is a record (`with` to edit). JSON is the same shape as the Mac file.
- `CommandStore(directory)`: `Commands`, `Save`, `ResetToDefault`, `ImportFile(path)` (replaces the list), `ExportFile(path)`, `TrimInstruction(text)` (caps to `MaxInstructionLength` text elements). Import throws `CommandImportException` (`Kind`: `UnsupportedVersion`, `Empty`, `InvalidCommand`, `NotACommandFile`). Import refuses a file that leaves out a required field (`version`, `commands`, or a command's `id`, `name`, `instruction`, `applyInstantly`) or has a null one, as the shared cases require; a bad file gives a `CommandImportException`, never a crash. A missing `commands.json` starts from the built-ins; a broken one is moved to `commands.json.bad` and the built-ins are used. Saves are atomic (`StoredFile`).

## History

`HistoryStore(directory, IFileProtector, now?)` is the one store; the app and the tests use it. `Entries` (newest first), `Add(original, result, commandName)`, `Clear()`, `Search(query)` (matches the original and the result), `IsEnabled`. Entries older than 30 days are never returned, even while the app keeps running for weeks: they are dropped whenever `Entries` is read or `Search` runs, and removed from the file at the next `Add`. `Add` does nothing while `IsEnabled` is false.

The app passes `DpapiProtector`, so `history.json` is encrypted with DPAPI (Windows' per-user encryption) in `%LOCALAPPDATA%\FixMyWords`. That folder is open only to the current user, SYSTEM and Administrators (`PrivateFolder`). If the folder's permissions cannot be set, the app still starts and logs it. A history file that cannot be decrypted or read as JSON is moved to `history.json.bad` and history starts empty. The shell saves to history after a paste that worked, and after Copy on a refused paste; never after a refused paste on its own.

## Stored files

- `IFileProtector` (`Protect`, `Unprotect`) turns a file's bytes into what is stored on disk. `FileProtector.None` stores them as they are; the shell's `DpapiProtector` encrypts them for the signed-in user.
- `StoredFile.Write(path, text, protector)` writes `<path>.tmp`, then moves it over the file, so a crash never leaves half a file.
- `StoredFile.LoadJson<T>(path, protector, whenMissing, whenDamaged)`: a missing file gives `whenMissing()`; a file that cannot be decrypted or parsed is moved to `<path>.bad` and gives `whenDamaged()`; a file that cannot be opened just now is left alone and gives `whenDamaged()`.
- `StoredFile.LoadSettings<T>(path, protector, defaults, historyOff)` is `LoadJson` for settings: a damaged file gives `historyOff()`, and so does a missing file while `<path>.bad` exists. The shell's `settings.json` uses it, so a damaged settings file keeps history **off** on that launch and every later one, until the settings are saved again.

## Clipboard restore

`ClipboardRestore.Decide(savedFormats, sequenceAfterSet, sequenceNow)` returns `RestoreChoice`. After a paste the shell waits `ClipboardRestore.Wait` (600 ms), then: if the clipboard changed since the app set it (another app or the user copied), it is left alone; if the saved clipboard was marked secret (`ExcludeClipboardContentFromMonitorProcessing`, as password managers do), it is not put back and the result stays; otherwise the saved clipboard is restored.

## Catalogue and key test

`OpenRouterCatalogue(HttpClient, OpenRouterSettings?)`:

- `ModelsAsync()` returns `IReadOnlyList<CatalogueModel>` sorted by name (ordinal). `CatalogueModel`: `Id`, `Name`, `Efforts` (the thinking levels to offer), `DefaultEffort`, `CatalogueModel.AllEfforts`. `ThinkingOptions.For(catalogue, modelId, saved)` decides what the Settings thinking box offers and selects (keeping any saved level and offering "Not sent" plus all levels when the catalogue is empty or the model is unknown).
- `TestKeyAsync(apiKey)` returns normally for a working key. Otherwise it throws `AiException` (401, 402, 429; any other status is `Server`). A network failure surfaces as `HttpRequestException`, as on the Mac, where `FixFailure.From` gives "Something went wrong.".

## Differences from the Mac app (the Mac is the reference, ADR 0003)

- **Save button:** Settings has one Save button for the whole General tab, and with no key saved it stays disabled until a key is pasted. The Mac applies each setting as it is changed.
- **Look:** light colours only; the Windows panels do not follow the Windows dark theme.
- **Spaces around the result:** the Mac shows the New version with the spaces and line breaks the selection started and ended with, while its Changes column leaves them out. Windows leaves them out wherever the result is shown (both columns, the single box for long text, and the refused-paste panel); the Mac shows them everywhere except Changes. This is for display only; Replace and Copy still give the same text as the Mac, with those spaces kept.
- **Working text:** the review panel shows "Working…" next to the spinner while the fix runs; the Mac shows the spinner only. The Admiral asked for words saying it is working.
- **Refused-paste panel:** Windows has a Close button next to Copy; on the Mac only the ✕ in the header (or Esc) closes it.
- **Remove key and shortcut suggestions:** Windows has a Remove key button and a list of suggested shortcuts; the Mac has neither.

## Gaps against the Swift core (`Packages/FixMyWordsCore`), file by file

| Swift file | Status in C# |
| --- | --- |
| `AI/AIClient.swift`, `AI/OpenRouterClient.swift`, `AI/PromptBuilder.swift` | Ported. `OpenRouterClient.invalidate()` has no equivalent: the shell owns the `HttpClient`. |
| `Commands/*` | Ported. A broken `commands.json` is set aside and the built-ins are used, but not as on the Mac. The Mac renames it `commands.broken-<ISO time>.json`, so each broken file is kept, and shows an alert. Windows moves it to `commands.json.bad`, replacing any earlier `.bad` file, and shows no message. |
| `Diff/WordDiff.swift` | Ported with Myers' algorithm. **Known gap:** when several shortest diffs exist, Swift's `difference(from:)` can pick a different one. In 500 random tie-heavy inputs, 447 matched exactly; every one was equally short. The cause was not found: a literal port of the paper's algorithm, with and without common-prefix and common-suffix trimming, forward or reversed, did not match Swift on ties. |
| `History/HistoryStore.swift` | Ported to the core, and the app uses it with DPAPI encryption (see History). The on/off setting is in the shell's `settings.json`. The Mac sets the file to owner-only (0600); Windows encrypts the file and closes the folder to other users. |
| `Session/FixFailure.swift` | Ported; messages come from `errors.json` (`windows` entries). |
| `Session/FixSession.swift` | The retry and backup rules, clean-up, edges, no-changes, instant-apply and the diff limit are in `FixRunner`. The rest is in the shell, not the core: the panel (`PreviewForm`: streaming, review, failure, paste refused), Accept, Cancel, the paste and `copyResult` (`TrayApp`, `ClipboardService`). As on the Mac, history is saved after a paste that worked and after Copy. A refused paste pastes nothing, leaves the clipboard as it was and saves nothing; its panel offers Copy. |
| `AppSettings.swift` | Not in the core. The shell's `AppSettings` keeps the settings, including the main and backup model id and thinking level, in `settings.json`, encrypted like history. As on the Mac, a server-address override (`FIXMYWORDS_OPENROUTER_BASE_URL`) works only in debug builds; a release build ignores it (see below). The Mac's timeout and key-service overrides have no equivalent. |
| `Secrets/KeychainStore.swift` | Shell: Credential Manager. |
| `Text/TextAccess.swift`, `Text/SystemTextAccess.swift`, `Text/ClipboardSnapshot.swift` | Shell (`ClipboardService`, `UiaSelection`, `TargetInfo`): reading the selection, the paste with its focus check, and the clipboard save and restore. The core defines `CaptureException` and `SelectionLimit`. |

## In the shell, not the core

Hotkey (`HotkeyWindow`), reading the selection (`UiaSelection`, then a guarded Ctrl+C in `ClipboardService`), pasting and clipboard restore (`ClipboardService`), tray (`TrayApp`), panels (`PreviewForm`, `CommandPicker`), Settings, history, Credential Manager (`CredentialStore`), start at login (`StartupRegistration`), administrator-window detection (`ElevationCheck`).

**Reading the selection.** UI Automation is tried first in every app; there is no list of apps that skip it. The app falls back to the guarded Ctrl+C when UI Automation gives nothing, takes longer than 800 ms, or the selection is longer than 50,000 characters (`SelectionLimit`). UI Automation would cut a longer selection short without saying so, and the fix would then replace the whole selection. The Ctrl+C read has no length limit, as on the Mac.

## Windows app: choices worth knowing

- **Shortcuts are not in exported command files.** A command's own shortcut is saved with the settings on this PC (`settings.json`), not in the file that Export writes. Importing a file therefore never takes over a shortcut on another PC, and a shared file cannot claim a shortcut. After an import you set shortcuts again. This is intended.
- **Test server address.** In a debug build, `FIXMYWORDS_OPENROUTER_BASE_URL` points the app at a test server; a release build ignores it. Only https, or http to `localhost` / `127.0.0.1`, is accepted; anything else is ignored (`EndpointPolicy`, with tests). The API key is sent to this address, which is why plain http to another host is refused.
- **Shortcuts.** In Settings the main shortcut, and in the command editor each command's own shortcut, are recorded: click the box and press the keys (Backspace or Delete clears a command's shortcut; Esc leaves the box). The 12 safe shortcuts stay in a Suggestions list. A combination is refused, with a reason under the box, unless it has Ctrl or Alt, has no Windows key, is not Ctrl+Alt (AltGr), is not Ctrl+Shift+W, Alt+F4 or Ctrl+F4 (they close windows), uses an ordinary key, and has Shift with Ctrl or Alt unless the key is F1 to F24 (Ctrl+C is copy). The rules are `SafeShortcuts.Check`, and `Shortcut.TryParse` reads a stored label back. Number-pad keys work with Ctrl or Alt and with F-keys, but not with Shift (Windows turns Shift+NumPad1 into End). Labels show the key names as stored (for example Oemtilde), because the stored label is the format `TryParse` reads. The app's own hotkeys are switched off while a shortcut box has the focus. A stored shortcut that is not usable falls back to the first suggestion (main) or to none (a command) and is noted in the log.
- **First run.** With no key stored, the app opens Settings on the key box and sends nothing to the network until you save a key. The model list is fetched only once a key is stored.
- **One copy.** A second launch shows "Fix My Words is already running" and exits.
- **High DPI.** The app asks for per-monitor DPI awareness (version 2) through `ApplicationHighDpiMode` in the project file, applied at start-up by `ApplicationConfiguration.Initialize()`. Panels scale to the screen they open on.

- **Update check (off by default).** Settings has a "Check for new versions" box. When it is on, the app looks at the public GitHub releases list for `iHateCode/fix-my-words` at most once a day. It sends no key and no personal data, only a plain request with a fixed program name. If a newer Windows release exists, a tray balloon appears; clicking it opens the release page in the browser. Nothing is downloaded or installed. The app treats a release as a Windows release when its **tag or name contains "windows"** (for example tag `windows-v1.1.0`) and takes the version number from the tag. Drafts and pre-releases are ignored. A release without "windows" in its tag or name, such as a Mac release, is never offered. The scheme is in `UpdateCheck.cs`.
- **Copy diagnostics.** Settings has a "Copy diagnostics" button for bug reports. It copies the app version, Windows version, architecture, .NET version, the main and backup model, the server (OpenRouter, or the test server in a debug build), whether a key is stored (yes or no only) and the last 100 lines of the log. The key, your text, results and history are never included.

- **The log.** `%LOCALAPPDATA%\FixMyWords\log.txt` (Settings, "Open log folder") records each step, so a failure can be followed from the log alone. At 1 MB it moves to `log.old.txt`, replacing the last one. A line is `date time  LEVEL  run  where  what`. LEVEL is INFO (a normal step), NOTE (a refusal, a fallback, a cancel) or ERROR. `run` is a 6-character id shared by every line of one fix, so lines can be grouped; lines outside a fix show `------`. It logs startup and exit (app, Windows, .NET, architecture, whether a key is stored), hotkey registration (shortcut labels), each fix (shortcut or command id, the target's process name, how the text was read and its length, model id and thinking level, request sent, first text, finished with milliseconds, characters out and whether the main or the backup model answered, cancel, error kind and HTTP code), the review panel (Replace, Copy, Discard), the paste result and the clipboard restore, and Settings (Save, Test key, model list count and time, key removed, shortcut changed). It never holds your text, the result, the key, a prompt or an exception message: only fixed labels, numbers, enum and type names, process names and model ids. A model id is written only when it looks like one (`provider/name`, no spaces, at most 64 characters, not starting with `sk-`); anything else typed into a model box is written as `(custom)`, and an empty box as `(default)`. The same rule applies to Copy diagnostics. The log has no setting to switch it off. Known limit: a window opened from the tray menu while the command picker is up writes its lines with that fix's run id (the picker runs a nested message loop). The example below is shortened: a real fix also writes `fix run started`, `request stream ended`, `paste sent history=...` and a final `fix done`. Example of one fix:

  ```
  2026-12-04 10:15:02.118  INFO   a3f09c  fix      main shortcut pressed target=notepad
  2026-12-04 10:15:02.341  INFO   a3f09c  read     via=UIAutomation chars=212
  2026-12-04 10:15:03.870  INFO   a3f09c  fix      command picked command=5c1b...
  2026-12-04 10:15:03.902  INFO   a3f09c  request  sent model=example/model effort=low chars=212
  2026-12-04 10:15:04.710  INFO   a3f09c  request  first text ms=808
  2026-12-04 10:15:05.020  INFO   a3f09c  fix      finished status=Review ms=1118 charsOut=219 answered=main
  2026-12-04 10:15:07.400  INFO   a3f09c  review   Replace pressed
  2026-12-04 10:15:07.560  INFO   a3f09c  paste    Ctrl+V sent=All
  2026-12-04 10:15:07.760  INFO   a3f09c  clipboard restored after paste
  ```
- **Privacy: what the copy fallback can leak.** When the app has to copy the selection with Ctrl+C, the other app puts your text on the clipboard without the markers that ask Windows to keep it out of clipboard history (Win+V) and cloud clipboard sync. Fix My Words then deletes that item from clipboard history when Windows allows it. This is best effort: it may fail, and it cannot recall anything cloud clipboard sync has already sent to your other devices. If that matters, turn off clipboard history or cloud sync in Windows Settings. The text the app itself puts on the clipboard carries the markers.
- **Which app wrote the copied text.** After the Ctrl+C, the app takes any change to the clipboard as the selection. It does not refuse a change made by another process, because some apps (browsers, UWP apps, remote desktop) write the clipboard from a different process from the window that has the focus. So a clipboard manager or another app that writes at the same moment could have its text taken as the selection. When the clipboard's owner is not the target window's process, the log records both process names (never the text), so PC tests can show whether a stricter check is safe.

### Uninstalling

The uninstaller asks whether to delete your settings, commands and history in `%LOCALAPPDATA%\FixMyWords` and your OpenRouter key in Windows Credential Manager. The default answer is No, and a silent uninstall keeps them. To delete them, it runs `FixMyWords.exe --remove-key` for the key, then deletes the folder. You can also remove the key at any time with **Remove key** in Settings. None of this has been tried on a PC.

## Tests

297 core tests passed on a Mac on 2026-12-08. `SharedCasesTests` runs every file in `shared/tests/` against the core: word diff, clean-up, AI streams, sessions (through `FixRunner`), command files and history. Each test also checks a minimum number of cases ran, so an emptied file fails. The shell has no tests and has never run.


## Testing on Windows

Two small tools live in `tools/`. Both are in `FixMyWords.sln`.

### FakeOpenRouter (runs on Mac or Windows)

```sh
dotnet run --project windows/tools/FakeOpenRouter -- --port 5099 --case normal
```

Serves the recorded answers in `shared/tests/ai-streams.json`, the same ones the shared unit tests use, at `http://127.0.0.1:5099/api/v1`. Options: `--case <id>` (the default reply), `--delay-ms <n>` (pause between stream lines, to watch streaming), `--cases <path>`.

- `POST /api/v1/chat/completions` replays a case. A request header `X-Fake-Case: http-429` picks another case for that request. Case ids: `GET /cases` (for example `normal`, `mid-stream-error`, `http-401`, `http-402`, `http-429`, `empty-answer`, `finish-length`).
- `GET /api/v1/models` returns two models. `GET /api/v1/key` returns 200 for `Bearer sk-or-uitest` and 401 for any other key.
- `GET /requests` lists what was asked (model, `reasoning.effort`, instruction, text); `DELETE /requests` clears it. Like the Mac `StubOpenRouter`, this shows which model was called.
- The stream is fixed by the case; the answer does not depend on the text sent. `normal` always answers "They're going".

Checked with curl on a Mac: stream, an HTTP 429 case, the key check, the model list and the request log.

### Pointing the app at it

Build the app in Debug, then set `FIXMYWORDS_OPENROUTER_BASE_URL` before starting it, for example `http://127.0.0.1:5099/api/v1/`. A release build ignores the variable. The debug app uses it for fixes, the model list and the key test, and shows "(test server)" in the tray tooltip and the address in the copied diagnostics. Only https, or http to `localhost` / `127.0.0.1`, is accepted; anything else is ignored and the app uses OpenRouter. (`EndpointPolicy` in the core has the tests, including that the override is ignored when not allowed.) In FakeOpenRouter the key `sk-or-uitest` passes the key test.
