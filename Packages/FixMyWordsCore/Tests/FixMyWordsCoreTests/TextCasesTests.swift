import Foundation
import Testing
@testable import FixMyWordsCore

@Test func sharedWordDiffCases() {
    var m = Mismatches()
    for c in sharedCaseList("word-diff.json", "cases") {
        let id = "word-diff \(c["id"] as? String ?? "?")"
        let input = c["input"] as? [String: String] ?? [:]
        m.eq(id, spanStrings(WordDiff.spans(from: input["old"] ?? "", to: input["new"] ?? "")), spanStrings(json: c["expected"]))
    }
    m.report("word-diff", expectingAtLeast: 16)
}

@Test func sharedCleanUpCases() {
    let file = loadSharedCases("clean-up.json")
    var m = Mismatches()
    for c in (file["clean"] as? JSON)?["cases"] as? [JSON] ?? [] {
        m.eq("clean \(c["id"] as? String ?? "?")", PromptBuilder.clean(c["input"] as? String ?? ""), c["expected"] as? String ?? "")
    }
    for c in (file["split_edges"] as? JSON)?["cases"] as? [JSON] ?? [] {
        let e = PromptBuilder.splitEdges(c["input"] as? String ?? "")
        let w = c["expected"] as? [String: String] ?? [:]
        m.eq("split_edges \(c["id"] as? String ?? "?")", [e.lead, e.core, e.trail], [w["lead"] ?? "?", w["core"] ?? "?", w["trail"] ?? "?"])
    }
    for c in (file["straighten_quotes"] as? JSON)?["cases"] as? [JSON] ?? [] {
        let i = c["input"] as? [String: String] ?? [:]
        m.eq("straighten \(c["id"] as? String ?? "?")", PromptBuilder.straightenQuotes(i["answer"] ?? "", original: i["original"] ?? ""), c["expected"] as? String ?? "")
    }
    for c in (file["clean_if_safe"] as? JSON)?["cases"] as? [JSON] ?? [] {
        let i = c["input"] as? [String: String] ?? [:]
        m.eq("clean_if_safe \(c["id"] as? String ?? "?")", PromptBuilder.cleanIfSafe(i["answer"] ?? "", original: i["original"] ?? ""), c["expected"] as? String ?? "")
    }
    m.report("clean-up", expectingAtLeast: 39)
}
