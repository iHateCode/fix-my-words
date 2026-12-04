import Foundation
import Testing
@testable import FixMyWordsCore

@MainActor private func freshDirectory() -> URL {
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    return dir
}

/// Case-file commands, with '@repeat:' instructions built.
private func expandedCommands(_ json: Any?) -> [JSON] {
    (json as? [JSON] ?? []).map { c in
        var c = c
        if let s = c["instruction"] as? String { c["instruction"] = expandRepeat(s) }
        return c
    }
}

private func commands(_ json: Any?) -> [Command] {
    expandedCommands(json).compactMap { c in
        guard let data = try? JSONSerialization.data(withJSONObject: c) else { return nil }
        return try? JSONDecoder().decode(Command.self, from: data)
    }
}

private func describe(_ cs: [Command]) -> [String] {
    cs.map { "\($0.id.uuidString)|\($0.name)|\($0.instruction)|\($0.applyInstantly)|\($0.builtInID ?? "-")" }
}

@MainActor private func writeFile(_ input: JSON, to url: URL) throws {
    if let raw = input["file_raw"] as? String { try Data(raw.utf8).write(to: url); return }
    guard var file = input["file"] else { return }
    if var object = file as? JSON, object["commands"] is [JSON] {
        object["commands"] = expandedCommands(object["commands"])
        file = object
    }
    try JSONSerialization.data(withJSONObject: file).write(to: url)
}

@Test @MainActor func sharedCommandFileCases() throws {
    var m = Mismatches()

    for c in sharedCaseList("command-files.json", "import_cases") {
        let id = "import \(c["id"] as? String ?? "?")"
        let input = c["input"] as? JSON ?? [:], expected = c["expected"] as? JSON ?? [:]
        let dir = freshDirectory()
        let store = CommandStore(directory: dir)
        if let before = input["store_before"] { try store.save(commands(before)) }
        let file = dir.appendingPathComponent("in.json")
        try writeFile(input, to: file)
        var got = "ok"
        do { try store.importFile(file) }
        catch let error as CommandImportError {
            switch error {
            case .unsupportedVersion(let v): got = "unsupportedVersion:\(v)"
            case .empty: got = "empty"
            case .invalidCommand(let name): got = "invalidCommand:\(name)"
            }
        } catch { got = "unreadable" }
        if let error = expected["error"] as? JSON {
            var want = error["kind"] as? String ?? "?"
            if let version = error["version"] as? Int { want += ":\(version)" }
            if let name = error["name"] as? String { want += ":\(name)" }
            m.eq(id, got, want)
            if let after = expected["commands_after"] { m.eq("\(id) store after", describe(store.commands), describe(commands(after))) }
        } else {
            m.eq(id, got, "ok")
            m.eq("\(id) commands", describe(store.commands), describe(commands(expected["commands"])))
        }
    }

    for c in sharedCaseList("command-files.json", "export_cases") {
        let id = "export \(c["id"] as? String ?? "?")"
        let input = c["input"] as? JSON ?? [:], expected = c["expected"] as? JSON ?? [:]
        let dir = freshDirectory()
        let store = CommandStore(directory: dir)
        try store.save(commands(input["store"]))
        let file = dir.appendingPathComponent("out.json")
        try store.exportFile(to: file)
        let got = try JSONSerialization.jsonObject(with: Data(contentsOf: file)) as? JSON ?? [:]
        let want = expected["file"] as? JSON ?? [:]
        m.eq("\(id) version", got["version"] as? Int ?? -1, want["version"] as? Int ?? -2)
        // By value; UUID case ignored.
        let normalise = { (list: Any?) -> [NSDictionary] in
            (list as? [JSON] ?? []).map { c in var c = c; c["id"] = (c["id"] as? String)?.uppercased(); return c as NSDictionary }
        }
        m.eq("\(id) commands", normalise(got["commands"]), normalise(want["commands"]))
        if input["then_import_into_empty_store"] != nil {
            let second = CommandStore(directory: freshDirectory())
            try second.importFile(file)
            m.eq("\(id) re-import", describe(second.commands), describe(commands(expected["commands_after_import"])))
        }
    }

    for c in sharedCaseList("command-files.json", "reset_cases") {
        let id = "reset \(c["id"] as? String ?? "?")"
        let input = c["input"] as? JSON ?? [:], expected = c["expected"] as? JSON ?? [:]
        let store = CommandStore(directory: freshDirectory())
        let list = commands(input["store"])
        try store.save(list)
        if let target = list.first(where: { $0.id.uuidString == input["reset_id"] as? String }) { try store.resetToDefault(target) }
        else { m.eq("\(id) target exists", false, true) }
        m.eq(id, describe(store.commands), describe(commands(expected["commands"])))
    }

    for c in sharedCaseList("command-files.json", "load_cases") {
        let id = "load \(c["id"] as? String ?? "?")"
        let input = c["input"] as? JSON ?? [:], expected = c["expected"] as? JSON ?? [:]
        let dir = freshDirectory()
        if input["file"] as? String != "absent" { try writeFile(input, to: dir.appendingPathComponent("commands.json")) }
        m.eq(id, describe(CommandStore(directory: dir).commands), describe(commands(expected["commands"])))
    }
    m.report("command-files", expectingAtLeast: 47)
}
