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

## Windows app: choices worth knowing

- **Shortcuts are not in exported command files.** A command's own shortcut is saved with the settings on this PC (`settings.json`), not in the file that Export writes. Importing a file therefore never takes over a shortcut on another PC, and a shared file cannot claim a shortcut. After an import you set shortcuts again. This is intended.
- **Test server address.** `FIXMYWORDS_OPENROUTER_BASE_URL` points the app at a test server. Only https, or http to `localhost` / `127.0.0.1`, is accepted; anything else is ignored (`EndpointPolicy`, with tests). The API key is sent to this address, which is why plain http to another host is refused.
- **Safe shortcuts.** The list the app offers, and the rules behind it (no Windows key, no Ctrl+Alt, nothing that closes a browser window), are in `SafeShortcuts`, with tests.
- **First run.** With no key stored, the app opens Settings on the key box and sends nothing to the network until a key exists. The model list is fetched only once a key is stored.
- **One copy.** A second launch shows "Fix My Words is already running" and exits.
- **High DPI.** The app manifest asks for per-monitor DPI awareness (version 2). Panels scale to the screen they open on.
