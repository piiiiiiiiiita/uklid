import SwiftUI
import UniformTypeIdentifiers
#if os(macOS)
import AppKit
#endif

struct DiskItem: Decodable, Identifiable, Sendable {
    let path: String
    let bytes: UInt64
    var id: String { path }
}
struct Category: Decodable, Identifiable, Sendable {
    let name: String
    let bytes: UInt64
    let items: [DiskItem]
    var id: String { name }
}
struct Candidate: Decodable, Identifiable, Sendable {
    let id: UInt64
    let name, reason, path: String
    let bytes: UInt64
}

struct DevItem: Decodable, Sendable {
    let kind, path, advice: String
    let project: String?
    let bytes, reclaimable: UInt64
    let candidate: UInt64?
}

struct DevGroup: Decodable, Sendable {
    let name: String
    let path: String?
    let bytes, reclaimable: UInt64
    let node_modules_bytes: UInt64?
    let items: [Int]
}

struct BrewLinks: Decodable, Sendable {
    struct Dependency: Decodable, Sendable {
        let name: String
        let bytes: UInt64?
        let direct, exclusive: Bool
        let retained: String?
    }
    struct Project: Decodable, Sendable {
        let project, source, evidence: String
    }
    let choice_id: UInt64?
    let requested: Bool?
    let dependencies: [Dependency]
    let used_by: [String]
    let projects: [Project]
    let estimated_bytes: UInt64?
}

struct InventoryEntry: Decodable, Sendable {
    let name, status, reason: String
    let path: String?
    let bytes, unique: UInt64?
    let brew: BrewLinks?
    let docker_id, sdk_id: UInt64?
}

struct InventoryPanel: Decodable, Sendable {
    let owner, title, note: String
    let rows: [InventoryEntry]
}

struct Development: Decodable, Sendable {
    let items: [DevItem]
    let groups, projects: [DevGroup]
    let inventory: [InventoryPanel]
}

struct Report: Decodable, Sendable {
    let scope: String
    let bytes, files, skipped: UInt64
    let categories: [Category]
    let candidates: [Candidate]
    let development: Development
    var estimate: UInt64 { candidates.reduce(0) { $0 + $1.bytes } }

    func suggestions(matching text: String, selected: Set<UInt64>?) -> [Candidate] {
        let query = text.trimmingCharacters(in: .whitespacesAndNewlines)
        return candidates.filter { item in
            (selected?.contains(item.id) ?? true) &&
            (query.isEmpty || item.name.localizedStandardContains(query) || item.path.localizedStandardContains(query))
        }
    }
}

#if os(macOS)
struct SDKPreview: Decodable, Sendable {
    struct Item: Decodable, Identifiable, Sendable {
        let id, name, path, kind: String
        var action: String {
            switch kind {
            case "Trash": return "Do Koše"
            case "Rust": return "Odinstalovat · rustup"
            case "Formula": return "Odinstalovat · Homebrew"
            default: return "Trvale odebrat"
            }
        }
        let bytes: UInt64
    }
    struct Plan: Decodable, Sendable {
        let items: [Item]
        let sdk_count: Int
        let estimated_bytes, trash_bytes: UInt64
        var trashOnly: Bool { trash_bytes == estimated_bytes }
        var confirm: String {
            if trashOnly { return "Přesunout do Koše" }
            return trash_bytes > 0 ? "Potvrdit oba způsoby odebrání" : "Trvale odebrat"
        }
        var devices: Int { items.count - sdk_count }
    }
    let token: UInt64
    let plan: Plan
}

struct DockerPreview: Decodable, Sendable {
    struct Item: Decodable, Identifiable, Sendable {
        let id, name: String
        let bytes: UInt64
    }
    struct Plan: Decodable, Sendable {
        let images, cache: [Item]
        let image_bytes, cache_bytes, estimated_bytes, overlap_bytes: UInt64
        let partial: Bool
        let blocked: String?

