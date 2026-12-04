# Shared test cases

Plain data files that both apps (Mac and Windows) run against their own code. Nothing in this folder is code. Expected values were derived from the Mac code as it stands in `Packages/FixMyWordsCore` and from the promises in the top-level `README.md`.

Every case has `id`, `reason` (one line: why this is the right answer), `input` and `expected`. All files are UTF-8 JSON.

| File | What it checks | Mac code |
| --- | --- | --- |
| `word-diff.json` | Word-by-word changes, and the 20,000-character highlight limit | `Diff/WordDiff.swift`, `Session/FixSession.swift` |
| `clean-up.json` | Wrapper removal, edge whitespace, curly quotes | `AI/PromptBuilder.swift` |
| `ai-streams.json` | Reading OpenRouter's streamed answer, error mapping, the request sent | `AI/OpenRouterClient.swift`, `AI/AIClient.swift` |
| `session.json` | One quiet retry, then backup; stop rules; "No changes needed."; Apply instantly; paste guard | `Session/FixSession.swift`, `Session/FixFailure.swift` |
| `command-files.json` | Command import, export, reset, first load | `Commands/CommandStore.swift`, `Commands/Command.swift` |
| `history.json` | The 30-day cutoff, saving, Clear, search | `History/HistoryStore.swift` |

## The diff method every app must copy

The expected spans come from this method. Copy it, not a library's idea of a diff.

1. **Tokens.** Split each text into runs of whitespace and runs of non-whitespace (`\s+|\S+`, Unicode whitespace). Words keep their punctuation (`fine.` is one token). Whitespace runs are tokens and are compared exactly (`"  "` is not `" "`, `"\n"` is not `" "`). Comparison is exact: case, accents and quote shapes all count.
2. **Difference.** Compute a shortest edit script between the two token lists (Swift: `Array.difference(from:)`, which is Myers' algorithm). Tokens removed from the old list and tokens inserted into the new one are what changed.
3. **Walk.** Go through both lists together. At each step: if the next old token is removed, emit a **removed** span; else if the next new token is inserted, emit an **added** span; else emit a **same** span and advance both. A removal therefore comes before an addition at the same place.
4. **Merge.** Join neighbouring spans of the same kind into one (text concatenated).

**Ties.** Several shortest edit scripts can exist. Example: `Hello world` to `Hello big world` can match the old space to either new space, giving `same "Hello "` + `added "big "` or `same "Hello"` + `added " big"`. Swift and a C# library may pick differently. **All cases in `word-diff.json` were chosen so that exactly one shortest script exists**, so any correct shortest-edit-script implementation gives the same answer. Behaviour in a tie is not tested. A port that wants identical highlights in ties must copy Myers' algorithm as Swift implements it (this is the choice to make in Stage 2, not here).

**Limit.** When the selection (edge whitespace removed) is longer than 20,000 characters the app does no diff and the review shows the plain result (an empty diff). Exactly 20,000 is still highlighted. Characters are counted as Swift counts them (user-perceived characters); in C# do not use `string.Length` where emoji or combining marks are possible.

## Traps found while writing the cases

- Instruction length in command import is counted in Swift characters; `command-files.json` has an emoji case that fails a `string.Length` check.
- `clean` strips each wrapper at most once, in a fixed order; `"<text>x</text>"` inside quotes keeps its tags.
- An answer that only adds wrapper quotes is "No changes needed." after clean-up.
- The retry rules depend on the error kind; `session.json` has one case per kind.

## Not included (not shared, not data-testable here)

Reading and pasting in other apps, the clipboard save-and-restore, the paste focus check itself (only its refusal is a case), history file permissions, hotkeys, Cancel/Esc timing, the command list and panel UI, Keychain/credential storage, and the model list and "Test key" requests in Settings. These are covered by each app's own tests.
