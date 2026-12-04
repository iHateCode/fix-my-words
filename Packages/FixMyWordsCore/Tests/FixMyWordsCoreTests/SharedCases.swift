import Foundation
import Testing
@testable import FixMyWordsCore

/// Helpers for the cases in `shared/tests/`. How they are found is in shared/README.md ("How the Swift package loads these files").
typealias JSON = [String: Any]

let sharedTestsFolder = sharedFolder.appendingPathComponent("tests")

func loadSharedCases(_ file: String) -> JSON {
    let url = sharedTestsFolder.appendingPathComponent(file)
    guard let data = try? Data(contentsOf: url),
          let json = try? JSONSerialization.jsonObject(with: data) as? JSON
    else { fatalError("Cannot read shared/tests/\(file)") }
    return json
}

func sharedCaseList(_ file: String, _ key: String) -> [JSON] {
    loadSharedCases(file)[key] as? [JSON] ?? []
}

/// '@repeat:X:N' in a case file stands for X repeated N times.
func expandRepeat(_ s: String) -> String {
    guard s.hasPrefix("@repeat:") else { return s }
    let rest = s.dropFirst("@repeat:".count)
    guard let colon = rest.lastIndex(of: ":"), let count = Int(rest[rest.index(after: colon)...]) else { return s }
    return String(repeating: String(rest[..<colon]), count: count)
}

/// Collects mismatches with the case id, so one run reports every failing case.
struct Mismatches: Sendable {
    private(set) var lines: [String] = []
    private(set) var checked = 0
    mutating func eq<T: Equatable>(_ id: String, _ got: T, _ want: T) {
        checked += 1
        if got != want { lines.append("\(id): got \(got), want \(want)") }
    }
    mutating func add(_ other: Mismatches) { lines += other.lines; checked += other.checked }
    func report(_ suite: String, expectingAtLeast minimum: Int) {
        for line in lines { Issue.record("\(suite) \(line)") }
        #expect(checked >= minimum, "\(suite) ran \(checked) checks, expected at least \(minimum)")
    }
}

func spanStrings(_ spans: [DiffSpan]) -> [String] {
    spans.map { span in
        let kind = switch span.kind { case .same: "same"; case .removed: "removed"; case .added: "added" }
        return "\(kind):\(span.text)"
    }
}

func spanStrings(json: Any?) -> [String] {
    (json as? [JSON] ?? []).map { "\($0["kind"] as? String ?? "?"):\($0["text"] as? String ?? "?")" }
}

func aiErrorString(_ e: AIError) -> String {
    switch e {
    case .noKey: "noKey"
    case .unauthorized: "unauthorized"
    case .outOfCredit: "outOfCredit"
    case .badRequest(let r): "badRequest:\(r)"
    case .blocked(let r): "blocked:\(r)"
    case .rateLimited: "rateLimited"
    case .server(let c): "server:\(c)"
    case .timedOut: "timedOut"
    case .network: "network"
    case .emptyAnswer: "emptyAnswer"
    case .incomplete: "incomplete"
    case .badResponse: "badResponse"
    }
}

/// 'kind' plus 'reason' or 'code', in the same shape as `aiErrorString`.
func expectedErrorString(_ e: JSON) -> String {
    let kind = e["kind"] as? String ?? "?"
    if let reason = e["reason"] as? String { return "\(kind):\(reason)" }
    if let code = e["code"] as? Int { return "\(kind):\(code)" }
    return kind
}

func aiError(kind: String, reason: String, code: Int) -> AIError {
    switch kind {
    case "noKey": .noKey
    case "unauthorized": .unauthorized
    case "outOfCredit": .outOfCredit
    case "badRequest": .badRequest(reason)
    case "blocked": .blocked(reason)
    case "rateLimited": .rateLimited
    case "server": .server(code)
    case "timedOut": .timedOut
    case "network": .network
    case "emptyAnswer": .emptyAnswer
    case "incomplete": .incomplete
    default: .badResponse
    }
}