        var estimate: String {
            let amount = size(estimated_bytes)
            return overlap_bytes == 0 ? amount : "\(size(estimated_bytes - overlap_bytes)) až \(amount)"
        }
    }
    let token: UInt64
    let plan: Plan
}

struct RemovalOutcome: Decodable, Sendable {
    let success, verified: Bool
    let removed: Int
    let cache_reclaimed: UInt64?
}

struct BrewPreview: Decodable, Sendable {
    struct Formula: Decodable, Sendable {
        let name, version: String
        let bytes: UInt64
    }
    struct Plan: Decodable, Sendable {
        let prefix: String
        let selected, dependencies: [Formula]
        let estimated_bytes: UInt64
        var dependencyBytes: UInt64 { dependencies.reduce(0) { $0 + $1.bytes } }
    }
    let token: UInt64
    let plan: Plan
}

struct BrewOutcome: Decodable, Sendable {
    let success: Bool
    let removed, unverified: [String]
}
#endif

enum Engine {
    struct Failure: Decodable, LocalizedError {
        let error: String
        var errorDescription: String? { error }
    }

    private static func decode<T: Decodable>(_ raw: UnsafeMutablePointer<CChar>?) throws -> T {
        guard let raw else { throw Failure(error: "Jádro nevrátilo výsledek. Ověřte stav novým skenem.") }
        defer { uklid_free(raw) }
        let data = Data(bytes: raw, count: strlen(raw))
        let json = JSONDecoder()
        if let problem = try? json.decode(Failure.self, from: data) { throw problem }
        return try json.decode(T.self, from: data)
    }

    static func read(_ path: String) throws -> Report {
        try decode(path.withCString { uklid_scan($0) })
    }

    #if os(macOS)
    static func sdkPreview(_ ids: Set<UInt64>) throws -> SDKPreview? {
        let json = String(decoding: try JSONEncoder().encode(ids), as: UTF8.self)
        return try decode(json.withCString { uklid_sdk_preview($0) })
    }

    static func removeSDK(_ token: UInt64) throws -> RemovalOutcome {
        try decode(uklid_sdk_remove(token) { raw in
            guard let raw else { return 0 }
            return Engine.recycle(String(cString: raw)) ? 1 : 0
        })
    }

    static func dockerPreview(_ ids: Set<UInt64>) throws -> DockerPreview? {
        let json = String(decoding: try JSONEncoder().encode(ids), as: UTF8.self)
        return try decode(json.withCString { uklid_docker_preview($0) })
    }

    static func removeDocker(_ token: UInt64) throws -> RemovalOutcome {
        try decode(uklid_docker_remove(token))
    }

    static func preview(_ ids: Set<UInt64>) throws -> BrewPreview? {
        let json = String(decoding: try JSONEncoder().encode(ids), as: UTF8.self)
        return try decode(json.withCString { uklid_brew_preview($0) })
    }

    static func uninstall(_ token: UInt64) throws -> BrewOutcome {
        try decode(uklid_brew_uninstall(token))
    }
    #endif

    private static func recycle(_ path: String) -> Bool {
        do {
            try FileManager.default.trashItem(at: URL(fileURLWithPath: path), resultingItemURL: nil)
            return true
        } catch { return false }
    }

    static func trash(_ choices: [Candidate]) -> Int {
        var count = 0
        for choice in choices {
            guard let raw = uklid_take(choice.id) else { continue }
            defer { uklid_free(raw) }
            let checked = String(cString: raw)
            guard checked.utf8.elementsEqual(choice.path.utf8) else { continue }
            if recycle(checked) { count += 1 }
        }
        return count
    }
}

struct ScanAdvice {
    let title, detail: String
    var caution = false

    static func lowSpace(available: Int?, total: Int?) -> UInt64? {
        guard let available, let total, available >= 0, total > 0,
              Double(available) / Double(total) < 0.1 else { return nil }
        return UInt64(available)
    }

