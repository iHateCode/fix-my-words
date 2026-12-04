import Foundation

/// An error turned into the message and button the preview panel shows.
/// OpenRouter's own message is plain text: show it as-is, never as formatted or clickable content.
public struct FixFailure: Equatable, Sendable {
    public enum Action: Equatable, Sendable {
        case openSettings
        case openOpenRouter           // https://openrouter.ai/settings/credits
        case openSystemSettings       // the Accessibility page of Privacy & Security
        case retry
    }

    public let message: String
    public let action: Action?        // nil: no button, and the panel closes after 2 s

    public init(_ error: Error) {
        var reason = ""
        let kind: String
        switch error {
        case AIError.noKey: kind = "noKey"
        case AIError.unauthorized: kind = "unauthorized"
        case AIError.outOfCredit: kind = "outOfCredit"
        case AIError.badRequest(let r), AIError.blocked(let r): (kind, reason) = ("refused", r)
        case AIError.rateLimited, AIError.server, AIError.network, AIError.emptyAnswer,
             AIError.incomplete, AIError.badResponse: kind = "noAnswer"
        case AIError.timedOut: kind = "timedOut"
        case CaptureError.noPermission: kind = "noPermission"
        case CaptureError.nothingSelected, CaptureError.copyTimedOut: kind = "nothingSelected"
        default: kind = "other"
        }
        (message, action) = ErrorTable.shared.outcome(kind: kind, reason: reason)
    }
}

/// The error-to-message table in shared/errors.json, which the Windows app loads too.
struct ErrorTable: Decodable {
    struct Outcome: Decodable {
        var message: String
        var action: String?
    }
    struct Row: Decodable {
        var kind: String
        var message: String?
        var messageWithReason: String?
        var action: String?
        var perSystem: [String: Outcome]?
    }
    var version: Int
    var errors: [Row]

    /// This app's key in each row's `perSystem`.
    static let system = "mac"

    static let shared: ErrorTable = {
        guard let table = try? JSONDecoder().decode(ErrorTable.self, from: SharedResources.data("errors", "json"))
        else { fatalError("errors.json is not a valid error table") }
        return table
    }()

    func outcome(kind: String, reason: String) -> (String, FixFailure.Action?) {
        guard let row = errors.first(where: { $0.kind == kind }) else { fatalError("errors.json has no row \(kind)") }
        if let system = row.perSystem?[Self.system] {
            return (system.message, system.action.map(Self.action))
        }
        guard let message = row.message else { fatalError("errors.json row \(kind) has no message") }
        let text = (reason.isEmpty ? nil : row.messageWithReason)
            .map { $0.replacingOccurrences(of: "{reason}", with: reason) } ?? message
        return (text, row.action.map(Self.action))
    }

    private static func action(_ name: String) -> FixFailure.Action {
        switch name {
        case "openSettings": .openSettings
        case "openOpenRouter": .openOpenRouter
        case "openSystemSettings": .openSystemSettings
        case "retry": .retry
        default: fatalError("errors.json has an unknown action \(name)")
        }
    }
}
