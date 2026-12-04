# Windows app: core library

## Status (2026-12-04)

**What exists.** A cross-platform C# core library and its tests (`windows/src/FixMyWords.Core`, `windows/tests`), the shared data files and test cases in `shared/`, and three decision records (`docs/adr/0003` to `0005`). The WinForms shell is built on a separate branch and is not part of this folder on this branch.

**What has never been built or run on Windows.** Everything Windows-specific: the shell, the tray icon, the hotkey, reading the selection, pasting, Credential Manager, the encrypted history, start at login. The core compiled and its tests passed on a Mac (86 at the last run); the work after that was committed without any build or test. The shared test cases are not yet run against the core. The Mac app's Stage 0 change (loading files from `shared/`) was never built in a real Mac app either, because the machine had no Xcode.

**The first five things to check on a real PC:**

1. **It builds and starts.** Build the solution, start the app, and see the tray icon. Check that the default shortcut registers and that a clashing shortcut gives the "in use" message.
2. **A whole fix works in Notepad.** Save a key (Credential Manager), use Test key, select text, press the shortcut, pick Proofread, accept, and see the text replaced. Look at the clipboard afterwards: it must be back as it was.
3. **Reading the selection in the apps the README names.** Word, Outlook and Teams first, then Chrome, Edge, Slack and VS Code. For each: does the UI Automation read return the right text, and does the guarded Ctrl+C fallback run when it does not?
4. **Paste safety.** Does focus return to the right window with the selection still selected? Is nothing typed if a modifier key is held when the shortcut is pressed? Does moving to another window before accepting give "Copy" instead of a paste? Does Win+V clipboard history keep the captured text?
5. **Administrator windows, and stored data.** Select text in an elevated window and check the app says so instead of failing silently. Then open `history.json` as another Windows user: it must not be readable. Check start at login in the registry and that turning it off removes it.

---

`src/FixMyWords.Core` is the cross-platform C# core (net10.0). It holds everything that is not Windows-specific: prompt, commands, errors, the OpenRouter client, the retry rules, text clean-up, the word diff, command import/export and history. The WinForms shell (tray, hotkey, reading and pasting text, panels, Credential Manager) is built on top of it and is not in this folder yet.