    static func tips(for category: String?) -> [String] {
        let first: String
        switch category {
        case "Vývoj": first = "Po dokončení projektu zkontrolujte, která sestavení ještě potřebujete."
        case "Fotky", "Videa": first = "Velká videa a fotky zálohujte na jiný disk a ověřte, že kopie otevřete."
        case "Cache": first = "U aplikací, které to umožňují, nastavte limit velikosti cache."
        case "Programy": first = "Po aktualizaci ověřte, zda ještě potřebujete starší verzi aplikace."
        default: first = "Jednou měsíčně projděte stažené archivy a instalátory."
        }
        return [first,
                "V chatech omezte automatické stahování videí a příloh.",
                "U zálohovaných souborů v cloudu zvažte režim jen online.",
                "Po rozbalení archivu zkontrolujte, zda potřebujete obě kopie."]
    }
}

@MainActor
final class Storage: ObservableObject {
    @Published var report: Report?
    @Published var busy = false
    @Published var cleaning = false
    @Published var uninstalling = false
    @Published var removing = ""
    @Published var message = ""
    @Published var category: String?
    @Published var selection: Set<UInt64> = []
    @Published var folder: URL?
    @Published var lowSpace: UInt64?
    private var movedToTrash = false
    private var scoped = false
    private var audit = Audit(folder: nil)

    private func log(_ type: String, _ status: String, _ result: String, _ data: [String: Any]) -> Bool {
        do {
            try audit.write(type, status, result, data)
            return true
        } catch {
            message = "Nepodařilo se uložit místní deník. " + message
            return false
        }
    }

    var chosen: [Candidate] { report?.candidates.filter { selection.contains($0.id) } ?? [] }
    var selectedBytes: UInt64 { chosen.reduce(0) { $0 + $1.bytes } }

    func advice(started: Bool, stopping: Bool) -> ScanAdvice {
        if busy {
            if cleaning || uninstalling || !removing.isEmpty {
                return ScanAdvice(title: "Probíhá úklid", detail: "Počkejte na ověření výsledku a nový sken.")
            }
            return stopping
                ? ScanAdvice(title: "Zastavuji sken", detail: "Po zastavení můžete vybrat jinou složku.")
                : ScanAdvice(title: "Probíhá sken", detail: "Počkejte na výsledky. Sken nic nemaže.")
        }
        guard let report else {
            return started || folder != nil
                ? ScanAdvice(title: "Sken není dokončený", detail: "Zopakujte sken nebo vyberte jinou složku.", caution: true)
                : ScanAdvice(title: "Začněte výběrem složky", detail: "Zvolte složku, jejíž obsah chcete prověřit.")
        }
        let title, detail: String
        if !selection.isEmpty {
            title = "Před úklidem"
            detail = "Ověřte cesty a možnost obnovy všech vybraných položek."
        } else if movedToTrash {
            title = "Po přesunu do Koše"
            detail = "Před vysypáním Koše ověřte, že vše funguje."
        } else if let item = report.candidates.first {
            title = "Největší návrh ze skenu"
            detail = "Ověřte, zda lze obnovit \(item.name) (\(size(item.bytes)))."
        } else if let category = report.categories.first {
            title = report.skipped > 0 ? "Bez návrhů · vynecháno \(report.skipped.formatted())" : "Bez návrhů k úklidu"
            detail = "Projděte kategorii \(category.name) (\(size(category.bytes)))."
        } else if report.skipped > 0 {
            title = "Vynecháno \(report.skipped.formatted())"
            detail = "Ověřte přístup ke složce a zopakujte sken."
        } else {
            title = "Žádná započítaná data"
            detail = "Zkuste prohledat jinou složku."
        }
        if let lowSpace {
            return ScanAdvice(title: "Málo místa · zbývá \(size(lowSpace))", detail: detail, caution: true)
        }
        return ScanAdvice(title: title, detail: detail, caution: report.files == 0 && report.skipped > 0)
    }

    func setFolder(_ url: URL?) {
        guard !busy else { return }
        if scoped { folder?.stopAccessingSecurityScopedResource() }
        folder = url
        scoped = url?.startAccessingSecurityScopedResource() ?? false
        scan()
    }

