import Foundation

enum PromptBuilder {
    static let systemPrompt = SharedResources.text("system-prompt")

    static func messages(text: String, instruction: String) -> [ChatMessage] {
        [ChatMessage(role: "system", content: systemPrompt),
         ChatMessage(role: "user", content: "Instruction: \(instruction)\n\n<text>\n\(text)\n</text>")]
    }

    /// Removes wrappers models add despite instructions. Applied once, to the finished answer.
    static func clean(_ answer: String) -> String {
        var s = answer.trimmingCharacters(in: .whitespacesAndNewlines)
        for (open, close) in [("<text>", "</text>"), ("\"", "\""), ("“", "”"), ("```", "```")]
            where s.hasPrefix(open) && s.hasSuffix(close) && s.count > open.count + close.count {
            s = String(s.dropFirst(open.count).dropLast(close.count)).trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return s
    }

    /// A selection split into leading whitespace, the text to fix, and trailing whitespace.
    struct Edges: Equatable, Sendable { let lead: String; let core: String; let trail: String }

    static func splitEdges(_ s: String) -> Edges {
        let start = s.firstIndex { !$0.isWhitespace } ?? s.endIndex
        let end = s.lastIndex { !$0.isWhitespace }.map { s.index(after: $0) } ?? start
        return Edges(lead: String(s[..<start]), core: String(s[start..<end]), trail: String(s[end...]))
    }

    static func cleanIfSafe(_ answer: String, original core: String) -> String {
        let wrapped = ["<text>", "\"", "“", "```"].contains { core.hasPrefix($0) }
        let cleaned = wrapped ? answer.trimmingCharacters(in: .whitespacesAndNewlines) : clean(answer)
        return straightenQuotes(cleaned, original: core)
    }

    /// Models still write ’ and “” sometimes despite the prompt. If the user's text had none,
    /// swap them for straight ones so the diff doesn't mark every apostrophe as a change.
    static func straightenQuotes(_ answer: String, original: String) -> String {
        let curly: [Character: Character] = ["‘": "'", "’": "'", "“": "\"", "”": "\""]
        guard !original.contains(where: { curly[$0] != nil }) else { return answer }
        return String(answer.map { curly[$0] ?? $0 })
    }
}
