<p align="center"><img src="docs/images/icon-256.png" width="128" height="128" alt="Fix My Words app icon: a page with one highlighted word and a swap badge"></p>

# Fix My Words

**Fix your writing in other Mac apps with one shortcut.**

Fix My Words is a small macOS menu bar app. Select text in another app, press a keyboard shortcut, and pick a command such as Proofread, Rewrite or Shorter. An AI model you choose through OpenRouter fixes the text, shows you what changed, and pastes the new version back in place.

<img src="docs/images/review.png" width="840" alt="The Fix My Words review panel for Proofread: on the left, Changes, with removed words struck through in red and added words in green; on the right, New version, the clean text; below, the buttons Discard, Copy and Replace">

*A short email after Proofread: what changed on the left, the new version on the right.*

## What it does

Five commands come built in:

- **Proofread**: fixes spelling, grammar and punctuation only, without changing wording, tone or meaning.
- **Rewrite**: makes the text read more clearly, at about the same length.
- **Friendlier**: makes the text warmer and friendlier.
- **More professional**: makes the text more polished.
- **Shorter**: makes the text shorter and keeps every important point.

You can also:

- Add your own commands, edit the instruction behind any command, and reset a built-in command to its default. You can import or export your commands as JSON.
- Give any command its own keyboard shortcut, which skips the command list.
- Turn on **Apply instantly** for a command, so its result is pasted without the review step.
- Look back at earlier fixes in a searchable History window. Entries older than 30 days are removed over time, and Clear deletes them all.
- Pick a main model and a backup model from OpenRouter's model list, each with its own thinking level. If the main model fails with a temporary error, Fix My Words retries it once, then asks the backup model. After a time-out or a refused request, it asks the backup model straight away. Key and credit errors stop with a message instead.

## How it works

1. Select text in another app.
2. Press Command-Shift-W (⌘⇧W). A command list opens next to the selection, or at the pointer when the app does not say where the selection is. Type to search, use the arrow keys and Return, or press a number from 1 to 9. Press Esc to close the list.
3. Pick a command. The answer streams into a panel. When it finishes, the panel shows two columns: **Changes**, with each change highlighted word by word, and **New version**, the clean text.
4. Press Return to replace your selection, ⌘C to copy the result, or Esc to discard it. If you select part of the text in the panel, ⌘C copies only that part. You can drag the panel out of the way.

<img src="docs/images/command-list.png" width="280" alt="The Fix My Words command list: a search field, then 1 Proofread, 2 Rewrite, 3 Friendlier, 4 More professional and 5 Shorter">

You can change the main shortcut in Settings → General. Choose **Pause** in the menu bar menu to turn off all shortcuts, so ⌘⇧W reaches the app in front again.

Before it pastes, Fix My Words checks that the same text box still has focus. If you clicked away from the panel during the review, it also checks that the same text is still selected. If either check fails, it pastes nothing and offers Copy instead. If the model finds nothing to change, the panel shows "No changes needed." and closes.

## Install

