import Foundation
import FixMyWordsCore

/// Text for a bug report. Holds no key, no selected text, no result and no history.
@MainActor
enum Diagnostics {
    static func build(keychain: KeychainStore) -> String {
        let bundle = Bundle.main
        let short = bundle.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "dev"
        let buildNumber = bundle.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "0"
        let settings = AppSettings.shared
        let openRouter = settings.openRouterSettings
        let defaultBase = OpenRouterClient.Settings().baseURL

        var lines: [String] = [
            "Fix My Words \(short) (\(buildNumber))",
            "macOS: \(ProcessInfo.processInfo.operatingSystemVersionString)",
            "Architecture: \(architecture)",
            "Main model: \(model(settings.primaryModel))\(level(settings.primaryEffort))",
            "Backup model: \(model(settings.backupModel))\(level(settings.backupEffort))",
            "Server: \(openRouter.baseURL == defaultBase ? "OpenRouter" : "\(openRouter.baseURL.absoluteString) (test server, debug build)")",
            "Key stored: \(keychain.read() == nil ? "no" : "yes")",
            "",
            "Last log lines (steps, notes and errors; no text, key or results):",
        ]
        lines.append(contentsOf: AppLog.lastLines(100))
        return lines.joined(separator: "\n") + "\n"
    }

    private static var architecture: String {
        #if arch(arm64)
        "arm64"
        #elseif arch(x86_64)
        "x86_64"
        #else
        "unknown"
        #endif
    }

    private static func model(_ id: String) -> String {
        id.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "(built-in default)" : AppLog.safeModelID(id)
    }

    private static func level(_ effort: String?) -> String {
        guard let effort, !effort.isEmpty else { return "" }
        return " (thinking \(AppLog.safe(effort)))"
    }
}