    func scan(note: String = "", movedToTrash: Bool = false) {
        guard !busy else { return }
        let path = folder?.path ?? ""
        selection.removeAll()
        category = nil
        report = nil
        lowSpace = nil
        self.movedToTrash = movedToTrash
        message = note
        audit = Audit(folder: folder)
        _ = log("scan", "ok", "Zahájen sken bez mazání.", [:])
        busy = true
        uklid_begin()
        Task {
            do {
                let (value, space) = try await Task.detached(priority: .userInitiated) {
                    let report = try Engine.read(path)
                    let url = URL(fileURLWithPath: path.isEmpty ? NSHomeDirectory() : path, isDirectory: true)
                    let volume = try? url.resourceValues(forKeys: [.volumeAvailableCapacityKey, .volumeTotalCapacityKey])
                    return (report, ScanAdvice.lowSpace(available: volume?.volumeAvailableCapacity, total: volume?.volumeTotalCapacity))
                }.value
                lowSpace = space
                report = value
                _ = log("scan", value.skipped == 0 ? "ok" : "partial", "Dokončen sken přístupných dat.", [
                    "scanned_bytes": value.bytes, "files": value.files, "skipped": value.skipped,
                    "estimated_bytes": value.estimate, "candidates": value.candidates.count,
                    "project_count": value.development.projects.count,
                    "project_estimate_bytes": value.development.projects.reduce(UInt64(0)) { $0 + $1.reclaimable },
                    "inventory_counts": Dictionary(uniqueKeysWithValues: value.development.inventory.map { ($0.title, $0.rows.count) }),
                    "development_bytes": Dictionary(uniqueKeysWithValues: value.development.groups.map { ($0.name, $0.bytes) }),
                    "category_bytes": Dictionary(uniqueKeysWithValues: value.categories.map { ($0.name, $0.bytes) })
                ])
            } catch {
                message = [note, error.localizedDescription].filter { !$0.isEmpty }.joined(separator: " ")
                _ = log("scan", error.localizedDescription == "Sken byl zastaven." ? "skipped" : "failed", "Sken nedokončen.", ["files_progress":uklid_progress()])
            }
            busy = false
        }
    }

    #if os(macOS)
    func removeDocker(_ preview: DockerPreview) {
        let plan = preview.plan
        let total = plan.images.count + plan.cache.count
        guard !busy, folder == nil, plan.blocked == nil, total > 0 else { return }
        category = nil
        let counts: [String: Any] = ["docker_images": plan.images.count, "build_cache": plan.cache.count,
                                     "estimated_bytes": plan.estimated_bytes, "overlap_bytes": plan.overlap_bytes,
                                     "partial_estimate": plan.partial]
        remove("Docker", total, counts) { try Engine.removeDocker(preview.token) }
    }

    func removeSDK(_ preview: SDKPreview) {
        let plan = preview.plan
        guard !busy, folder == nil, !plan.items.isEmpty else { return }
        category = nil
        let counts: [String: Any] = ["sdk_packages": plan.sdk_count, "devices": plan.devices, "trash_bytes": plan.trash_bytes,
                                     "estimated_bytes": plan.estimated_bytes]
        remove("SDK a simulátory", plan.items.count, counts) { try Engine.removeSDK(preview.token) }
    }

    private func remove(_ title: String, _ total: Int, _ data: [String: Any],
                        action: @escaping @Sendable () throws -> RemovalOutcome) {
        var counts = data
        guard log("plan", "ok", "\(title) · potvrzeno odebrání podle náhledu.", counts) else { return }
        busy = true
        removing = title
        message = ""
        uklid_begin()
        Task {
            do {
                let result = try await Task.detached(priority: .userInitiated) {
                    try action()
                }.value
                let status = result.success ? "ok" : result.removed > 0 ? "partial" : "failed"
                message = "\(title) · ověřeno odebrání \(result.removed) z \(total) položek."
                if !result.success { message += " Zbytek nelze potvrdit. Zkontrolujte nový sken." }
                if let bytes = result.cache_reclaimed {
                    counts["cache_reclaimed_bytes"] = bytes
                    message += " Docker hlásí za build cache \(size(bytes))."
                }
                counts["removed"] = result.removed
                _ = log("cleanup", status, "\(title) · výsledek cíleného odebrání.", counts)
                _ = log("verify", result.verified ? status : "blocked", "\(title) · kontrola odebraných položek.", counts)
            } catch {
                message = error.localizedDescription
                _ = log("cleanup", "blocked", "Odebrání nelze potvrdit. Následuje nový sken.", counts)
            }
            removing = ""
            busy = false
            scan(note: message)
        }
    }

