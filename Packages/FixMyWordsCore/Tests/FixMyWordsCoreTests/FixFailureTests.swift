import Foundation
import Testing
@testable import FixMyWordsCore

/// Today's messages and buttons, written out by hand so a change to errors.json has to change this test too.
@Test func everyErrorKeepsItsMessageAndButton() {
    let cases: [(Error, String, FixFailure.Action?)] = [
        (AIError.noKey, "No OpenRouter key yet.", .openSettings),
        (AIError.unauthorized, "OpenRouter didn't accept your key.", .openSettings),
        (AIError.outOfCredit, "Your OpenRouter credit or spending limit has run out.", .openOpenRouter),
        (AIError.badRequest(""), "OpenRouter refused this request.", .openSettings),
        (AIError.blocked(""), "OpenRouter refused this request.", .openSettings),
        (AIError.badRequest("Model gone"), "OpenRouter refused this request: Model gone", .openSettings),
        (AIError.blocked("Flagged {reason}"), "OpenRouter refused this request: Flagged {reason}", .openSettings),
        (AIError.rateLimited, "OpenRouter didn't answer.", .retry),
        (AIError.server(500), "OpenRouter didn't answer.", .retry),
        (AIError.network, "OpenRouter didn't answer.", .retry),
        (AIError.emptyAnswer, "OpenRouter didn't answer.", .retry),
        (AIError.incomplete, "OpenRouter didn't answer.", .retry),
        (AIError.badResponse, "OpenRouter didn't answer.", .retry),
        (AIError.timedOut, "OpenRouter took longer than 60 seconds.", .retry),
        (CaptureError.noPermission, "Fix My Words needs Accessibility permission.", .openSystemSettings),
        (CaptureError.nothingSelected, "Select some text first.", nil),
        (CaptureError.copyTimedOut, "Select some text first.", nil),
        (CocoaError(.fileNoSuchFile), "Something went wrong.", .retry),
    ]
    for (error, message, action) in cases {
        let failure = FixFailure(error)
        #expect(failure.message == message, "\(error)")
        #expect(failure.action == action, "\(error)")
    }
}

@Test func errorsFileHasARowForEveryKindAndTheWindowsPermissionMessage() throws {
    let data = try Data(contentsOf: sharedFolder.appendingPathComponent("errors.json"))
    let shared = try JSONDecoder().decode(ErrorTable.self, from: data)
    #expect(shared.version == 1)
    #expect(shared.errors.map(\.kind) == ["noKey", "unauthorized", "outOfCredit", "refused", "noAnswer",
                                          "timedOut", "noPermission", "nothingSelected", "other"])
    let permission = try #require(shared.errors.first { $0.kind == "noPermission" }?.perSystem)
    #expect(permission["mac"]?.message == "Fix My Words needs Accessibility permission.")
    #expect(permission["windows"] != nil)
}
