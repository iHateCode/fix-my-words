# shared/

Files that both the Mac app (Swift) and the future Windows app (C#) load. A change to a prompt, a command or an error message is made once, here. Each app has a test that checks the copy it loads matches these files.

| File | What it is | Loaded by | Format |
| --- | --- | --- | --- |
| `system-prompt.txt` | The system prompt sent with every request | Each app's prompt builder | Plain UTF-8 text, no trailing newline |
| `commands.json` | The five built-in commands, with their fixed ids | Each app's built-in command list | JSON, same shape as the command file (`version`, `commands`) |
| `errors.json` | One row per error kind: the message and the button | Each app's failure message code | JSON |
| `tests/` | Shared test cases: input, expected output, one-line reason | Each app's unit tests | JSON |

Only `README.md`, `system-prompt.txt` and `commands.json` exist so far. The other files are added piece by piece.

## How the Swift package loads these files

A Swift package can only bundle files inside its own folder, so it cannot read `shared/` directly. The choice: **a committed copy inside the package, guarded by a test.**

- The copy lives in `Packages/FixMyWordsCore/Sources/FixMyWordsCore/Resources/` under the same file name, and is declared as a `.copy` resource in `Package.swift`.
- `SharedResources` (`Sources/FixMyWordsCore/SharedResources.swift`) reads a bundled file with `Bundle.module`.
- `Tests/FixMyWordsCoreTests/SharedFilesTests.swift` finds this folder from `#filePath` (the `sharedFolder` constant) and checks that what the app loads equals the file here. Tests that need a shared file can reuse `sharedFolder`.
- When you change a file here, copy it over the package copy in the same commit. The test fails if you forget.

A symlink was not used: the Mac app build goes through Xcode, and a symlinked resource may be bundled as a dangling link.
