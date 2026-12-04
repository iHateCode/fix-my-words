# Windows: per-user install, normal trust level, secrets in Credential Manager, history encrypted per user

This is the Windows twin of ADR 0001. The app installs for one user and needs no administrator rights. It runs at normal trust level and does not ask for UI Access. It is not sandboxed and is not distributed through the Microsoft Store. The app's job is to read and paste into other apps, and a higher-trust or packaged app would change what it can reach.

Storage follows the Mac promises:

- **The OpenRouter key** is kept in Windows Credential Manager, stored for this PC only. The core library never stores the key; the shell passes it in on each call.
- **History and commands** are kept in the user's own application-data folder. The history and settings files are encrypted so that only the signed-in Windows user can read them, and the folder is open only to that user, SYSTEM and Administrators. A file that cannot be decrypted is set aside, never replaced by plain text; a damaged settings file keeps history off on every launch until the settings are saved again. The Mac sets the file to owner-only; that call gives no protection on Windows, so the encryption stands in for it.
- **Start at login** is a per-user entry in the registry.

## Consequences

- Windows blocks input into windows running at a higher trust level. The app cannot read or paste there. It must detect such a window and tell the user. Running the app as administrator, or using UI Access, would lift the limit but is not done: both cost an elevation prompt or an installer that needs administrator rights.
- Not using the Store means the Windows trust warning applies. An unsigned build shows "Windows protected your PC", and Smart App Control can block it on new Windows 11 PCs. Signing is not done yet. A signed build still shows the warning until it builds reputation, which can take weeks.
- A Store package could not use the registry start-at-login entry, so the Store would change code, not only packaging.
- Credential Manager limits a stored value to 2,560 bytes. An OpenRouter key is far smaller.
- Work PCs may block the app: app allow-lists, security tools that treat injected keystrokes as a keylogger, and rules against sending work text to an outside AI service. Who the Windows users are is not known.

## Not verified

- Nothing has run on Windows, including the Credential Manager calls, the history encryption and the registry entry.
- The signing route and cost are not settled. An individual may not be able to enrol in the cheapest signing service in every country; this was not checked.
- Whether the hotkey and the paste work against administrator windows, and what the app shows there, is untested.
- Whether encrypted history survives a Windows account change or a profile move has not been looked at.
