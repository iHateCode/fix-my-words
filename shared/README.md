# shared/

Files that both the Mac app (Swift) and the Windows app (C#, in `windows/`) load. A change to a prompt, a command or an error message is made once, here. Each app has a test that checks the copy it loads matches these files.

| File | What it is | Loaded by | Format |
| --- | --- | --- | --- |
| `system-prompt.txt` | The system prompt sent with every request | Each app's prompt builder | Plain UTF-8 text, no trailing newline |
| `commands.json` | The five built-in commands, with their fixed ids | Each app's built-in command list | JSON, same shape as the command file (`version`, `commands`) |
| `errors.json` | One row per error kind: the message and the button | Each app's failure message code | JSON, see below |
| `tests/` | Shared test cases: input, expected output, one-line reason | Each app's unit tests | JSON |

`tests/` has its own README, which also says which diff method both apps must copy.

## How the Swift package loads these files

A Swift package can only bundle files inside its own folder, so it cannot read `shared/` directly. The choice: **a committed copy inside the package, guarded by a test.**

- The copy lives in `Packages/FixMyWordsCore/Sources/FixMyWordsCore/Resources/` under the same file name, and is declared as a `.copy` resource in `Package.swift`.
- `SharedResources` (`Sources/FixMyWordsCore/SharedResources.swift`) reads a bundled file with `Bundle.module`.
- `Tests/FixMyWordsCoreTests/SharedFilesTests.swift` finds this folder from `#filePath` (the `sharedFolder` constant) and checks that what the app loads equals the file here. Tests that need a shared file can reuse `sharedFolder`.
- When you change a file here, copy it over the package copy in the same commit. The test fails if you forget.

A symlink was not used: the Mac app build goes through Xcode, and a symlinked resource may be bundled as a dangling link.

## `errors.json`

`errors` is a list of rows. Each row has a `kind`, a `covers` list (the Mac error cases it stands for, as a guide for the Windows app), and either `message` and `action`, or a `perSystem` map with a `message` and `action` for each of `mac` and `windows`.

- `action` is one of the names under `actions`, or `null` for no button (the panel then closes after 2 seconds).
- `messageWithReason` is used instead of `message` when the error carries a reason; `{reason}` is replaced by that text.
- Only the `noPermission` row differs per system. The `mac` text is today's Mac message. The `windows` text is a first draft written for this file, not yet shown in any app: the Windows work should confirm or change it.