    func uninstall(_ preview: BrewPreview) {
        let plan = preview.plan
        guard !busy, folder == nil, !plan.selected.isEmpty else { return }
        category = nil
        let counts: [String: Any] = ["homebrew_selected": plan.selected.count,
                                     "dependencies": plan.dependencies.count,
                                     "estimated_bytes": plan.estimated_bytes]
        guard log("plan", "ok", "Potvrzena trvalá odinstalace vybraných formulí včetně uvedených závislostí.", counts) else { return }
        message = ""
        busy = true
        uninstalling = true
        uklid_begin()
        Task {
            do {
                let result = try await Task.detached(priority: .userInitiated) {
                    try Engine.uninstall(preview.token)
                }.value
                let ok = result.success && result.unverified.isEmpty
                let status = ok ? "ok" : result.removed.isEmpty ? "failed" : "partial"
                let total = plan.selected.count + plan.dependencies.count
                let summary = "Homebrew · odebráno \(result.removed.count) z \(total) formulí."
                message = summary
                if !result.success { message += " Homebrew ohlásil chybu." }
                if !result.unverified.isEmpty {
                    message += " Odebrání se nepodařilo ověřit u " + result.unverified.joined(separator: ", ") + "."
                }
                var outcome = counts
                outcome["removed"] = result.removed.count
                outcome["unverified"] = result.unverified.count
                outcome["command_ok"] = result.success
                _ = log("cleanup", status, summary, outcome)
                _ = log("verify", status, "Kontrola původních verzí v Cellar po příkazu Homebrew.", outcome)
            } catch {
                message = error.localizedDescription
                _ = log("cleanup", "blocked", "Odinstalace nebyla potvrzena jádrem. Následuje nový sken.", counts)
            }
            uninstalling = false
            busy = false
            scan(note: message)
        }
    }
    #endif

    func clean(_ items: [Candidate]) {
        let ids = Set(items.map(\.id))
        guard !busy, !ids.isEmpty, ids.count == items.count, ids.isSubset(of: selection) else { return }
        let projects = report?.development.projects.filter { group in
            group.items.contains { index in
                guard let id = report?.development.items[index].candidate else { return false }
                return ids.contains(id)
            }
        }.count ?? 0
        let plan: [String: Any] = ["items": items.count, "project_count": projects,
                                  "estimated_bytes": items.reduce(UInt64(0)) { $0 + $1.bytes }, "rules": items.map(\.name)]
        guard log("plan", "ok", "Potvrzen přesun vybraných obnovitelných dat do Koše.", plan) else { return }
        category = nil
        busy = true
        cleaning = true
        Task {
            let count = await Task.detached(priority: .userInitiated) { Engine.trash(items) }.value
            cleaning = false
            busy = false
            let skipped = items.count - count
            var text = "V Koši \(count) z \(items.count)."
            if skipped > 0 { text += " Některé položky se změnily, jsou používané nebo přesun nelze ověřit." }
            let status = skipped == 0 ? "ok" : count == 0 ? "skipped" : "partial"
            message = text
            _ = log("cleanup", status, text, ["moved":count,"skipped":skipped])
            let missing = items.filter { !FileManager.default.fileExists(atPath: $0.path) }.count
            _ = log("verify", missing == count && skipped == 0 ? "ok" : "partial", "Kontrola původních cest. Koš nebyl vysypán.", ["not_found":missing])
            scan(note: message, movedToTrash: count > 0)
        }
    }
}

