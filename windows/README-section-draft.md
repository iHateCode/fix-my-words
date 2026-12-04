<!-- DRAFT for the main README.md. Needs the Admiral's sign-off; do not paste in before the Windows app is verified on a real PC.
     Facts marked [unverified] have not been tested on Windows yet (plan section 4, spikes S1 to S4). -->

## Windows

Fix My Words also has a Windows version, built separately from the Mac app. It does the same job: select text in another app, press a shortcut, pick a command, check the changes, paste the new version back. The commands, the system prompt and the messages are shared with the Mac app.

**Status: early, not released.** There is no download yet and the build is not signed, so Windows shows "Windows protected your PC" and you must choose "Run anyway". [unverified: how it behaves in Word, Outlook, Teams, Chrome, Edge, Slack, Notepad and VS Code]

### What you need

- Windows 10 (version 2004 or later) or Windows 11, on x64 or ARM64.
- The .NET 10 Desktop Runtime, unless you use the self-contained build.
- An [OpenRouter](https://openrouter.ai) account and API key with credit, as on the Mac.

### Differences from the Mac app

- **Shortcut:** Ctrl+Shift+Space by default, not ⌘⇧W. You choose another from a short list in Settings. The list avoids Ctrl+Alt (it is AltGr on many keyboards) and the Windows key.
- **Your key** is stored in Windows Credential Manager, on this PC only.
- **Your commands and History** are kept in your user profile folder. [unverified: that only your user can read it]
- **Administrator windows:** Windows blocks input into a program running as administrator. Fix My Words tells you when the window in front is one, and does not paste. [unverified]
- **Clipboard:** it saves your clipboard before it copies or pastes and puts it back afterwards. In Chrome, Edge, Teams, Slack and VS Code it copies your selection with Ctrl+C, so that text can appear in Windows clipboard history (Win+V) and, if you turned on cloud clipboard, sync to your other devices. [unverified: plan section 4 lists a possible fix]
- **Work PCs:** company security or app-blocking software may stop it from working, and your company may not allow sending work text to an outside AI service. Check first.

### Install

Build it from source with the .NET 10 SDK:

```sh
dotnet build windows/FixMyWords.sln --configuration Release
```

To make zip files (unsigned), run `windows/scripts/publish.ps1`. It makes one zip per architecture, framework-dependent (about 6.5 MB) and self-contained (about 50 MB). The same zips are built by the Windows workflow on GitHub as build artifacts.

### Limits

- Windows only for this version of the app; the interface is in English only.
- OpenRouter only.
- Over 20,000 characters, the panel shows the result without highlighted changes, as on the Mac.

More for contributors, including how to test with a fake OpenRouter server, is in [windows/README.md](windows/README.md).
