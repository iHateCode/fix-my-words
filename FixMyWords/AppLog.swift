import Foundation
import os
import FixMyWordsCore

/// A small local log in the user's Application Support folder, one line per step: when, INFO, NOTE or ERROR,
/// the fix's run id, where and what.
///
/// Privacy rule: never the selected text, the result, the key, a prompt, a window title or any exception message
/// (messages can echo text). Only fixed labels, numbers, enum names, type names, app names and safe model ids.
enum AppLog {
    private static let maxBytes: UInt64 = 1_024 * 1_024
    private static let hardMaxBytes: UInt64 = 4 * 1_024 * 1_024
    private static let maxModelIDLength = 64
    static let noRun = "------"

    @TaskLocal static var runID: String = noRun

    private struct State: Sendable {
        var directory: URL?
        var stopped = false
    }

    private static let state = OSAllocatedUnfairLock(initialState: State())

    static func configure(directory: URL) {
        state.withLock {
            $0.directory = directory
            $0.stopped = false
        }
    }

    static var folderURL: URL? {
        state.withLock { $0.directory }
    }

    static func newRunID() -> String {
        String(format: "%06x", UInt32.random(in: 0..<0x1_000_000))
    }

    /// A normal step. Free text is not allowed: fixed labels, numbers, enum and type names only.
    static func info(_ whereLabel: String, _ fixedText: String) {
        write(level: "INFO", line: "\(whereLabel)  \(fixedText)")
    }

    /// Something unusual that is not an error: a refusal, a fallback, a cancel.
    static func note(_ whereLabel: String, _ fixedText: String) {
        write(level: "NOTE", line: "\(whereLabel)  \(fixedText)")
    }

    static func error(_ whereLabel: String, _ err: Error? = nil) {
        let suffix = err.map { "  \(describe($0))" } ?? ""
        write(level: "ERROR", line: "\(whereLabel)\(suffix)")
    }

    /// An app name, effort level or identifier made safe for a log line: ASCII letters, digits and `- _ . / : + @` only,
    /// at most 64 characters.
    static func safe(_ value: String?) -> String {
        guard let value, !value.isEmpty else { return "(none)" }
        let allowed = Set("-_./:+@")
        let scalars = value.unicodeScalars.filter { scalar in
            guard scalar.isASCII else { return false }
            let ch = Character(scalar)
            return ch.isLetter || ch.isNumber || allowed.contains(ch)
        }.prefix(64)
        let clean = String(String.UnicodeScalarView(scalars))
        return clean.isEmpty ? "(other)" : clean
    }

    /// Matches Windows `ModelIdCheck.ForLog`: the id itself when it looks like `provider/name` and does not contain
    /// `sk-`, `(default)` when empty, otherwise `(custom)`.
    static func safeModelID(_ value: String?) -> String {
        let text = value?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        if text.isEmpty { return "(default)" }
        if text.count > maxModelIDLength || text.range(of: "sk-", options: .caseInsensitive) != nil {
            return "(custom)"
        }
        let parts = text.split(separator: "/", omittingEmptySubsequences: false)
        guard parts.count == 2,
              isValidProvider(parts[0]),
              isValidModelName(parts[1]) else { return "(custom)" }
        return text
    }

    static func describe(_ err: Error) -> String {
        if let ai = err as? AIError {
            switch ai {
            case .noKey: return "AIError kind=noKey"
            case .unauthorized: return "AIError kind=unauthorized"
            case .outOfCredit: return "AIError kind=outOfCredit"
            case .badRequest: return "AIError kind=badRequest"
            case .blocked: return "AIError kind=blocked"
            case .rateLimited: return "AIError kind=rateLimited"
            case .server(let code): return "AIError kind=server code=\(code)"
            case .timedOut: return "AIError kind=timedOut"
            case .network: return "AIError kind=network"
            case .emptyAnswer: return "AIError kind=emptyAnswer"
            case .incomplete: return "AIError kind=incomplete"
            case .badResponse: return "AIError kind=badResponse"
            }
        }
        if let capture = err as? CaptureError {
            switch capture {
            case .noPermission: return "CaptureError kind=noPermission"
            case .nothingSelected: return "CaptureError kind=nothingSelected"
            case .copyTimedOut: return "CaptureError kind=copyTimedOut"
            }
        }
        if let keychain = err as? KeychainError {
            return "KeychainError status=\(keychain.status)"
        }
        let ns = err as NSError
        return "\(type(of: err)) domain=\(safe(ns.domain)) code=\(ns.code)"
    }

