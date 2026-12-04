import Foundation
import Testing
@testable import FixMyWordsCore

/// The repo's `shared/` folder, found from this file's location.
let sharedFolder = URL(fileURLWithPath: #filePath)
    .deletingLastPathComponent().deletingLastPathComponent()
    .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    .appendingPathComponent("shared")

@Test func systemPromptMatchesSharedFile() throws {
    let shared = try String(contentsOf: sharedFolder.appendingPathComponent("system-prompt.txt"), encoding: .utf8)
    #expect(PromptBuilder.systemPrompt == shared)
}

@Test func systemPromptIsSentAsTheSystemMessage() {
    let messages = PromptBuilder.messages(text: "hi", instruction: "Fix it.")
    #expect(messages[0].role == "system")
    #expect(messages[0].content == PromptBuilder.systemPrompt)
}
