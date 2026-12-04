import Foundation
import Testing
@testable import FixMyWordsCore

private struct PasteRefused: Error {}

/// Plays one scripted reply per call and records the model of each call.
private final class ScriptedAI: AIClient, @unchecked Sendable {
    private let attempts: [JSON]
    private let lock = NSLock()
    private var models: [String] = []
    init(_ attempts: [JSON]) { self.attempts = attempts }
    var called: [String] { lock.withLock { models } }

    func fix(text: String, instruction: String, model: ModelChoice) -> AsyncThrowingStream<String, Error> {
        let index = lock.withLock { () -> Int in models.append(model.id); return models.count - 1 }
        return AsyncThrowingStream { continuation in
            guard index < attempts.count else { continuation.finish(throwing: AIError.badResponse); return }   // more calls than the case scripted
            let attempt = attempts[index]
            if let kind = attempt["error"] as? String {
                continuation.finish(throwing: aiError(kind: kind, reason: attempt["reason"] as? String ?? "", code: attempt["code"] as? Int ?? 500))
            } else {
                for piece in attempt["chunks"] as? [String] ?? [] { continuation.yield(piece) }
                continuation.finish()
            }
        }
    }
}

@MainActor private final class RecordingText: TextAccess {
    var pasted: [String] = []
    let refuse: Bool
    init(refuse: Bool) { self.refuse = refuse }
    func capture() async throws -> Capture { fatalError("not used") }
    func paste(_ text: String, into target: FocusSnapshot) async throws {
        if refuse { throw PasteRefused() }
        pasted.append(text)
    }
    func currentFocus() -> FocusSnapshot? { nil }
    var isUsingClipboard: Bool { false }
}

@MainActor private struct Rig {
    let session: FixSession, ai: ScriptedAI, text: RecordingText, history: HistoryStore
    var refusedCallbackCalled: Bool { flag.value }
    let flag: Flag
    final class Flag { var value = false }

    init(_ input: JSON, selection: String? = nil, attempts: [JSON]? = nil) {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        history = HistoryStore(directory: dir)
        history.isEnabled = true
        history.clear()
        ai = ScriptedAI(attempts ?? input["attempts"] as? [JSON] ?? [])
        text = RecordingText(refuse: input["paste"] as? String == "refuse")
        let c = input["command"] as? JSON ?? [:]
        let model = { (key: String) -> ModelChoice in
            let j = input[key] as? JSON ?? [:]
            return ModelChoice(id: j["id"] as? String ?? "", effort: j["effort"] as? String)
        }
        let command = Command(name: c["name"] as? String ?? "", instruction: c["instruction"] as? String ?? "",
                              applyInstantly: c["applyInstantly"] as? Bool ?? false)
        let capture = Capture(text: selection ?? input["selection"] as? String ?? "",
                              focus: FocusSnapshot(pid: 1, windowNumber: nil, windowTitle: nil, element: nil),
                              selectionBounds: nil, method: .accessibility)
        session = FixSession(capture: capture, command: command, ai: ai, primary: model("primary"), backup: model("backup"),
                             text: text, history: history)
        let flag = Flag()
        self.flag = flag
        session.pasteWasRefused = { flag.value = true }
    }

    /// Waits until the session leaves the streaming state.
    func settle() async {
        for _ in 0..<600 {
            if case .streaming = session.state {} else { return }
            try? await Task.sleep(for: .milliseconds(50))
        }
    }
}

@MainActor private func compare(_ id: String, _ rig: Rig, _ expected: JSON, models: [String]?, _ m: inout Mismatches) {
    let state = rig.session.state
    let want = expected["state"] as? String ?? "?"
    switch state {
    case .review(let original, let result, let diff, let usedBackup):
        m.eq("\(id) state", "review", want)
        m.eq("\(id) original", original, expected["original"] as? String ?? "?")
        m.eq("\(id) result", result, expected["result"] as? String ?? "?")
        m.eq("\(id) diff", spanStrings(diff), spanStrings(json: expected["diff"]))
        m.eq("\(id) used_backup", usedBackup, expected["used_backup"] as? Bool ?? false)
    case .noChanges:
        m.eq("\(id) state", "noChanges", want)
    case .failed(let failure):
        m.eq("\(id) state", "failed", want)
        m.eq("\(id) message", failure.message, expected["message"] as? String ?? "?")
        let action: String? = switch failure.action {
        case .openSettings: "openSettings"
        case .openOpenRouter: "openOpenRouter"
        case .openSystemSettings: "openSystemSettings"
        case .retry: "retry"
        case nil: nil
        }
        m.eq("\(id) action", action ?? "null", expected["action"] as? String ?? "null")
    case .pasteRefused(let result):
        m.eq("\(id) state", "pasteRefused", want)
        m.eq("\(id) result", result, expected["result"] as? String ?? "?")
    case .done:
        m.eq("\(id) state", "done", want)
    case .streaming:
        m.eq("\(id) state", "streaming", want)
    }
    if let models { m.eq("\(id) models called", rig.ai.called, models) }
    if let pasted = expected["pasted"] as? [String] { m.eq("\(id) pasted", rig.text.pasted, pasted) }
    if let history = expected["history"] as? [JSON] {
        m.eq("\(id) history", rig.history.entries.map { "\($0.original)|\($0.result)|\($0.commandName)" },
             history.map { "\($0["original"] as? String ?? "?")|\($0["result"] as? String ?? "?")|\($0["commandName"] as? String ?? "?")" })
    }
    if expected["refused_callback_called"] as? Bool == true { m.eq("\(id) refused callback", rig.refusedCallbackCalled, true) }
}