    /// The last `count` lines of the log, oldest first; empty when there is none.
    static func lastLines(_ count: Int) -> [String] {
        guard count > 0 else { return [] }
        return state.withLock { st in
            guard let dir = st.directory else { return [] }
            let path = dir.appending(path: "log.txt")
            guard let content = try? String(contentsOf: path, encoding: .utf8), !content.isEmpty else { return [] }
            let lines = content.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline)
                .dropLast(content.hasSuffix("\n") ? 1 : 0)
            return lines.suffix(count).map(String.init)
        }
    }

    private static func write(level: String, line: String) {
        let run = runID
        let stamp = timestamp()
        let paddedLevel = level.padding(toLength: 5, withPad: " ", startingAt: 0)
        let entry = "\(stamp)  \(paddedLevel)  \(run)  \(line)\n"

        state.withLock { st in
            guard !st.stopped, let dir = st.directory else { return }
            let fm = FileManager.default
            let logURL = dir.appending(path: "log.txt")
            let oldURL = dir.appending(path: "log.old.txt")

            if let attrs = try? fm.attributesOfItem(atPath: logURL.path),
               let size = attrs[.size] as? UInt64,
               size > maxBytes {
                do {
                    if fm.fileExists(atPath: oldURL.path) { try fm.removeItem(at: oldURL) }
                    try fm.moveItem(at: logURL, to: oldURL)
                } catch {
                    if size > hardMaxBytes {
                        st.stopped = true
                        let note = "\(stamp)  NOTE   \(run)  log  stopped: over 4 MB and log.old.txt could not be replaced\n"
                        append(note, to: logURL)
                        return
                    }
                }
            }
            append(entry, to: logURL)
        }
    }

    private static func append(_ text: String, to url: URL) {
        guard let data = text.data(using: .utf8) else { return }
        let fm = FileManager.default
        if !fm.fileExists(atPath: url.path) {
            fm.createFile(atPath: url.path, contents: data, attributes: [.posixPermissions: 0o600])
            return
        }
        guard let handle = try? FileHandle(forWritingTo: url) else { return }
        defer { try? handle.close() }
        do {
            try handle.seekToEnd()
            try handle.write(contentsOf: data)
        } catch {
            // Logging must never break the app.
        }
    }

    private static func timestamp() -> String {
        let c = Calendar.current.dateComponents([.year, .month, .day, .hour, .minute, .second, .nanosecond], from: Date())
        let ms = (c.nanosecond ?? 0) / 1_000_000
        return String(format: "%04ld-%02ld-%02ld %02ld:%02ld:%02ld.%03ld",
                      c.year ?? 0, c.month ?? 0, c.day ?? 0,
                      c.hour ?? 0, c.minute ?? 0, c.second ?? 0, ms)
    }

    private static func isValidProvider(_ s: Substring) -> Bool {
        guard let first = s.unicodeScalars.first, isASCIIAlphaNum(first) else { return false }
        return s.unicodeScalars.allSatisfy { isASCIIAlphaNum($0) || $0 == "." || $0 == "_" || $0 == "-" }
    }

    private static func isValidModelName(_ s: Substring) -> Bool {
        guard let first = s.unicodeScalars.first, isASCIIAlphaNum(first) else { return false }
        return s.unicodeScalars.allSatisfy { isASCIIAlphaNum($0) || $0 == "." || $0 == "_" || $0 == ":" || $0 == "-" }
    }

    private static func isASCIIAlphaNum(_ u: UnicodeScalar) -> Bool {
        (u.value >= 48 && u.value <= 57) || (u.value >= 65 && u.value <= 90) || (u.value >= 97 && u.value <= 122)
    }
}
