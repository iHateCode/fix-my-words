# shared/

Files that both the Mac app (Swift) and the future Windows app (C#) load. A change to a prompt, a command or an error message is made once, here. Each app has a test that checks the copy it loads matches these files.

| File | What it is | Loaded by | Format |
| --- | --- | --- | --- |
| `system-prompt.txt` | The system prompt sent with every request | Each app's prompt builder | Plain UTF-8 text, no trailing newline |
| `commands.json` | The five built-in commands, with their fixed ids | Each app's built-in command list | JSON, same shape as the command file (`version`, `commands`) |
| `errors.json` | One row per error kind: the message and the button | Each app's failure message code | JSON |
| `tests/` | Shared test cases: input, expected output, one-line reason | Each app's unit tests | JSON |

Only `README.md` exists so far. The other files are added piece by piece.
