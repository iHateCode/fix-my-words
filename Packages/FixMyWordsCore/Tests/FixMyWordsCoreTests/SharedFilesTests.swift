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

@Test func builtInCommandsMatchSharedFile() throws {
    let data = try Data(contentsOf: sharedFolder.appendingPathComponent("commands.json"))
    let file = try JSONDecoder().decode(CommandFile.self, from: data)
    #expect(file.version == CommandFile.currentVersion)
    #expect(BuiltInCommands.all == file.commands)
}

/// Today's values, written out by hand so a change to the file has to change this test too.
@Test func builtInCommandsKeepTheirIdsNamesAndInstructions() {
    let expected: [(id: String, name: String, instruction: String, builtInID: String)] = [
        ("5F1C0001-0000-4000-8000-000000000001", "Proofread",
         "Fix spelling, grammar and punctuation only. Do not change wording, tone or meaning.", "proofread"),
        ("5F1C0001-0000-4000-8000-000000000002", "Rewrite",
         "Rewrite this to read more clearly. Keep the meaning and roughly the same length.", "rewrite"),
        ("5F1C0001-0000-4000-8000-000000000003", "Friendlier",
         "Make this warmer and friendlier. Keep the meaning.", "friendlier"),
        ("5F1C0001-0000-4000-8000-000000000004", "More professional",
         "Make this more professional and polished. Keep the meaning.", "professional"),
        ("5F1C0001-0000-4000-8000-000000000005", "Shorter",
         "Make this shorter. Keep every important point.", "shorter"),
    ]
    #expect(BuiltInCommands.all.count == expected.count)
    for (command, want) in zip(BuiltInCommands.all, expected) {
        #expect(command == Command(id: UUID(uuidString: want.id)!, name: want.name,
                                   instruction: want.instruction, applyInstantly: false,
                                   builtInID: want.builtInID))
        #expect(BuiltInCommands.defaultCommand(for: want.builtInID) == command)
    }
    #expect(BuiltInCommands.defaultCommand(for: "nope") == nil)
}

@Test func bundledCopiesAreIdenticalToSharedFiles() throws {
    for (name, ext) in [("system-prompt", "txt"), ("commands", "json"), ("errors", "json")] {
        let shared = try Data(contentsOf: sharedFolder.appendingPathComponent("\(name).\(ext)"))
        #expect(SharedResources.data(name, ext) == shared, "\(name).\(ext)")
    }
}