#if os(macOS)
func adaptive(_ light: Int, _ dark: Int) -> Color {
    Color(nsColor: NSColor(name: nil) { appearance in
        let hex = appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? dark : light
        return NSColor(srgbRed: CGFloat(hex >> 16) / 255, green: CGFloat(hex >> 8 & 255) / 255,
                       blue: CGFloat(hex & 255) / 255, alpha: 1)
    })
}

let canvas = adaptive(0xFAFAFD, 0x14151C)
let surface = adaptive(0xFFFFFF, 0x1E202A)
let accent = adaptive(0x5944C7, 0xB7ACFF)
let secondaryText = adaptive(0x515B77, 0xBAC6E5)
let muted = adaptive(0x626578, 0xB1B5CA)
let hairline = adaptive(0xE6E6EF, 0x353845)
let warning = adaptive(0x985109, 0xFFC67F)
let positive = adaptive(0x04725C, 0x7EDDCC)
#else
let canvas = Color(red: 0.054, green: 0.070, blue: 0.112)
let surface = Color(red: 0.092, green: 0.114, blue: 0.170)
let accent = Color(red: 1, green: 0.806, blue: 0.362)
let secondaryText = Color(red: 0.702, green: 0.782, blue: 1)
let muted = Color(red: 0.672, green: 0.716, blue: 0.797)

let hairline = Color.white.opacity(0.12)
let warning = Color.orange
let positive = Color.mint
#endif

func size(_ bytes: UInt64) -> String {
    bytes == 0 ? "0 B" : ByteCountFormatter.string(fromByteCount: Int64(clamping: bytes), countStyle: .decimal)
}

func symbol(_ kind: String) -> String {
    switch kind {
    case "Programy": return "square.grid.2x2"
    case "Vývoj": return "chevron.left.forwardslash.chevron.right"
    case "Cache": return "tray.2"
    case "Fotky": return "photo"
    case "Videa": return "film"
    case "Hudba": return "music.note"
    case "Dokumenty": return "doc.text"
    case "Archivy": return "archivebox"
    case "Stažené": return "arrow.down.circle"
    default: return "folder"
    }
}

struct Reveal: View {
    let path: String
    #if os(iOS)
    @State private var location = false
    #endif
    var body: some View {
        Button {
            #if os(macOS)
            NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)])
            #else
            location = true
            #endif
        } label: {
            Image(systemName: "folder")
                #if os(iOS)
                .frame(width: 44, height: 44)
                #else
                .frame(width: 36, height: 36)
                #endif
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .foregroundStyle(secondaryText)
        .help("Ukázat umístění")
        .accessibilityLabel("Ukázat umístění \(URL(fileURLWithPath: path).lastPathComponent)")
        #if os(iOS)
        .sheet(isPresented: $location) {
            let file = URL(fileURLWithPath: path)
            let parent = file.deletingLastPathComponent()
            NavigationStack {
                List {
                    Section("Složka") { Text(parent.path).textSelection(.enabled) }
                    Section("Vybraná položka") {
                        Label(file.lastPathComponent, systemImage: "checkmark.circle.fill")
                        ShareLink(item: file)
                    }
                    Section("Další položky ve složce") {
                        ForEach(siblings(parent, excluding: file.lastPathComponent), id: \.self) {
                            Text($0).lineLimit(1)
                        }
                    }
                }
                .navigationTitle(parent.lastPathComponent)
                .toolbar { Button("Hotovo") { location = false } }
            }
        }
        #endif
    }
    #if os(iOS)
    private func siblings(_ parent: URL, excluding name: String) -> [String] {
        guard let entries = FileManager.default.enumerator(at: parent, includingPropertiesForKeys: nil,
                                                            options: [.skipsSubdirectoryDescendants, .skipsHiddenFiles]) else { return [] }
        return entries.lazy.compactMap { ($0 as? URL)?.lastPathComponent }.filter { $0 != name }.prefix(30).sorted()
    }
    #endif
}
