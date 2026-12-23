import SwiftUI
import FixMyWordsCore

private struct KeyStatus {
    let ok: Bool
    let text: String
}

private enum KeySlot { case saved, draft }

struct AISettingsView: View {
    let keychain: KeychainStore
    @State private var keyDraft = ""
    @State private var savedKeyEnding: String?      // nil: no key is saved
    @State private var savedStatus: KeyStatus?
    @State private var draftStatus: KeyStatus?
    @State private var draftRejected = false        // OpenRouter refused what's in the box
    @State private var checking: KeySlot?
    @State private var confirmRemove = false
    @State private var catalogue: [CatalogueModel] = []
    @State private var catalogueError: String?

    var body: some View {
        @Bindable var settings = AppSettings.shared
        Form {
            if let savedKeyEnding {
                Section("OpenRouter key") { savedKeyRow(ending: savedKeyEnding) }
            }
            Section { keyBox } header: {
                if savedKeyEnding == nil { Text("OpenRouter key") }
            } footer: {
                Text("Get a key at [openrouter.ai/keys](https://openrouter.ai/keys). It is stored in this Mac's Keychain.")
                    .font(.caption).foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .accessibilityIdentifier("settings.keyGuide")
            }
            Section("Main model") {
                ModelPicker(modelID: $settings.primaryModel, effort: $settings.primaryEffort, catalogue: catalogue,
                            identifier: "settings.primary")
            }
            Section("Backup model (used when the main model fails)") {
                ModelPicker(modelID: $settings.backupModel, effort: $settings.backupEffort, catalogue: catalogue,
                            identifier: "settings.backup")
            }
            if let catalogueError {
                Text(verbatim: catalogueError).font(.caption).foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
        .onAppear { showSavedKey(keychain.read()) }
        // Nothing goes to OpenRouter, the model list included, until a key is saved.
        .task { if keychain.read() != nil { await loadCatalogue() } }
    }

    private func savedKeyRow(ending: String) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 4) {
                Text("Saved key").font(.caption).foregroundStyle(.secondary)
                Text(verbatim: "sk-or-••••••••\(ending)").monospaced()
                    .accessibilityLabel("Saved key ending in \(ending)")
                    .accessibilityIdentifier("settings.savedKey")
                statusLine(savedStatus, isChecking: checking == .saved)
                    .accessibilityIdentifier("settings.savedKeyStatus")
            }
            Spacer()
            Button("Test key") { Task { await testSavedKey() } }
                .accessibilityIdentifier("settings.testKey")
            Button("Remove") { confirmRemove = true }
                .accessibilityIdentifier("settings.removeKey")
                .confirmationDialog("Remove this key?", isPresented: $confirmRemove) {
                    Button("Remove key", role: .destructive) { removeKey() }
                } message: {
                    Text("Fix My Words can't fix any text until you add another one. The key stays in your OpenRouter account.")
                }
        }
        .disabled(checking != nil)
    }

    private var keyBox: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(savedKeyEnding == nil ? "Add your key" : "Replace it with a new key")
                .font(.caption).foregroundStyle(.secondary)
            HStack {
                SecureField("OpenRouter key", text: $keyDraft, prompt: Text("Paste your key here (sk-or-…)"))
                    .labelsHidden()
                    .textFieldStyle(.roundedBorder)     // a grouped form draws no box of its own
                    .onSubmit { if canUseDraft { Task { await useDraft() } } }
                    .onChange(of: keyDraft) { draftStatus = nil; draftRejected = false }
                    .accessibilityIdentifier("settings.key")
                PasteButton(payloadType: String.self) { strings in keyDraft = strings.first.map(trimmed) ?? "" }
                    .accessibilityIdentifier("settings.pasteKey")
            }
            statusLine(draftStatus, isChecking: checking == .draft)
                .accessibilityIdentifier("settings.draftKeyStatus")
            HStack {
                Spacer()
                Button("Test key") { Task { await testDraft() } }
                    .disabled(trimmed(keyDraft).isEmpty)
                    .accessibilityIdentifier("settings.testNewKey")
                Button(useDraftLabel) { Task { await useDraft() } }
                    .buttonStyle(.borderedProminent)
                    .disabled(!canUseDraft)
                    .accessibilityIdentifier("settings.saveKey")
            }
        }
        .disabled(checking != nil)
    }

    @ViewBuilder
    private func statusLine(_ status: KeyStatus?, isChecking: Bool) -> some View {
        if isChecking {
            Text("Testing…").foregroundStyle(.secondary)
        } else if let status {
            Label {
                Text(verbatim: status.text).fixedSize(horizontal: false, vertical: true)
            } icon: {
                Image(systemName: status.ok ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                    .foregroundStyle(status.ok ? .green : .orange)
            }
        }
    }

    private var useDraftLabel: String { savedKeyEnding == nil ? "Add key" : "Replace key" }
    private var canUseDraft: Bool { !trimmed(keyDraft).isEmpty && !draftRejected && checking == nil }
    private func trimmed(_ text: String) -> String { text.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// Keeps only the last four characters for display; the key itself stays in the Keychain.
    private func showSavedKey(_ key: String?) {
        savedKeyEnding = key.map { $0.count >= 12 ? String($0.suffix(4)) : "" }
    }

    private func testSavedKey() async {
        guard let key = keychain.read() else { return }
        savedStatus = nil
        let failure = await check(key, slot: .saved)
        savedStatus = failure.map { KeyStatus(ok: false, text: FixFailure($0).message) } ?? KeyStatus(ok: true, text: "Key works")
    }

    private func testDraft() async {
        let failure = await check(trimmed(keyDraft), slot: .draft)
        if let failure { showDraftFailure(failure) }
        else { draftStatus = KeyStatus(ok: true, text: "This key works. Click \(useDraftLabel) to use it.") }
    }

    /// Checks the key before saving it, so a mistyped key never replaces one that works.
    /// Only a key OpenRouter rejects is refused: with no network, say, the key is saved and the message says why the test failed.
    private func useDraft() async {
        let key = trimmed(keyDraft)
        let failure = await check(key, slot: .draft)
        if let failure, isRejection(failure) { return showDraftFailure(failure) }
        do {
            try keychain.save(key)
        } catch {
            AppLog.error("settings save key", error)
            draftStatus = KeyStatus(ok: false, text: "Couldn't save the key to the Keychain.")
            return
        }
        AppLog.info("settings", "key saved")
        keyDraft = ""
        showSavedKey(key)
        savedStatus = failure.map { KeyStatus(ok: false, text: "Saved, but the test failed. \(FixFailure($0).message)") }
            ?? KeyStatus(ok: true, text: "Key works")
        await loadCatalogue()
    }

    private func removeKey() {
        keychain.delete()
        let remaining = keychain.read()
        AppLog.info("settings", "key removed=\(remaining == nil)")
        showSavedKey(remaining)
        savedStatus = remaining == nil ? nil : KeyStatus(ok: false, text: "Couldn't remove the key from the Keychain.")
        draftStatus = nil       // its message may name the Replace key button
    }

    private func showDraftFailure(_ error: Error) {
        draftRejected = isRejection(error)
        draftStatus = KeyStatus(ok: false, text: draftRejected
            ? "OpenRouter didn't accept this key." + (savedKeyEnding == nil ? "" : " Your saved key hasn't changed.")
            : FixFailure(error).message)
    }

    private func isRejection(_ error: Error) -> Bool {
        if case AIError.unauthorized = error { true } else { false }
    }

    /// Asks OpenRouter about a key. Returns nil when it works.
    private func check(_ key: String, slot: KeySlot) async -> Error? {
        checking = slot
        defer { checking = nil }
        do {
            try await OpenRouterCatalogue.testKey(key, baseURL: AppSettings.shared.openRouterSettings.baseURL)
            AppLog.info("settings", "Test key result=ok")
            return nil
        } catch {
            AppLog.error("settings Test key result=error", error)
            return error
        }
    }

    private func loadCatalogue() async {
        guard catalogue.isEmpty else { return }
        do {
            catalogue = try await OpenRouterCatalogue.models(baseURL: AppSettings.shared.openRouterSettings.baseURL)
            catalogueError = nil
            AppLog.info("settings", "model list loaded count=\(catalogue.count)")
        } catch {
            AppLog.error("model list", error)
            catalogueError = "Couldn't load OpenRouter's model list, so model ids are typed by hand."
        }
    }
}

private struct ModelPicker: View {
    @Binding var modelID: String
    @Binding var effort: String?
    let catalogue: [CatalogueModel]
    let identifier: String

    var body: some View {
        Group { pickers }
            // A saved level the model doesn't offer would make OpenRouter refuse every request, silently sending
            // each fix to the backup. Correct it once the list is known.
            .onChange(of: catalogue, initial: true) { correctSavedEffort() }
    }

    private func correctSavedEffort() {
        guard let entry = catalogue.first(where: { $0.id == modelID }) else { return }
        if let effort, entry.efforts.contains(effort) { return }
        if effort == nil, entry.efforts.isEmpty { return }
        effort = entry.defaultEffort
    }

    @ViewBuilder private var pickers: some View {
        let entry = catalogue.first { $0.id == modelID }
        if catalogue.isEmpty {
            // Typed by hand: the old model's level may not apply, so send none until the list can be checked.
            TextField("Model id", text: Binding(get: { modelID }, set: { modelID = $0; effort = nil }))
        } else {
            Picker("Model", selection: Binding(get: { modelID }, set: { newID in
                modelID = newID
                effort = catalogue.first { $0.id == newID }?.defaultEffort   // lowest level it allows
            })) {
                if entry == nil { Text(modelID).tag(modelID) }
                ForEach(catalogue) { Text($0.name).tag($0.id) }
            }
            .accessibilityIdentifier("\(identifier).model")
        }
        // No `reasoning` object in the catalogue: no picker, and the request leaves `reasoning` out.
        let efforts = entry.map(\.efforts) ?? (catalogue.isEmpty ? CatalogueModel.allEfforts : [])
        if !efforts.isEmpty {
            Picker("Thinking", selection: $effort) {
                if entry == nil { Text("Not sent").tag(String?.none) }
                ForEach(efforts, id: \.self) { Text($0 == "none" ? "Off" : $0.capitalized).tag(Optional($0)) }
            }
            .accessibilityIdentifier("\(identifier).effort")
        }
    }
}

/// One entry from `GET /api/v1/models`, cut down to what the pickers need.
struct CatalogueModel: Identifiable, Decodable, Equatable {
    struct Reasoning: Decodable, Equatable {
        let supportedEfforts: [String]?
        let mandatory: Bool?
        enum CodingKeys: String, CodingKey { case supportedEfforts = "supported_efforts", mandatory }
    }

    static let allEfforts = ["max", "xhigh", "high", "medium", "low", "minimal", "none"]   // highest first, like the catalogue

    let id: String
    let name: String
    let reasoning: Reasoning?

    /// The thinking levels to offer. "none" (Off) only when listed and thinking isn't mandatory.
    /// A null `supported_efforts` means every value is accepted (OpenRouter reasoning docs).
    var efforts: [String] {
        guard let reasoning else { return [] }
        let listed = reasoning.supportedEfforts ?? Self.allEfforts
        return reasoning.mandatory == true ? listed.filter { $0 != "none" } : listed
    }

    /// `none` where allowed, otherwise the lowest listed level (the last entry); nil with no `reasoning` object.
    var defaultEffort: String? {
        efforts.contains("none") ? "none" : efforts.last
    }
}

enum OpenRouterCatalogue {
    private struct ModelList: Decodable { let data: [CatalogueModel] }
    private static let session = URLSession(configuration: .ephemeral)   // no cookies or cached responses on disk

    static func models(baseURL: URL) async throws -> [CatalogueModel] {
        let (data, response) = try await session.data(from: baseURL.appending(path: "models"))
        try check(response)
        return try JSONDecoder().decode(ModelList.self, from: data).data.sorted { $0.name < $1.name }
    }

    /// `GET /api/v1/key` answers 200 for a working key.
    static func testKey(_ key: String, baseURL: URL) async throws {
        var request = URLRequest(url: baseURL.appending(path: "key"))
        request.setValue("Bearer \(key)", forHTTPHeaderField: "Authorization")
        let (_, response) = try await session.data(for: request)
        try check(response)
    }

    private static func check(_ response: URLResponse) throws {
        guard let status = (response as? HTTPURLResponse)?.statusCode else { throw AIError.network }
        switch status {
        case 200: return
        case 401: throw AIError.unauthorized
        case 402: throw AIError.outOfCredit
        case 429: throw AIError.rateLimited
        default: throw AIError.server(status)
        }
    }
}