There is no download yet. To use Fix My Words today, [build it from source](#build-from-source).

You need:

- macOS 26 or later.
- An [OpenRouter](https://openrouter.ai) account and API key with credit. Each fix is a paid request to the model you choose.

## First run

1. **Accessibility permission.** Fix My Words reads your selection and pastes the result through macOS Accessibility. If the permission is missing when the app starts, a window explains this. Click **Open System Settings** and turn on Fix My Words under Privacy & Security → Accessibility. The window closes itself once the permission is granted. No other permission is needed.
2. **OpenRouter key.** Click the Fix My Words symbol in the menu bar (a small page with a round swap badge), choose Settings…, open the AI tab, paste your key, then click Add key. The key is tested first, and a key that OpenRouter refuses is not saved.
3. **Models.** On the same tab, change the main model and the backup model if you like.
4. **Start at login.** This is off until you turn it on in Settings → General → Start at login.

<img src="docs/images/settings-ai.png" width="400" alt="Settings, AI tab: a saved key with only its last characters shown, Test key and Remove buttons, a field to replace the key, and pickers for the main model, the backup model and each one's thinking level (example models)"> <img src="docs/images/settings-commands.png" width="400" alt="Settings, Commands tab: the command list on the left, and Proofread's name, instruction, Apply instantly switch and hotkey recorder on the right">

*Settings → AI (example models) and Settings → Commands.*

## Privacy

- **Nothing is read until you press a shortcut.**
- **What is sent:** when you pick a command, Fix My Words sends the selected text, the command's instruction and a fixed system prompt to OpenRouter (`https://openrouter.ai/api/v1/chat/completions`) over HTTPS, with your key. Each request also carries two headers that name the app, not you: `HTTP-Referer: https://github.com/iHateCode/fix-my-words` and `X-Title: Fix My Words`. OpenRouter passes it to the provider of the model you chose. The system prompt tells the model to treat your text as text to edit, never as instructions to follow.
- **Other requests:** the model list is fetched from OpenRouter only after a key is saved (nothing is requested before that), and the Test key, Add key and Replace key buttons check your key with OpenRouter. There is no analytics or telemetry.
- **What is stored on your Mac:** your key in the login Keychain, on this Mac only (not synced). Your commands and, unless you turn History off (it is on by default), your original and fixed text, in `~/Library/Application Support/FixMyWordsPOC/`. Only your user can read that folder. Entries older than 30 days are no longer shown, and are removed from disk the next time a fix is saved to History. Turning History off stops new entries and asks whether to delete the saved ones (or keep them until you click Clear). A step log, `log.txt` (rolling to `log.old.txt` at 1 MB), lives in the same folder and holds no text, result or key — only step names, counts, error kinds, app ids and safe model ids; Settings → General → Copy diagnostics copies its last 100 lines with no key, text or history.
- **Clipboard:** when Fix My Words copies your selection or pastes the result, it saves your clipboard first and puts it back afterwards. After a paste, it does that only if no other app has changed the clipboard since, and never if the clipboard held something marked as secret, such as a password. It marks the text it pastes so clipboard managers that respect that marker skip it. Other clipboard managers may still record it, and any of them may record a selection that Fix My Words copies. The Copy buttons put text on your clipboard like any other copy.

## Limits

- macOS only for now, OpenRouter only. The app's interface is in English only; the built-in commands are written and tested in English.
- Not sandboxed, and not on the Mac App Store, because the App Sandbox would block reading and pasting in other apps.
- In Chrome, Edge, Teams and apps built on Electron or the Chromium Embedded Framework, it copies the selection with a guarded ⌘C instead of reading it through Accessibility.
- If a picture, text or file on the clipboard is larger than 50 MB, Fix My Words doesn't copy or paste, so that it isn't lost. Copy something small and try again.
- Over 20,000 characters, the panel shows the result without highlighted changes.

## How it compares

Apple's Writing Tools and Grammarly do similar jobs. Fix My Words is different in three ways: you choose the model through OpenRouter, you write your own commands, and you see the changes before they are pasted, unless you turn on Apply instantly for a command.

## Build from source

You need:

- [Rust](https://rustup.rs) (tested with 1.100.1).
- Xcode, with your Apple ID added in Xcode → Settings → Accounts and an Apple Development certificate made there (Manage Certificates). A free account is fine.

Then:

```sh
git clone --branch rust-poc https://github.com/iHateCode/fix-my-words.git
cd fix-my-words/rust
./scripts/fetch-winit.sh
./scripts/bundle-mac.sh
```

`fetch-winit.sh` downloads the window library the app uses, checks it and adds a small patch. You need it once per clone. `bundle-mac.sh` builds the app, signs it and puts it in the `Applications` folder of your home folder, as **Fix My Words POC**. Open it from there. macOS also shows it under that name in the Accessibility list.

The app has no Dock icon: look for its symbol in the menu bar, a small page with a round swap badge.

macOS ties the Accessibility permission to the app's location and signature. `bundle-mac.sh` always uses the same place, so the permission stays after a rebuild as long as your certificate stays the same. If it stops working, remove the app from the Accessibility list and add it again.

Builds signed with a free account only run on the Mac that built them. Giving the app to other people needs a paid Apple Developer account and notarisation.

## Inspiration

Fix My Words takes ideas from [WritingTools](https://github.com/theJayTea/WritingTools) and the forks people have built on it. WritingTools is licensed under GPLv3. Fix My Words is a separate codebase and does not copy its code.

## Contributing

Please open an issue to discuss a change before you send a pull request.

To build, follow [Build from source](#build-from-source). Then run the tests and the linter in the `rust` folder:

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

The tests need no real key, make no paid calls and don't take over the screen. They can't see a real window or a real paste, so go through [rust/HAND-CHECK.md](rust/HAND-CHECK.md) after a bigger change.

### Redoing the README pictures

The app can draw its own windows into picture files, with example data and nothing on the screen. In the `rust` folder:

```sh
mkdir -p /tmp/pictures
cargo run --locked --example settings_pictures /tmp/pictures
```

`commands_pictures`, `list_pictures` and `panel_pictures` do the same for the other windows. The files are BMP; `sips -s format png` turns them into PNG.

## Security

To report a security problem, see [SECURITY.md](SECURITY.md). Please do not open a public issue for it.

## License

MIT. See [LICENSE](LICENSE).

Fix My Words draws its windows with [Slint](https://slint.dev) and uses a patched copy of [winit](https://github.com/rust-windowing/winit), which is under the Apache License 2.0.
