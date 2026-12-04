import Foundation
import Testing
@testable import FixMyWordsCore

/// Answers every request with the status and body set by the test, and remembers the last request.
final class StubURLProtocol: URLProtocol, @unchecked Sendable {
    nonisolated(unsafe) static var status = 200
    nonisolated(unsafe) static var body = Data()
    nonisolated(unsafe) static var requestCount = 0
    nonisolated(unsafe) static var lastRequest: URLRequest?

    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() {
        Self.requestCount += 1
        Self.lastRequest = request
        let response = HTTPURLResponse(url: request.url!, statusCode: Self.status, httpVersion: "HTTP/1.1",
                                       headerFields: ["Content-Type": "text/event-stream"])!
        client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: Self.body)
        client?.urlProtocolDidFinishLoading(self)
    }
    override func stopLoading() {}
}

private func stubbedClient(key: String?) -> OpenRouterClient {
    let config = URLSessionConfiguration.ephemeral
    config.protocolClasses = [StubURLProtocol.self]
    return OpenRouterClient(settings: .init(), keyProvider: { key }, session: URLSession(configuration: config))
}

private func run(_ client: OpenRouterClient, text: String = "t", instruction: String = "i",
                 model: ModelChoice = ModelChoice(id: "m", effort: nil)) async -> (pieces: [String], error: String?) {
    var pieces: [String] = []
    do {
        for try await piece in client.fix(text: text, instruction: instruction, model: model) { pieces.append(piece) }
        return (pieces, nil)
    } catch {
        return (pieces, (error as? AIError).map(aiErrorString) ?? "other: \(error)")
    }
}

private func bodyData(of request: URLRequest) -> Data {
    if let body = request.httpBody { return body }
    guard let stream = request.httpBodyStream else { return Data() }
    stream.open(); defer { stream.close() }
    var data = Data(); var buffer = [UInt8](repeating: 0, count: 4096)
    while stream.hasBytesAvailable {
        let n = stream.read(&buffer, maxLength: buffer.count)
        if n <= 0 { break }
        data.append(buffer, count: n)
    }
    return data
}

/// One test, one after the other: the stub's state is shared.
@Test func sharedAIStreamCases() async throws {
    let systemPrompt = try String(contentsOf: sharedFolder.appendingPathComponent("system-prompt.txt"), encoding: .utf8)
    var m = Mismatches()

    for c in sharedCaseList("ai-streams.json", "stream_cases") {
        let id = "stream \(c["id"] as? String ?? "?")"
        let input = c["input"] as? JSON ?? [:], expected = c["expected"] as? JSON ?? [:]
        StubURLProtocol.status = input["status"] as? Int ?? 0
        if let lines = input["lines"] as? [String] {
            StubURLProtocol.body = Data(lines.map { $0 + "\n\n" }.joined().utf8)
        } else {
            StubURLProtocol.body = Data((input["body"] as? String ?? "").utf8)
        }
        let got = await run(stubbedClient(key: "k"))
        if let error = expected["error"] as? JSON {
            m.eq(id, got.error ?? "no error", expectedErrorString(error))
            if let before = expected["pieces_before_error"] as? [String] { m.eq("\(id) pieces", got.pieces, before) }
        } else {
            m.eq(id, got.error ?? "no error", "no error")
            m.eq("\(id) pieces", got.pieces, expected["pieces"] as? [String] ?? [])
            m.eq("\(id) result", got.pieces.joined(), expected["result"] as? String ?? "")
        }
    }

    for c in sharedCaseList("ai-streams.json", "no_key_cases") {
        let id = "no-key \(c["id"] as? String ?? "?")"
        StubURLProtocol.requestCount = 0
        let key = (c["input"] as? JSON)?["key"] as? String
        let got = await run(stubbedClient(key: key))
        m.eq(id, got.error ?? "no error", "noKey")
        m.eq("\(id) requests", StubURLProtocol.requestCount, (c["expected"] as? JSON)?["requests_made"] as? Int ?? -1)
    }

    for c in sharedCaseList("ai-streams.json", "request_cases") {
        let id = "request \(c["id"] as? String ?? "?")"
        let input = c["input"] as? JSON ?? [:], model = input["model"] as? JSON ?? [:]
        StubURLProtocol.status = 200
        StubURLProtocol.body = Data("data: [DONE]\n\n".utf8)
        StubURLProtocol.lastRequest = nil
        _ = await run(stubbedClient(key: input["key"] as? String), text: input["text"] as? String ?? "",
                      instruction: input["instruction"] as? String ?? "",
                      model: ModelChoice(id: model["id"] as? String ?? "", effort: model["effort"] as? String))
        guard let request = StubURLProtocol.lastRequest,
              let body = try? JSONSerialization.jsonObject(with: bodyData(of: request)) as? JSON
        else { m.eq(id, "no request", "a request"); continue }
        let expected = c["expected"] as? JSON ?? [:], eb = expected["body"] as? JSON ?? [:]
        let messages = body["messages"] as? [JSON] ?? []
        if let headers = expected["headers"] as? [String: String] {
            for (name, value) in headers { m.eq("\(id) header \(name)", request.value(forHTTPHeaderField: name) ?? "", value) }
            m.eq("\(id) method", request.httpMethod ?? "", expected["method"] as? String ?? "")
            m.eq("\(id) path", request.url?.path.hasSuffix(expected["path_suffix"] as? String ?? "?") ?? false, true)
        }
        if let userContent = eb["user_content"] as? String {
            m.eq(id, messages.last?["content"] as? String ?? "", userContent)
            continue
        }
        m.eq("\(id) model", body["model"] as? String ?? "", eb["model"] as? String ?? "")
        m.eq("\(id) stream", body["stream"] as? Bool ?? false, true)
        if eb["reasoning_absent"] != nil {
            m.eq("\(id) no reasoning", body["reasoning"] == nil, true)
        } else {
            m.eq("\(id) reasoning", (body["reasoning"] as? JSON)?["effort"] as? String ?? "", (eb["reasoning"] as? JSON)?["effort"] as? String ?? "?")
        }
        let expectedMessages = eb["messages"] as? [JSON] ?? []
        m.eq("\(id) system message", messages.first?["content"] as? String ?? "", systemPrompt)   // '@file:../system-prompt.txt'
        m.eq("\(id) user message", messages.last?["content"] as? String ?? "", expectedMessages.last?["content"] as? String ?? "?")
    }
    m.report("ai-streams", expectingAtLeast: 82)
}
