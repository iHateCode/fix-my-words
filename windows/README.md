# Windows app: core library

`src/FixMyWords.Core` is the cross-platform C# core (net10.0). It holds everything that is not Windows-specific: prompt, commands, errors, the OpenRouter client, the retry rules, text clean-up, the word diff, command import/export and history. The WinForms shell (tray, hotkey, reading and pasting text, panels, Credential Manager) is built on top of it and is not in this folder yet.

```sh
dotnet test windows/FixMyWords.sln     # 76 tests, no network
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
- The shell throws `new CaptureException(CaptureErrorKind.NoPermission | NothingSelected | CopyTimedOut)` when reading the selection fails, then calls `FixFailure.From`.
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
- `CommandStore(directory)`: `Commands`, `Save`, `ResetToDefault`, `ImportFile(path)` (replaces the list), `ExportFile(path)`. Import throws `CommandImportException` (`Kind`: `UnsupportedVersion`, `Empty`, `InvalidCommand`, `NotACommandFile`). A missing or broken `commands.json` starts from the built-ins.

## History

`HistoryStore(directory)`: `Entries` (newest first), `Add(original, result, commandName)`, `Clear()`, `Search(query)`, `IsEnabled` (not saved by the core; the shell remembers it). Entries older than 30 days are removed when the store opens and on each `Add`. Plain JSON in `history.json`, no keys. Use a per-user folder such as `%LOCALAPPDATA%\FixMyWords`.

## Not in the core yet

Hotkey, reading and pasting, clipboard handling, tray, panels, settings, Credential Manager, start at login, administrator-window detection, the model list fetch (`/models`) and the Test key call.

## Testing on Windows

Two small tools live in `tools/`. They are not in `FixMyWords.sln` yet (add them with `dotnet sln add` once the shell work has settled).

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

### Pointing the app at it: a gap

`OpenRouterSettings.BaseUrl` exists in the core, but nothing sets it. `CoreFixEngine` (shell) builds `new OpenRouterClient(http)` and the model list and Test key calls use default settings, so the shell always talks to `https://openrouter.ai/api/v1/`. **There is no override today.** Plain `http` on a loopback address cannot be redirected with the hosts file, because the app uses HTTPS. The smallest fix, not made here because the core and shell belong to others: read an environment variable such as `FIXMYWORDS_OPENROUTER_BASE_URL` where `OpenRouterSettings` is created, and pass the settings to `OpenRouterClient` and `OpenRouterCatalogue`. Until then FakeOpenRouter is usable only from tests that build their own `OpenRouterClient` with `new OpenRouterSettings { BaseUrl = new("http://127.0.0.1:5099/api/v1/") }`.

### TestPad (Windows only; builds on any OS)

```sh
dotnet build windows/tools/TestPad        # run on Windows: TestPad.exe --text "teh cat"
```

The twin of the Mac `TestPad`: a plain multi-line text box to fix text in. "Pad" (automation id `pad1`) and "Second pad" (`pad2`, somewhere to move focus for the paste guard test). `--text "..."` fills Pad; `--bottom-gap 40` lifts Pad that many pixels above the bottom of the work area (panel placement near the screen edge). Only built, not run: this Mac cannot run WinForms. The Mac "Copy-only pad" (a box that hides its selection from accessibility, so the app must use the Ctrl+C fallback) has no twin yet.

### Manual test checklist

Sources: plan section 4 (the hard Windows problems) and Stage 5. Use a real PC; GitHub's Windows runners have no Word or Outlook. For each app: select a sentence, press the shortcut, pick Proofread, press Return to paste. Note: read OK, text correct, paste replaced the selection, time taken.

**Apps** (the scouts' lists combined): Word, Outlook, Teams, Chrome, Edge, Slack, Notepad, VS Code.

- [ ] Read: with the selection read through UI Automation, and again with the guarded Ctrl+C fallback.
- [ ] Chrome and Edge: the first read may come back empty (UIA wakes the page's accessibility). Try it twice and note both.
- [ ] Paste back replaces the selection. If the app clears the selection when focus leaves, the fix must not end up next to the original (S4).
- [ ] Held keys: hold Shift while pressing the shortcut. The app must not paste or copy with stray keys down.
- [ ] Shortcut already in use by another app: the app says so. The default shortcut does not clash in Chrome or Edge (Ctrl+Shift+W closes the window there). Ctrl+Alt combinations: type @, € and { on a European keyboard layout.
- [ ] Panel appears next to the caret; try an app that reports no caret (falls back to the mouse position). Try Pad near the bottom edge (`--bottom-gap`).
- [ ] **Administrator window:** run Notepad as administrator, select text, press the shortcut. The app must say it cannot reach that window. It must not fail silently. Does the shortcut fire at all?
- [ ] **Clipboard restore:** put text and an image on the clipboard, do a fix, check both are back. Do a fix with another app changing the clipboard during the fix: the app must not overwrite that.
- [ ] **Win+V clipboard history (the leak):** turn on clipboard history (and cloud sync if possible). Fix text in Chrome, Edge, Teams, Slack, VS Code (they receive Ctrl+C). Open Win+V: is the original selection there? Is the pasted result there? Record which; the README privacy text must match.
- [ ] Missing key, wrong key and no credit show their messages and buttons (use FakeOpenRouter cases once the base URL can be set).
- [ ] Apply instantly pastes without review. "No changes needed." closes the panel.
- [ ] History: entries older than 30 days are gone after the next save; Clear deletes all; the history folder is readable only by the user.
- [ ] Start at login on and off; Pause turns off the shortcut.
- [ ] Work PC (gate question): does company software block the app or the key injection?

### Building the installer

`installer/FixMyWords.iss` is an [Inno Setup](https://jrsoftware.org/isinfo.php) 6.3+ script for a per-user install: no administrator prompt, installs to `%LOCALAPPDATA%\Programs\FixMyWords`, adds a Start menu shortcut and an unticked "Start when I sign in" box (the same `HKCU\...\Run` value `FixMyWords` the app's Settings uses). The uninstaller removes that Run value and asks whether to delete `%LOCALAPPDATA%\FixMyWords` (settings, commands, history; default No, never in a silent uninstall). It does not remove the key in Credential Manager. One installer carries the win-x64 and win-arm64 self-contained builds and picks by the PC's architecture. Unsigned.

```powershell
# 1. publish both self-contained builds
foreach ($arch in 'x64', 'arm64') {
  dotnet publish windows/src/FixMyWords.Windows/FixMyWords.Windows.csproj `
    "-p:PublishProfileFullPath=$PWD/windows/publish/win-$arch-self-contained.pubxml" `
    -o "artifacts/stage/win-$arch-self-contained"
}
# 2. build the installer into artifacts/installer
iscc windows\installer\FixMyWords.iss /DAppVersion=0.1.0 `
  /DSourceX64=artifacts\stage\win-x64-self-contained /DSourceArm64=artifacts\stage\win-arm64-self-contained `
  /DOutDir=artifacts\installer
```

The `installer` job in `.github/workflows/windows.yml` does the same on `windows-latest` after the `package` job; it may fail without failing the run. **Not built or tested yet**: the script has never been compiled.
