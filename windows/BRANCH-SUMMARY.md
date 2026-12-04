# Branch summary: Windows support, compared with main

For a future pull request. Written 2026-12-04. About 100 files, 20,500 lines added, 45 removed.

## What was added

**Mac (Stage 0: shared files).** The Mac app's behaviour is meant to stay the same. Only where the prompt, the built-in commands and the error messages are loaded from changes: they now come from the `shared/` folder (`system-prompt.txt`, `commands.json`, `errors.json`), and the Swift package reads them through `SharedResources.swift`. The Swift files for the prompt builder, built-in commands and fix failures changed to match. New Swift tests read the shared test cases in `shared/tests/` (AI streams, text clean-up, command files, history, session). Three decision records in `docs/adr/` (0003 to 0005) explain the two-app layout and the Windows choices.

**Windows.**
- Core library, `windows/src/FixMyWords.Core` (net10.0, works on any system): prompt, commands, error table, OpenRouter client and model list, retry rules, text clean-up, word diff, command import and export, safe shortcut list, test-server address rules. Tests in `windows/tests`.
- App, `windows/src/FixMyWords.Windows` (WinForms tray app): hotkey, reading the selection (UI Automation, then a guarded Ctrl+C), pasting, clipboard restore, streaming preview with word changes, command picker and editor, history (encrypted per user), Settings, Credential Manager key with Test key and Remove key, start at login, administrator-window warning, one copy only, high-DPI, keyboard and screen-reader support, proxy and TLS messages, errors-only log, About box, optional daily update check, Copy diagnostics.
- Tools, `windows/tools`: a fake OpenRouter server for testing and a small test pad window.
- Packaging: four publish profiles (x64 and arm64, framework-dependent and self-contained) and `windows/scripts/publish.ps1`.
- Installer: a per-user Inno Setup script, `windows/installer/FixMyWords.iss`.
- Workflow: `.github/workflows/windows.yml` (build and test, optional package job).
- Other: `THIRD_PARTY_NOTICES.md` gained the .NET and Windows Forms notices; `.gitignore` updated; `windows/README.md` documents all of it.

## What was built or tested

- Before 08:18 on 2026-12-04: the core library and its tests were built and run on a Mac (117 tests passed at the last run). The WinForms app also compiled on a Mac (it can compile there but not run) up to the commit just before the accessibility, proxy, log and About work.
- Never built or run: everything committed after that point (accessibility, proxy messages, log, About box, merges of the core and test branches, Remove key, update check, Copy diagnostics, solution entries for the tools, and all documents written since). Those were checked by reading only.
- Never run on Windows at all: the whole app. Not tried: the installer, the publish script and profiles, the CI workflow, the fake server and test pad together with the app.
- The shared test cases were written but the Windows core and the Swift tests were not all run against them. The Mac app's Stage 0 change was never built in the real Mac app, because the machine had no Xcode. The Mac UI tests were not run.

## Known differences from the Mac

- **Word diff ties.** When several equally short diffs exist, the Windows core and the Mac's Swift diff can choose differently. In 500 random inputs full of ties, 447 matched exactly, and every difference was equally short. The cause is not found. Results are correct, but highlighting can differ in rare cases.
- A command's own shortcut is stored with the settings on that PC, not in exported command files.
- Windows offers a fixed list of safe shortcuts rather than free choice.
- The update check, Copy diagnostics, Remove key and the test-server address setting are Windows-only.

## First checks on a real Windows PC

1. Build the solution, run the tests, start the app and see the tray icon. Check the default shortcut registers and a clashing one shows the "in use" message.
2. Whole fix in Notepad: save a key, Test key, select text, press the shortcut, pick Proofread, accept. The clipboard must be back as it was. Check the Settings window layout (controls were moved without being seen).
3. Reading the selection in Word, Outlook, Teams, then Chrome, Edge, Slack and VS Code, including the Ctrl+C fallback.
4. Paste safety: focus returns to the right window; nothing typed with a modifier held; moving away before accepting gives Copy, not a paste; Win+V history does not keep the captured text.
5. Elevated windows give a clear message. `history.json` is unreadable to another Windows user. Start at login adds and removes its registry entry.
6. Behind a company proxy or TLS inspection, the proxy or TLS message appears. Remove key deletes the Credential Manager entry. Copy diagnostics holds no key or text.
7. Run the fake server and test pad with the `FIXMYWORDS_OPENROUTER_BASE_URL` setting. Run the installer, uninstall, and the publish script. Create a release tagged with "windows" in the name and check the update balloon.
8. On the Mac: build the app in Xcode and run the unit tests, to prove Stage 0 changed nothing.