@MainActor private func runSessionCase(_ index: Int) async -> Mismatches {
    var m = Mismatches()
    let c = sharedCaseList("session.json", "cases")[index]
    let id = "session \(c["id"] as? String ?? "?")"
    let input = c["input"] as? JSON ?? [:], expected = c["expected"] as? JSON ?? [:]
    let rig = Rig(input)
    if input["start"] as? String == "retry" { rig.session.retry() } else { rig.session.start() }
    await rig.settle()
    if let afterAccept = expected["after_accept"] as? JSON {
        var beforeAccept = expected
        for key in ["after_accept", "pasted", "history"] { beforeAccept[key] = nil }
        compare(id, rig, beforeAccept, models: expected["models_called"] as? [String], &m)
        await rig.session.accept()
        compare("\(id) after accept", rig, afterAccept, models: nil, &m)
    } else {
        compare(id, rig, expected, models: expected["models_called"] as? [String], &m)
    }
    return m
}

/// The 20,000-character limit from word-diff.json, run through the session.
@MainActor private func runLimitCase(_ index: Int) async -> Mismatches {
    var m = Mismatches()
    let cases = (loadSharedCases("word-diff.json")["limit_cases"] as? JSON)?["cases"] as? [JSON] ?? []
    let c = cases[index]
    let id = "limit \(c["id"] as? String ?? "?")"
    let input = c["input"] as? JSON ?? [:], build = input["core_build"] as? JSON ?? [:]
    let core = String(repeating: (build["word"] as? String ?? "") + (build["separator"] as? String ?? ""), count: build["count"] as? Int ?? 0)
        + (build["then_append"] as? String ?? "")
    m.eq("\(id) core length", core.count, input["core_length"] as? Int ?? -1)
    let answer = (input["answer_replaces_first_word_with"] as? String ?? "") + core.dropFirst(4)
    let setup: JSON = ["command": ["name": "Proofread", "instruction": "i", "applyInstantly": false],
                       "primary": ["id": "p", "effort": "none"], "backup": ["id": "b", "effort": "low"], "paste": "ok"]
    let rig = Rig(setup, selection: core, attempts: [["chunks": [String(answer)]]])
    rig.session.start()
    await rig.settle()
    let expected = c["expected"] as? JSON ?? [:]
    guard case .review(_, _, let diff, _) = rig.session.state else { m.eq("\(id) state", "other", "review"); return m }
    m.eq("\(id) highlighted", !diff.isEmpty, expected["highlighted"] as? Bool ?? false)
    if expected["highlighted"] as? Bool == true {
        m.eq("\(id) span count", diff.count, expected["span_count"] as? Int ?? -1)
        m.eq("\(id) first two", spanStrings(Array(diff.prefix(2))), spanStrings(json: expected["first_two_spans"]))
        m.eq("\(id) last span", [diff.last.map { "\($0.kind == .same ? "same" : "other"):\($0.text.count)" } ?? "none"],
             [(expected["last_span"] as? JSON).map { "\($0["kind"] as? String ?? "?"):\($0["length"] as? Int ?? -1)" } ?? "?"])
    } else {
        m.eq("\(id) diff", diff.isEmpty, true)
    }
    return m
}

/// Cases run side by side on the main actor; each waits its own 1-second pauses.
@Test @MainActor func sharedSessionCases() async {
    let count = sharedCaseList("session.json", "cases").count
    let limitCount = ((loadSharedCases("word-diff.json")["limit_cases"] as? JSON)?["cases"] as? [JSON])?.count ?? 0
    var m = Mismatches()
    let sessionTasks = (0..<count).map { i in Task { await runSessionCase(i) } }
    let limitTasks = (0..<limitCount).map { i in Task { await runLimitCase(i) } }
    for task in sessionTasks + limitTasks { m.add(await task.value) }
    m.report("session", expectingAtLeast: 150)
}
