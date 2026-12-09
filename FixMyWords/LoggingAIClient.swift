import Foundation
import FixMyWordsCore

/// Wraps an `AIClient` and logs each request: sent, first text, end or failure, with milliseconds.
/// Logs the safe model id, thinking level, character count, error kind and HTTP code.
/// Never logs the text, the answer, the instruction or the key.
struct LoggingAIClient: AIClient {
    let inner: any AIClient

    func fix(text: String, instruction: String, model: ModelChoice) -> AsyncThrowingStream<String, Error> {
        let runID = AppLog.runID
        let innerClient = inner
        return AsyncThrowingStream { continuation in
            let task = Task {
                await AppLog.$runID.withValue(runID) {
                    AppLog.info("request",
                                "sent model=\(AppLog.safeModelID(model.id)) effort=\(AppLog.safe(model.effort)) chars=\(text.count)")
                    let start = ContinuousClock.now
                    var pieces = 0
                    do {
                        for try await piece in innerClient.fix(text: text, instruction: instruction, model: model) {
                            pieces += 1
                            if pieces == 1 {
                                AppLog.info("request", "first text ms=\(Self.elapsedMS(since: start))")
                            }
                            continuation.yield(piece)
                        }
                        if Task.isCancelled {
                            AppLog.note("request", "cancelled ms=\(Self.elapsedMS(since: start))")
                            continuation.finish(throwing: CancellationError())
                            return
                        }
                        AppLog.info("request", "stream ended ms=\(Self.elapsedMS(since: start)) pieces=\(pieces)")
                        continuation.finish()
                    } catch is CancellationError {
                        AppLog.note("request", "cancelled ms=\(Self.elapsedMS(since: start))")
                        continuation.finish(throwing: CancellationError())
                    } catch {
                        AppLog.error("request failed ms=\(Self.elapsedMS(since: start))", error)
                        continuation.finish(throwing: error)
                    }
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }

    private static func elapsedMS(since start: ContinuousClock.Instant) -> Int64 {
        let d = ContinuousClock.now - start
        return d.components.seconds * 1_000 + d.components.attoseconds / 1_000_000_000_000_000
    }
}
