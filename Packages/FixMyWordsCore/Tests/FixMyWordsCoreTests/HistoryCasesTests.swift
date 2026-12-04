import Foundation
import Testing
@testable import FixMyWordsCore

@Test @MainActor func sharedHistoryCases() throws {
    var m = Mismatches()
    let file = loadSharedCases("history.json")

    /// Writes the case's entries with dates made from their ages, then opens a store on them.
    func open(_ input: JSON) throws -> (HistoryStore, URL) {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let url = dir.appendingPathComponent("history.json")
        if let raw = input["file_raw"] as? String {
            try Data(raw.utf8).write(to: url)
        } else if let entries = input["file"] as? [JSON] {
            let stored = entries.map { e in
                HistoryEntry(date: Date.now.addingTimeInterval(-Double(e["age_seconds"] as? Int ?? 0)),
                             commandName: e["commandName"] as? String ?? "", original: e["original"] as? String ?? "",
                             result: e["result"] as? String ?? "")
            }
            try JSONEncoder().encode(stored).write(to: url)
        }
        return (HistoryStore(directory: dir), url)
    }
    func onDisk(_ url: URL) -> Int {
        (try? JSONDecoder().decode([HistoryEntry].self, from: Data(contentsOf: url)).count) ?? -1
    }
    func shown(_ h: HistoryStore) -> [String] { h.entries.map { "\($0.commandName)|\($0.original)|\($0.result)" } }
    func wanted(_ list: Any?) -> [String] {
        (list as? [JSON] ?? []).map { "\($0["commandName"] as? String ?? "?")|\($0["original"] as? String ?? "?")|\($0["result"] as? String ?? "?")" }
    }

    for key in ["load_cases", "add_cases", "clear_cases", "search_cases"] {
        for c in file[key] as? [JSON] ?? [] {
            let id = "history \(c["id"] as? String ?? "?")"
            let input = c["input"] as? JSON ?? [:], expected = c["expected"] as? JSON ?? [:]
            let (store, url) = try open(input)
            if let enabled = input["enabled"] as? Bool { store.isEnabled = enabled }
            if let add = input["add"] as? JSON {
                store.add(original: add["original"] as? String ?? "", result: add["result"] as? String ?? "",
                          commandName: add["commandName"] as? String ?? "")
            }
            if key == "clear_cases" { store.clear() }
            if let query = input["query"] as? String { m.eq(id, store.search(query).map(\.original), expected["originals"] as? [String] ?? ["?"]) }
            if let visible = expected["visible"] { m.eq("\(id) visible", shown(store), wanted(visible)) }
            if let n = expected["file_entries_after_load"] as? Int { m.eq("\(id) file entries", onDisk(url), n) }
            if let n = expected["file_entries_after"] as? Int { m.eq("\(id) file entries", onDisk(url), n) }
            if let seconds = expected["newest_age_seconds_at_most"] as? Int, let newest = store.entries.first {
                m.eq("\(id) newest age", Date.now.timeIntervalSince(newest.date) <= Double(seconds), true)
            }
            store.isEnabled = true     // the setting lives in UserDefaults; leave it as the default
        }
    }
    m.report("history", expectingAtLeast: 20)
}
