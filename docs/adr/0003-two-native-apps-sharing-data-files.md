# Two native apps in one repo, sharing data files

Fix My Words on Windows is a separate native app, written in C# with WinForms, kept in the same repository as the Mac app. The Mac app stays in Swift and does not move. Neither app is a web page. The two apps share files, not code: the system prompt, the five built-in commands, the error messages and buttons, and the test cases are plain data files in `shared/`, and both apps load them. A change to a prompt, a command or a message is made once, in `shared/`.

We chose this over one cross-platform toolkit because the app runs all day in the menu bar or tray, so idle memory matters, and the two jobs that make the app work (reading another app's selected text and pasting back) are different on each system anyway. WinForms was chosen over WPF for its built-in tray icon and lower expected memory. Nobody measured either: the memory test planned for this choice was skipped, so the choice rests on the plan's reading of the evidence, not on a measurement.

## Consequences

- There are two codebases. The cost is drift. Three things hold them together: the shared files, a test on each side that the copy the app loads equals `shared/`, and the shared test cases in `shared/tests/`.
- The Windows core (prompt, OpenRouter client, retry rules, clean-up, word diff, commands, history) is a plain class library in `windows/src/FixMyWords.Core`. It builds and tests on a Mac. Only the shell needs Windows.
- The word diff is not identical on both sides. Where two equally short diffs exist, the Mac and Windows apps can pick different ones, in about one random case in ten. The highlighted changes are always correct; they can differ in where a repeated word is matched.
- The Mac app was changed in Stage 0 only to load its prompt, commands and error messages from files. Its behaviour did not change by design, except that from 2026-12-04 it no longer fetches the model list before a key is saved (see below). That change was not built in a real app, because the machine used had no Xcode.
- Both apps must match on: the prompt text, the built-in commands and their ids, the error messages and buttons (except the permission message, which names each system's own setting), the retry rules, the 30-day history limit, and the 20,000-character highlight limit. They need not match on how the panel looks.

## Same behaviour on both apps (2026-12-04)

The Mac app is the reference for user-facing behaviour. A user-facing change goes into both apps, or the gap is written down. For example, the key flow on both apps is: paste the key, click Save, then click Test key (Test key works only on a saved key), and nothing, the model list included, is requested from OpenRouter until a key is saved.

The row-by-row list of where the two apps match or differ, and what tests each row, is in [`docs/parity.md`](../parity.md).

## Not verified

- Nothing has been built or run on Windows. The C# code compiled and its tests ran only on a Mac.
- WinForms memory use, the expected reason for the choice, is unmeasured.
- The shared test cases run against the C# core on a Mac (`SharedCasesTests`). The parts of a session case that only the shell can do (panel, paste, clipboard) are not covered on either side's C# tests.
- The Mac app's loading of resource files from its package has not been run in the real app.