```sh
dotnet test windows/FixMyWords.sln     # 86 tests at the last run, no network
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

## Catalogue and key test

`OpenRouterCatalogue(HttpClient, OpenRouterSettings?)`:

- `ModelsAsync()` returns `IReadOnlyList<CatalogueModel>` sorted by name (ordinal). `CatalogueModel`: `Id`, `Name`, `Efforts` (the thinking levels to offer), `DefaultEffort`, `CatalogueModel.AllEfforts`.
- `TestKeyAsync(apiKey)` returns normally for a working key. Otherwise it throws `AiException` (401, 402, 429; any other status is `Server`). A network failure surfaces as `HttpRequestException`, as on the Mac, where `FixFailure.From` gives "Something went wrong.".

## Gaps against the Swift core (`Packages/FixMyWordsCore`), file by file

| Swift file | Status in C# |
| --- | --- |
| `AI/AIClient.swift`, `AI/OpenRouterClient.swift`, `AI/PromptBuilder.swift` | Ported. `OpenRouterClient.invalidate()` has no equivalent: the shell owns the `HttpClient`. |
| `Commands/*` | Ported. The Mac app sets a broken `commands.json` aside; the Windows core only falls back to the built-ins and leaves the broken file where it is (the shell may rename it). |
| `Diff/WordDiff.swift` | Ported with Myers' algorithm. **Known gap:** when several shortest diffs exist, Swift's `difference(from:)` can pick a different one. In 500 random tie-heavy inputs, 447 matched exactly; every one was equally short. The cause was not found: a literal port of the paper's algorithm, with and without common-prefix and common-suffix trimming, forward or reversed, did not match Swift on ties. |
| `History/HistoryStore.swift` | Ported. `IsEnabled` is not saved by the core (Mac: `UserDefaults` key `historyEnabled`); the shell saves it. The Mac sets the file to owner-only (0600); Windows relies on a per-user folder. |
| `Session/FixFailure.swift` | Ported; messages come from `errors.json` (`windows` entries). |
| `Session/FixSession.swift` | The retry and backup rules, clean-up, edges, no-changes, instant-apply and the diff limit are in `FixRunner`. **Not ported (shell work):** the state machine for the panel (streaming, review, pasteRefused, done), `Accept`, the paste itself, the paste-refused path, `copyResult`, Cancel. The shell must call `HistoryStore.Add` after a successful paste and after Copy, as the Mac does. A paste-refused result must not be added to history. |
| `AppSettings.swift` | Not ported: it is `UserDefaults` storage. The shell must store the main and backup model id and thinking level (a model with no thinking setting is `Effort = null`; missing means "use `ModelChoice.DefaultPrimary` / `DefaultBackup`"). The Mac's debug-only overrides for the server address, the timeout and the key service have no equivalent. |
| `Secrets/KeychainStore.swift` | Shell: Credential Manager. |
| `Text/TextAccess.swift`, `Text/SystemTextAccess.swift`, `Text/ClipboardSnapshot.swift` | Shell: reading the selection, the paste with its focus check, and the clipboard save and restore. The core only defines `CaptureException` for the errors. |

## Not in the core yet

Hotkey, reading and pasting, clipboard handling, tray, panels, settings, Credential Manager, start at login, administrator-window detection.

## Windows app: choices worth knowing

- **Shortcuts are not in exported command files.** A command's own shortcut is saved with the settings on this PC (`settings.json`), not in the file that Export writes. Importing a file therefore never takes over a shortcut on another PC, and a shared file cannot claim a shortcut. After an import you set shortcuts again. This is intended.
- **Test server address.** `FIXMYWORDS_OPENROUTER_BASE_URL` points the app at a test server. Only https, or http to `localhost` / `127.0.0.1`, is accepted; anything else is ignored (`EndpointPolicy`, with tests). The API key is sent to this address, which is why plain http to another host is refused.
- **Safe shortcuts.** The list the app offers, and the rules behind it (no Windows key, no Ctrl+Alt, nothing that closes a browser window), are in `SafeShortcuts`, with tests.
- **First run.** With no key stored, the app opens Settings on the key box and sends nothing to the network until a key exists. The model list is fetched only once a key is stored.
- **One copy.** A second launch shows "Fix My Words is already running" and exits.
- **High DPI.** The app manifest asks for per-monitor DPI awareness (version 2). Panels scale to the screen they open on.

- **Update check (off by default).** Settings has a "Check for new versions" box. When it is on, the app looks at the public GitHub releases list for `iHateCode/fix-my-words` at most once a day. It sends no key and no personal data, only a plain request with a fixed program name. If a newer Windows release exists, a tray balloon appears; clicking it opens the release page in the browser. Nothing is downloaded or installed. The app treats a release as a Windows release when its **tag or name contains "windows"** (for example tag `windows-v1.1.0`) and takes the version number from the tag. Drafts and pre-releases are ignored. A release without "windows" in its tag or name, such as a Mac release, is never offered. The scheme is in `UpdateCheck.cs`.
- **Copy diagnostics.** Settings has a "Copy diagnostics" button for bug reports. It copies the app version, Windows version, architecture, .NET version, the main and backup model, whether a key is stored (yes or no only) and the last 20 lines of the log. The log holds errors only (type names and codes). The key, your text, results and history are never included.

### Uninstalling

The uninstaller does not remove your OpenRouter key from Windows Credential Manager. Before you uninstall, open Settings and press **Remove key**. It asks first, then deletes the key. Your history and commands in `%LOCALAPPDATA%\FixMyWords` are also left behind; delete that folder if you want them gone.

## Tests

The tests were last run at 86 passing. After that, no build or test was run (the Admiral's instruction). The shared cases in `shared/tests/` are not yet run against the C# core: that test class was not written.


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

### Pointing the app at it

Set `FIXMYWORDS_OPENROUTER_BASE_URL` before starting the app, for example `http://127.0.0.1:5099/api/v1/`. The Windows app uses it for fixes, the model list and the key test. Only https, or http to `localhost` / `127.0.0.1`, is accepted; anything else is ignored and the app uses OpenRouter. (This replaced the gap noted earlier: the shell now reads the variable, and `EndpointPolicy` in the core has the tests.) In FakeOpenRouter the key `sk-or-uitest` passes the key test.
