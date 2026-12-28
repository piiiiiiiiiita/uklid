import SwiftUI
import UniformTypeIdentifiers

#if os(macOS)
private final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationWillTerminate(_ notification: Notification) {
        let id = "local.uklid.app"
        guard Bundle.main.bundleIdentifier == id,
              NSRunningApplication.runningApplications(withBundleIdentifier: id).count <= 1 else { return }

        var path = [CChar](repeating: 0, count: Int(PATH_MAX))
        let length = confstr(_CS_DARWIN_USER_CACHE_DIR, &path, path.count)
        guard length > 1, length <= path.count else { return }
        let manager = FileManager.default
        let root = manager.string(withFileSystemRepresentation: path, length: length - 1)
        let cache = URL(fileURLWithPath: root).appendingPathComponent(id)
        guard (try? cache.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) == false else { return }
        for name in ["com.apple.metal", "com.apple.metalfe"] {
            let directory = cache.appendingPathComponent(name)
            guard (try? directory.resourceValues(forKeys: [.fileResourceTypeKey]).fileResourceType) == .directory else { continue }
            try? manager.removeItem(at: directory)
        }
        // rmdir preserves any other entries in the app's cache.
        rmdir(cache.path)
    }
}
#endif

@main
struct Uklid: App {
    #if os(macOS)
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    #endif

    var body: some Scene {
        #if os(macOS)
        Window("Úklid", id: "main") {
            Dashboard().frame(minWidth: 790, minHeight: 600)
        }
        .defaultSize(width: 1180, height: 820)
        .windowStyle(.hiddenTitleBar)
        #else
        WindowGroup { Dashboard() }
        #endif
    }
}

private struct DevelopmentView: View {
    let data: Development
    let total: UInt64
    @ObservedObject var model: Storage
    #if os(macOS)
    @State private var brewIDs: Set<UInt64> = []
    @State private var preview: BrewPreview?
    @State private var reviewing = false
    @State private var brewError = ""
    @State private var sdkIDs: Set<UInt64> = []
    @State private var sdk: SDKPreview?
    @State private var sdkError = ""
    @State private var reviewSDK = false
    @State private var dockerIDs: Set<UInt64> = []
    @State private var docker: DockerPreview?
    @State private var dockerBusy = false
    @State private var dockerError = ""
    @State private var reviewDocker = false
    #endif
    @State private var query = ""
    @State var tab = 0
    @State private var section = 0
    private var projects: Bool { tab == 1 }
    @State private var opened: DevGroup?
    @State private var savingsOnly = false
    @State private var reviewProjects = false

    private func matches(_ name: String, _ path: String?) -> Bool {
        query.isEmpty || name.localizedStandardContains(query) || path?.localizedStandardContains(query) == true
    }

    private func ids(_ group: DevGroup) -> Set<UInt64> {
        Set(group.items.compactMap { data.items[$0].candidate })
    }

    private var projectSelection: [Candidate] {
        let projectIDs = Set(data.items.compactMap { $0.project == nil ? nil : $0.candidate })
        return model.chosen.filter { projectIDs.contains($0.id) }
    }

    private func projectToggle(_ group: DevGroup) -> some View {
        let choices = ids(group)
        let count = choices.intersection(model.selection).count
        let all = count == choices.count
        return Button {
            if all { model.selection.subtract(choices) }
            else { model.selection.formUnion(choices) }
        } label: {
            Image(systemName: all ? "checkmark.square.fill" : count > 0 ? "minus.square.fill" : "square")
                .font(.title3).foregroundStyle(accent).frame(width: 30, height: 36).contentShape(Rectangle())
        }.buttonStyle(.plain)
            .accessibilityLabel("Vybrat obnovitelná data · \(group.name)")
            .accessibilityValue("\(count) z \(choices.count)")
            .help("Vybrat ověřené položky projektu")
    }

    @ViewBuilder private var projectSummary: some View {
        let items = projectSelection
        if items.isEmpty {
            Text("Vyberte ověřené výstupy více projektů. V detailu můžete výběr upravit.")
                .font(.footnote).foregroundStyle(secondaryText)
        } else {
            let count = data.projects.filter { !ids($0).isDisjoint(with: model.selection) }.count
            Divider()
            ViewThatFits(in: .horizontal) {
                HStack { projectAmount(items, count); Spacer(); projectButtons(items) }
                VStack(alignment: .leading) { projectAmount(items, count); projectButtons(items) }
            }
        }
    }

    private func projectAmount(_ items: [Candidate], _ count: Int) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text("Odhad úspory · \(size(items.reduce(0) { $0 + $1.bytes }))")
                .font(.headline).foregroundStyle(accent).monospacedDigit()
            Text("Projekty (\(count))  ·  Položky (\(items.count))")
                .font(.caption).foregroundStyle(secondaryText)
        }.fixedSize(horizontal: false, vertical: true)
    }

    private func projectButtons(_ items: [Candidate]) -> some View {
        HStack {
            Button("Zrušit výběr") { model.selection.subtract(items.map(\.id)) }
            Button("Zkontrolovat výběr") { reviewProjects = true }.buttonStyle(PrimaryAction())
        }
    }

    var body: some View {
        #if os(macOS)
        VStack(alignment: .leading, spacing: 0) {
            if reviewSDK, let sdk { sdkConfirmation(sdk) }
            else if reviewDocker, let docker { dockerConfirmation(docker) }
            else if reviewing, let preview { brewConfirmation(preview) }
            else { content }
        }.onDisappear {
            if !model.busy && preview != nil { updateBrew([]) }
            if !model.busy && !sdkIDs.isEmpty { updateSDK([]) }
            if !model.busy && !dockerIDs.isEmpty { updateDocker([]) }
        }
        #else
        content
        #endif
    }

    @ViewBuilder private var content: some View {
        if reviewProjects {
            TrashReview(model: model, items: projectSelection, confirm: $reviewProjects)
        } else { development }
    }

    private var development: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let group = opened {
                HStack {
                    Button { opened = nil } label: {
                        Label("Zpět", systemImage: "chevron.left")
                    }
                    Text(group.name).font(.headline).lineLimit(1).truncationMode(.middle)
                    Spacer()
                    if let path = group.path { Reveal(path: path) }
                }
                amount(group.bytes, group.reclaimable)
                if group.path == nil, let index = data.inventory.firstIndex(where: { $0.owner == group.name }) {
                    Button("Podrobná analýza · \(group.name)") {
                        opened = nil
                        section = index
                        tab = 2
                    }
                }
            } else {
                Picker("Zobrazení", selection: $tab) {
                    Text("Podle typu").tag(0)
                    Text("Projekty (\(data.projects.count))").tag(1)
                    if !data.inventory.isEmpty { Text("Analýza").tag(2) }
                }.pickerStyle(.segmented).labelsHidden()
                if tab != 2 {
                    let groups = projects ? data.projects : data.groups
                    let bytes = groups.reduce(0) { $0 + $1.bytes }
                    amount(bytes, groups.reduce(0) { $0 + $1.reclaimable })
                    if projects {
                        Text("Mimo rozpoznané projekty  \(size(total - bytes))").font(.caption).foregroundStyle(secondaryText)
                    }
                }
            }
            if tab == 2 {
                inventory
            } else {
                ViewThatFits(in: .horizontal) {
                    HStack {
                        SearchField(title: "Hledat název nebo cestu", query: $query).frame(minWidth: 200)
                        savingsFilter.fixedSize()
                    }
                    VStack(alignment: .leading) {
                        SearchField(title: "Hledat název nebo cestu", query: $query)
                        savingsFilter
                    }
                }
                breakdown
            }
            if projects {
                projectSummary
            } else if !model.selection.isEmpty {
                Text("Vybrané položky (\(model.selection.count)) potvrdíte zvlášť na hlavní obrazovce.")
                    .font(.footnote).foregroundStyle(accent)
            }
        }
        .onChange(of: tab) { _ in query = "" }
        .onChange(of: opened?.name) { _ in query = "" }
        .onChange(of: section) { _ in query = "" }
    }

    private var savingsFilter: some View {
        Toggle("Jen s návrhem úklidu", isOn: $savingsOnly).toggleStyle(.switch).tint(accent)
    }

    private var inventory: some View {
        let panel = data.inventory[section]
        let indexes = panel.rows.indices.filter { matches(panel.rows[$0].name, panel.rows[$0].path) }
        return VStack(alignment: .leading, spacing: 10) {
            Picker("Přehled", selection: $section) {
                ForEach(data.inventory.indices, id: \.self) { i in
                    let p = data.inventory[i]
                    Text("\(p.title) (\(p.rows.count))").tag(i)
                }
            }.pickerStyle(.menu).tint(accent).controlSize(.large)
            SearchField(title: "Hledat v přehledu", query: $query)
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 10) {
                    Text(panel.note).font(.callout).foregroundStyle(muted)
                        .fixedSize(horizontal: false, vertical: true)
                    if indexes.isEmpty {
                        EmptyList(title: query.isEmpty ? "Přehled neobsahuje žádné položky." : "Žádná shoda.")
                    }
                    ForEach(indexes, id: \.self) { i in
                        let row = panel.rows[i]
                        VStack(alignment: .leading, spacing: 7) {
                            HStack(alignment: .top) {
                                #if os(macOS)
                                if let id = row.sdk_id {
                                    Toggle(row.name, isOn: Binding(get: { sdkIDs.contains(id) }, set: { checked in
                                        updateSDK(checked ? sdkIDs.union([id]) : sdkIDs.subtracting([id]))
                                    })).toggleStyle(.checkbox).labelsHidden()
                                        .accessibilityLabel("Vybrat \(row.name) k odebrání")
                                }
                                if let id = row.docker_id {
                                    Toggle(row.name, isOn: Binding(get: { dockerIDs.contains(id) }, set: { checked in
                                        updateDocker(checked ? dockerIDs.union([id]) : dockerIDs.subtracting([id]))
                                    })).toggleStyle(.checkbox).labelsHidden().disabled(dockerBusy)
                                        .accessibilityLabel("Vybrat \(row.name) k odebrání z Dockeru")
                                }
                                if let id = row.brew?.choice_id {
                                    Toggle(row.name, isOn: Binding(get: { brewIDs.contains(id) }, set: { checked in
                                        updateBrew(checked ? brewIDs.union([id]) : brewIDs.subtracting([id]))
                                    })).toggleStyle(.checkbox).labelsHidden()
                                        .accessibilityLabel("Vybrat \(row.name) k odinstalaci")
                                }
                                #endif
                                Text(row.name).font(.headline).textSelection(.enabled)
                                Spacer()
                                Text(row.bytes.map(size) ?? "Nezjištěno").monospacedDigit().fixedSize()
                                if let path = row.path { Reveal(path: path) }
                            }
                            if let unique = row.unique {
                                Text("Nesdílené vrstvy · \(size(unique))").font(.caption).foregroundStyle(secondaryText)
                            }
                            Text(row.status).font(.callout.bold())
                                .foregroundStyle(row.status == "Prověřit" ? warning : row.status == "Obnovitelná cache" ? positive : secondaryText)
                            Text(row.reason).font(.callout).foregroundStyle(muted)
                                .fixedSize(horizontal: false, vertical: true)
                            if let brew = row.brew {
                                brewDetails(brew, own: row.bytes)
                                #if os(macOS)
                                if brew.requested == true && brew.choice_id == nil && row.status == "Prověřit" {
                                    Text("Pouze náhled. K odebrání je nutná jedna ověřená verze z homebrew/core a úplná kontrola využití.")
                                        .font(.caption).foregroundStyle(.secondary)
                                }
                                #endif
                            }
                        }.frame(maxWidth: .infinity, alignment: .leading).padding(14).panel(12)
                    }
                }
            }.id(section).scrollDismissesKeyboard(.interactively)
            #if os(macOS)
            if panel.owner == "SDK" {
                sdkSummary
            } else if panel.owner == "Docker" {
                dockerSummary
            } else if panel.rows.contains(where: { $0.brew?.requested == true }) {
                brewSummary
            } else {
                inventoryNote
            }
            #else
            inventoryNote
            #endif
        }
    }

    private var inventoryNote: some View {
        Text("Jen pro kontrolu. Tyto položky nejsou v odhadu úklidu.")
            .font(.footnote).foregroundStyle(.secondary)
    }

    #if os(macOS)
    private func updateSDK(_ ids: Set<UInt64>) {
        do {
            sdk = try Engine.sdkPreview(ids)
            sdkIDs = ids
            sdkError = ""
        } catch {
            sdkIDs.removeAll()
            sdk = nil
            sdkError = error.localizedDescription
        }
    }

    private func sdkEstimate(_ plan: SDKPreview.Plan) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text("Odhad úspory  ·  \(size(plan.estimated_bytes))")
                .font(.headline).foregroundStyle(accent).monospacedDigit()
            if plan.trash_bytes > 0 {
                Text("Po vysypání Koše \(size(plan.trash_bytes))" + (plan.trashOnly ? "" : "  ·  Trvale \(size(plan.estimated_bytes - plan.trash_bytes))"))
                    .font(.caption).monospacedDigit()
            }
            Text("Verze SDK (\(plan.sdk_count))  ·  Zařízení (\(plan.devices))")
                .font(.caption).foregroundStyle(secondaryText)
        }
    }

    @ViewBuilder private var sdkSummary: some View {
        if let plan = sdk?.plan {
            Divider()
            HStack {
                sdkEstimate(plan)
                Spacer()
                Button("Zrušit výběr") { updateSDK([]) }
                Button("Zkontrolovat výběr") { reviewSDK = true }
                    .buttonStyle(PrimaryAction())
            }
        } else {
            Text(sdkError.isEmpty ? "Výběr se zachová mezi přehledy SDK a simulátorů. Položky bez zaškrtnutí nelze odebrat." : sdkError)
                .font(.footnote).foregroundStyle(sdkError.isEmpty ? Color.secondary : accent)
        }
    }

    private func sdkConfirmation(_ preview: SDKPreview) -> some View {
        let plan = preview.plan
        return VStack(alignment: .leading, spacing: 12) {
            Label(plan.trashOnly ? "Přesunout vybrané verze do Koše?" : plan.trash_bytes > 0 ? "Část výběru se odebere trvale" : "Trvale odebrat vybrané položky?",
                  systemImage: plan.trashOnly ? "trash" : "exclamationmark.triangle.fill")
                .font(.title2.bold()).foregroundStyle(plan.trashOnly ? accent : warning)
            sdkEstimate(plan)
            Text(plan.trash_bytes > 0
                ? "Do Koše půjdou celé verze včetně jejich balíčků. Aplikace Úklid Koš nevysype. Ověřte i projekty mimo sken."
                : "Správci nástrojů odeberou výběr bez přesunu do Koše. Projekty mimo sken nebo výchozí nastavení mohou SDK stále potřebovat.")
                .font(.callout).fixedSize(horizontal: false, vertical: true)
            if plan.devices > 0 {
                Text("Odebráním zařízení ztratíte i jeho aplikace, snímky a místní data. Nejdřív je zálohujte.")
                    .foregroundStyle(accent).fixedSize(horizontal: false, vertical: true)
            }
            Divider()
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    ForEach(plan.items, id: \.path) { item in
                        HStack {
                            Text(item.action).font(.caption).foregroundStyle(item.kind == "Trash" ? secondaryText : accent)
                            Text(item.name).bold().textSelection(.enabled)
                            Spacer()
                            Text(size(item.bytes)).monospacedDigit()
                            Reveal(path: item.path)
                        }
                        Text(item.path).font(.caption.monospaced()).textSelection(.enabled)
                        Divider()
                    }
                }.padding(.trailing, 8)
            }
            HStack {
                Button("Zpět k výběru", role: .cancel) { reviewSDK = false }
                    .keyboardShortcut(.cancelAction)
                Spacer()
                Button("\(plan.confirm) (\(plan.items.count))", role: .destructive) {
                    reviewSDK = false
                    model.removeSDK(preview)
                }.buttonStyle(.borderedProminent).tint(.red)
            }
        }
    }

    private func updateDocker(_ ids: Set<UInt64>) {
        dockerIDs = ids
        docker = nil
        dockerError = ""
        dockerBusy = true
        Task {
            do {
                let next = try await Task.detached(priority: .userInitiated) {
                    try Engine.dockerPreview(ids)
                }.value
                if ids == dockerIDs { docker = next }
            } catch {
                if ids == dockerIDs {
                    dockerIDs.removeAll()
                    dockerError = error.localizedDescription
                }
            }
            if dockerIDs == ids || dockerIDs.isEmpty { dockerBusy = false }
        }
    }

    private func dockerEstimate(_ plan: DockerPreview.Plan) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text("Odhad v Dockeru  ·  \(plan.estimate)")
                .font(.headline).foregroundStyle(accent).monospacedDigit()
            Text("Obrazy (\(plan.images.count)) \(size(plan.image_bytes))  +  build cache (\(plan.cache.count)) \(size(plan.cache_bytes))")
                .font(.caption).foregroundStyle(secondaryText)
            if plan.partial {
                Text("Část sdílených vrstev nelze přepočítat. Odhad je nezahrnuje.").font(.caption)
            }
            if plan.overlap_bytes > 0 {
                Text("Část vrstev může zůstat ve sdílené cache.").font(.caption)
            }
        }
    }

    @ViewBuilder private var dockerSummary: some View {
        if dockerBusy {
            ProgressView("Přepočítávám sdílené vrstvy…").controlSize(.small)
        } else if let plan = docker?.plan {
            Divider()
            HStack {
                dockerEstimate(plan)
                Spacer()
                Button("Zrušit výběr") { updateDocker([]) }
                Button("Zkontrolovat výběr") { reviewDocker = true }
                    .disabled(plan.blocked != nil)
                    .buttonStyle(PrimaryAction())
            }
            if let reason = plan.blocked {
                Text(reason).font(.callout).foregroundStyle(accent).fixedSize(horizontal: false, vertical: true)
            }
        } else {
            Text(dockerError.isEmpty ? "Vyberte obrazy nebo build cache. Tento výběr se potvrzuje zvlášť." : dockerError)
                .font(.footnote).foregroundStyle(dockerError.isEmpty ? Color.secondary : accent)
        }
    }

    private func dockerConfirmation(_ preview: DockerPreview) -> some View {
        let plan = preview.plan
        return VStack(alignment: .leading, spacing: 12) {
            Label("Trvale odebrat z Dockeru?", systemImage: "exclamationmark.triangle.fill").font(.title2.bold()).foregroundStyle(warning)
            dockerEstimate(plan)
            Text("Bez přesunu do Koše. Můžete ztratit jedinou kopii obrazu. Další sestavení může trvat déle. Místo na disku počítače se nemusí uvolnit hned.")
                .font(.callout).fixedSize(horizontal: false, vertical: true)
            Divider()
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    ForEach(plan.images + plan.cache) { item in
                        let image = item.id.hasPrefix("sha256:")
                        HStack {
                            Text(image ? "Obraz" : "Build cache").foregroundStyle(secondaryText)
                            Text(item.name).bold().textSelection(.enabled)
                            Spacer()
                            Text(size(item.bytes)).monospacedDigit()
                        }
                        Text(item.id).font(.caption.monospaced()).textSelection(.enabled)
                        Divider()
                    }
                }.padding(.trailing, 8)
            }
            if !plan.images.isEmpty {
                Text("Velikosti jednotlivých obrazů zahrnují i sdílené vrstvy.").font(.caption)
            }
            HStack {
                Button("Zpět k výběru", role: .cancel) { reviewDocker = false }
                    .keyboardShortcut(.cancelAction)
                Spacer()
                Button("Trvale odebrat (\(plan.images.count + plan.cache.count))", role: .destructive) {
                    reviewDocker = false
                    model.removeDocker(preview)
                }.buttonStyle(.borderedProminent).tint(.red)
            }
        }
    }

    private func updateBrew(_ ids: Set<UInt64>) {
        do {
            preview = try Engine.preview(ids)
            brewIDs = ids
            brewError = ""
        } catch {
            brewIDs.removeAll()
            preview = nil
            brewError = error.localizedDescription
        }
    }

    @ViewBuilder private var brewSummary: some View {
        if !brewError.isEmpty {
            Text(brewError).font(.callout).foregroundStyle(accent)
        } else if let plan = preview?.plan {
            Divider()
            HStack {
                VStack(alignment: .leading, spacing: 4) {
                    Text("Společný odhad  ·  \(size(plan.estimated_bytes))")
                        .font(.headline).foregroundStyle(accent).monospacedDigit()
                    Text("Balíčky (\(plan.selected.count)) \(size(plan.estimated_bytes - plan.dependencyBytes))  +  závislosti (\(plan.dependencies.count)) \(size(plan.dependencyBytes))")
                        .font(.caption).foregroundStyle(secondaryText)
                }
                Spacer()
                Button("Zrušit výběr") { updateBrew([]) }
                Button("Zkontrolovat výběr") { reviewing = true }
                    .buttonStyle(PrimaryAction())
            }
        } else {
            Text("Výběr Homebrew je oddělený od úklidu cache. Odebrání vyžaduje potvrzení.")
                .font(.footnote).foregroundStyle(.secondary)
        }
    }

    private func brewList(_ title: String, _ items: [BrewPreview.Formula]) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            Text("\(title) (\(items.count))  ·  \(size(items.reduce(0) { $0 + $1.bytes }))")
                .font(.headline).foregroundStyle(secondaryText)
            ForEach(items, id: \.name) { item in
                HStack(alignment: .firstTextBaseline) {
                    Text(item.name).bold()
                    Text(item.version).foregroundStyle(.secondary)
                    Spacer()
                    Text(size(item.bytes)).monospacedDigit()
                }.textSelection(.enabled)
            }
        }
    }

    private func brewConfirmation(_ preview: BrewPreview) -> some View {
        let plan = preview.plan
        return VStack(alignment: .leading, spacing: 12) {
            Label("Trvale odinstalovat přes Homebrew?", systemImage: "exclamationmark.triangle.fill").font(.title2.bold()).foregroundStyle(warning)
            Text("\(plan.prefix)  ·  odhad \(size(plan.estimated_bytes))")
                .font(.headline).foregroundStyle(accent)
            Text("Homebrew odebere i uvedené závislosti bez přesunu do Koše. Ověřte použití mimo projekty. Při změně plánu se odinstalace nespustí.")
                .font(.callout).fixedSize(horizontal: false, vertical: true)
            Divider()
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    brewList("Vybrané balíčky", plan.selected)
                    if !plan.dependencies.isEmpty {
                        brewList("Nově nepotřebné závislosti", plan.dependencies)
                    }
                }.padding(.trailing, 8)
            }
            Divider()
            HStack {
                Button("Zpět k výběru", role: .cancel) { reviewing = false }
                    .keyboardShortcut(.cancelAction)
                Spacer()
                Button("Trvale odinstalovat (\(plan.selected.count + plan.dependencies.count))", role: .destructive) {
                    reviewing = false
                    model.uninstall(preview)
                }.buttonStyle(.borderedProminent).tint(.red)
            }
        }
    }
    #endif

    private func included(_ dep: BrewLinks.Dependency, in brew: BrewLinks) -> Bool {
        #if os(macOS)
        if let id = brew.choice_id, brewIDs.contains(id), let preview {
            return preview.plan.dependencies.contains { $0.name == dep.name }
        }
        #endif
        return dep.exclusive
    }

    @ViewBuilder private func brewDetails(_ brew: BrewLinks, own: UInt64?) -> some View {
        if brew.requested == nil {
            Text("Původ instalace se nepodařilo ověřit.").font(.caption).foregroundStyle(accent)
        }
        if !brew.used_by.isEmpty {
            Text("Vyžadují  \(brew.used_by.joined(separator: ", "))")
                .font(.callout).foregroundStyle(secondaryText).textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
        }
        let deps = brew.dependencies
        if let estimate = brew.estimated_bytes, let own {
            let count = deps.filter(\.exclusive).count
            VStack(alignment: .leading, spacing: 3) {
                Text("Samostatný odhad  ·  \(size(estimate))")
                    .font(.callout.bold()).monospacedDigit()
                Text("Balíček \(size(own))  +  nesdílené závislosti (\(count)) \(size(estimate - own))")
                    .font(.caption).foregroundStyle(secondaryText)
            }
        } else if brew.requested == true {
            Text("Samostatnou úsporu nelze spolehlivě odhadnout.").font(.caption).foregroundStyle(.secondary)
        }
        if !brew.projects.isEmpty {
            DisclosureGroup("Projekty (\(brew.projects.count))  ·  \(brew.projects[0].evidence)") {
                ForEach(brew.projects, id: \.project) { hit in
                    HStack {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(URL(fileURLWithPath: hit.project).lastPathComponent).fontWeight(.medium)
                            Text(hit.source).font(.caption).foregroundStyle(.secondary)
                                .lineLimit(1).truncationMode(.middle).help(hit.source).textSelection(.enabled)
                        }
                        Spacer()
                        Text(hit.evidence).foregroundStyle(secondaryText).fixedSize()
                        Reveal(path: hit.source)
                    }
                }
            }.font(.callout).tint(secondaryText)
        } else if brew.requested == true {
            Text("Ve skenovaných projektech nebyla nalezena vazba.").font(.caption).foregroundStyle(.secondary)
        }
        if deps.isEmpty {
            Text("Bez zjištěných závislostí").font(.caption).foregroundStyle(.secondary)
        } else {
            let known = deps.compactMap(\.bytes)
            let total = known.count == deps.count ? size(known.reduce(0, +)) + " včetně sdílených" : "Neúplný součet"
            DisclosureGroup("Závislosti (\(deps.count))  ·  \(total)") {
                ForEach(deps, id: \.name) { dep in
                    HStack {
                        Text(dep.name).textSelection(.enabled)
                        Spacer()
                        if brew.estimated_bytes != nil {
                            let counted = included(dep, in: brew)
                            Text(counted ? (dep.exclusive ? "V odhadu" : "Ve společném odhadu") : dep.retained ?? "Mimo odhad")
                                .foregroundStyle(counted ? secondaryText : Color.secondary)
                        }
                        Text(dep.direct ? "Přímá" : "Další").foregroundStyle(.secondary)
                        Text(dep.bytes.map(size) ?? "Nezjištěno")
                            .monospacedDigit().frame(minWidth: 90, alignment: .trailing)
                    }.padding(.vertical, 2)
                }
            }.font(.callout).tint(secondaryText)
        }
    }

    private var breakdown: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 10) {
                if let group = opened {
                    let indexes = group.items.filter { index in
                        let item = data.items[index]
                        return (!savingsOnly || item.reclaimable > 0) && matches(item.kind, item.path)
                    }
                    if indexes.isEmpty { EmptyList(title: query.isEmpty ? "Žádná položka nesplňuje podmínky úklidu." : "Žádná shoda.") }
                    ForEach(indexes, id: \.self) { index in
                        detail(data.items[index]).padding(14).panel(12)
                    }
                } else {
                    let rows = (projects ? data.projects : data.groups).filter {
                        (!savingsOnly || $0.reclaimable > 0) && matches($0.name, $0.path)
                    }
                    if rows.isEmpty {
                        EmptyList(title: !query.isEmpty ? "Žádná shoda." :
                            savingsOnly ? "Žádný návrh k úklidu." : "Žádné rozpoznané projekty.")
                    }
                    ForEach(rows, id: \.items) { row in
                        HStack {
                            if projects && row.reclaimable > 0 { projectToggle(row) }
                            Button { opened = row } label: {
                                VStack(alignment: .leading, spacing: 5) {
                                    HStack {
                                        Text(row.name).font(.headline).lineLimit(1).truncationMode(.middle)
                                        Spacer()
                                        Text(size(row.bytes)).monospacedDigit().fixedSize()
                                        Image(systemName: "chevron.right").font(.caption)
                                    }
                                    if let path = row.path {
                                        Text(path).font(.caption).foregroundStyle(secondaryText).lineLimit(1).truncationMode(.middle)
                                    }
                                    if let bytes = row.node_modules_bytes {
                                        Text("node_modules · \(size(bytes))").font(.callout).monospacedDigit()
                                    }
                                    saving(row.reclaimable)
                                }.contentShape(Rectangle())
                            }.buttonStyle(.plain)
                            if let path = row.path { Reveal(path: path) }
                        }.padding(12).panel(12)
                    }
                }
            }
        }.id(opened?.name ?? (projects ? "projects" : "types"))
            .scrollDismissesKeyboard(.interactively)
    }

    private func amount(_ bytes: UInt64, _ reclaimable: UInt64) -> some View {
        HStack {
            Text("\(size(bytes)) celkem").font(.headline)
            Spacer()
            saving(reclaimable)
        }.monospacedDigit()
    }

    private func saving(_ bytes: UInt64) -> some View {
        Text(bytes > 0 ? "K úklidu · \(size(bytes))" : "Bez ověřeného návrhu")
            .font(.callout).foregroundStyle(bytes > 0 ? accent : secondaryText)
    }

    private func detail(_ item: DevItem) -> some View {
        let file = URL(fileURLWithPath: item.path).lastPathComponent
        let owner = item.project.map { URL(fileURLWithPath: $0).lastPathComponent }
        let prefix = projects ? item.kind : (owner == file ? nil : owner)
        return VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text([prefix, file].compactMap { $0 }.joined(separator: " · "))
                    .font(.headline).lineLimit(2).truncationMode(.middle)
                Spacer()
                Text(size(item.bytes)).monospacedDigit().fixedSize()
                Reveal(path: item.path)
            }
            Text(item.path).font(.caption).foregroundStyle(secondaryText)
                .lineLimit(2).truncationMode(.middle).textSelection(.enabled)
            if let id = item.candidate {
                Button {
                    if !model.selection.insert(id).inserted { model.selection.remove(id) }
                } label: {
                    Label("K úklidu · \(size(item.reclaimable))",
                          systemImage: model.selection.contains(id) ? "checkmark.square.fill" : "square")
                }.buttonStyle(.plain).foregroundStyle(accent)
                .accessibilityValue(model.selection.contains(id) ? "Vybráno" : "Nevybráno")
            } else { saving(0) }
            Text(item.advice).font(.callout).foregroundStyle(muted)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

private struct PrimaryAction: ButtonStyle {
    @Environment(\.isEnabled) private var enabled
    @Environment(\.controlSize) private var controlSize

    func makeBody(configuration: Configuration) -> some View {
        #if os(macOS)
        let height: CGFloat = controlSize == .large ? 36 : 28
        #else
        let height: CGFloat = 44
        #endif
        return configuration.label.fontWeight(.semibold)
            .padding(.horizontal, 14).frame(minHeight: height)
            #if os(macOS)
            .foregroundStyle(.white).background(Color(red: 0.37, green: 0.29, blue: 0.82), in: RoundedRectangle(cornerRadius: 10))
            #else
            .foregroundStyle(canvas).background(accent, in: Capsule())
            #endif
            .contentShape(Rectangle())
            .opacity(enabled ? (configuration.isPressed ? 0.74 : 1) : 0.55)
    }
}

extension View {
    func panel(_ radius: CGFloat = 18) -> some View {
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        return background(surface).clipShape(shape).overlay(shape.strokeBorder(hairline))
    }
}

private struct SearchField: View {
    let title: String
    @Binding var query: String
    @FocusState private var focused: Bool

    var body: some View {
        HStack(spacing: 8) {
            Button { focused = true } label: {
                Image(systemName: "magnifyingglass").foregroundStyle(muted)
            }.buttonStyle(.plain).keyboardShortcut("f").accessibilityLabel("Hledat")
            TextField(title, text: $query).textFieldStyle(.plain).focused($focused)
                .autocorrectionDisabled()
                .onSubmit { focused = false }
                #if os(iOS)
                .textInputAutocapitalization(.never)
                #endif
            #if os(macOS)
            if query.isEmpty && !focused {
                Text("⌘ F").font(.caption).foregroundStyle(muted).fixedSize().accessibilityHidden(true)
            }
            #endif
            if !query.isEmpty {
                Button { query = ""; focused = true } label: {
                    Image(systemName: "xmark.circle.fill").foregroundStyle(muted)
                }.buttonStyle(.plain).accessibilityLabel("Vymazat hledání")
            }
        }
        .padding(.horizontal, 12)
        #if os(iOS)
        .frame(minHeight: 44)
        #else
        .frame(minHeight: 36)
        #endif
        .background(canvas, in: RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(focused ? accent : hairline))
    }
}

struct EmptyList: View {
    let title: String
    var icon = "magnifyingglass"
    var body: some View {
        VStack(spacing: 10) {
            Image(systemName: icon).font(.largeTitle).accessibilityHidden(true)
            Text(title).multilineTextAlignment(.center)
        }.foregroundStyle(muted).frame(maxWidth: .infinity).padding(.vertical, 28)
    }
}

private struct GuidanceFooter: View {
    let advice: ScanAdvice
    let category: String?
    let compact: Bool
    let short: Bool
    @State private var tip = 0
    #if os(iOS)
    @State private var showTips = false
    #endif

    private var tips: [String] { ScanAdvice.tips(for: category) }

    private func note(_ title: String, _ text: String, _ icon: String, _ color: Color) -> some View {
        HStack(spacing: 10) {
            Image(systemName: icon).font(.body.weight(.medium)).foregroundStyle(color)
                .frame(width: 32, height: 32)
                .background(color.opacity(0.11), in: RoundedRectangle(cornerRadius: 10))
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text(title).font(.callout.weight(.semibold)).foregroundStyle(color)
                Text(text).font(.callout).foregroundStyle(secondaryText)
            }.fixedSize(horizontal: false, vertical: true)
        }.frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
    }

    private var nextStep: some View {
        note(advice.title, advice.detail, advice.caution ? "exclamationmark.triangle.fill" : "checklist",
             advice.caution ? warning : accent)
    }

    private var prevention: some View {
        HStack(spacing: 8) {
            note("Tip pro příště  ·  \(tip + 1)/\(tips.count)", tips[tip], "lightbulb.fill", positive)
            Button { tip = (tip + 1) % tips.count } label: {
                Image(systemName: "chevron.right").font(.callout.bold()).foregroundStyle(secondaryText)
                    .frame(width: 28, height: 28).background(canvas, in: Circle())
                    .overlay(Circle().strokeBorder(hairline))
                    #if os(iOS)
                    .frame(width: 44, height: 44)
                    #endif
                    .contentShape(Rectangle())
            }.buttonStyle(.plain).help("Další tip").accessibilityLabel("Další tip")
                .accessibilityValue(tips[tip])
        }
    }

    var body: some View {
        Group {
            #if os(iOS)
            if short {
                Button { showTips = true } label: {
                    HStack {
                        Label(advice.title, systemImage: advice.caution ? "exclamationmark.triangle.fill" : "checklist")
                            .lineLimit(1).foregroundStyle(advice.caution ? warning : accent)
                        Spacer()
                        Text("Tipy").fixedSize()
                    }
                }.frame(minHeight: 44).accessibilityHint(advice.detail)
                    .sheet(isPresented: $showTips) {
                        NavigationStack {
                            List {
                                Section(advice.title) { Text(advice.detail) }
                                Section("Tipy pro příště") { ForEach(tips, id: \.self) { Text($0) } }
                            }.toolbar { Button("Hotovo") { showTips = false } }
                        }
                    }
            } else if compact {
                VStack(spacing: 8) { nextStep; Divider(); prevention }
            } else {
                wide
            }
            #else
            wide
            #endif
        }
        .padding(.horizontal, compact ? 14 : 24).padding(.vertical, compact ? 8 : 13)
        #if os(macOS)
        .frame(height: Sidebar.footerHeight)
        #endif
        .onChange(of: category) { _ in tip = 0 }
    }

    private var wide: some View {
        HStack(spacing: 20) {
            nextStep
            Divider()
            prevention.frame(maxWidth: .infinity)
        }.frame(minHeight: 46).fixedSize(horizontal: false, vertical: true)
    }
}

struct Dashboard: View {
    @StateObject private var model = Storage()
    @State private var picker = false
    @State private var confirm = false
    @State private var started = false
    @State private var stopping = false
    @Environment(\.dynamicTypeSize) private var typeSize
    #if os(iOS)
    @State private var showCleanup = false
    @State private var openProjects = false
    @Environment(\.horizontalSizeClass) private var width
    @Environment(\.verticalSizeClass) private var height
    private var compact: Bool { width != .regular || height == .compact || typeSize.isAccessibilitySize }
    #else
    private let compact = false
    @AppStorage("appearance") private var appearance = Appearance.system
    @State private var filter = WorkspaceFilter()
    @State private var highlighted: String?
    @State private var developmentTab = 0
    #endif

    var body: some View {
        HStack(spacing: 0) {
            #if os(macOS)
            Sidebar(model: model, appearance: $appearance, filter: $filter, highlighted: $highlighted,
                    developmentTab: $developmentTab)
            Divider()
            #endif
            GeometryReader { area in
                content(short: area.size.height < 500 || typeSize.isAccessibilitySize)
            }
        }
        #if os(macOS)
        .preferredColorScheme(appearance.scheme)
        .tint(accent)
        .onChange(of: model.busy) { busy in
            if busy { filter = WorkspaceFilter(); highlighted = nil }
        }
        #else
        .preferredColorScheme(.dark)
        #endif
        .fileImporter(isPresented: $picker, allowedContentTypes: [.folder]) { result in
            switch result {
            case .success(let url): model.setFolder(url)
            case .failure(let error): model.message = error.localizedDescription
            }
        }
        .sheet(isPresented: $confirm) {
            TrashReview(model: model, items: model.chosen, confirm: $confirm)
                .padding(compact ? 16 : 22)
                #if os(macOS)
                .frame(width: 600, height: 470)
                #endif
                .background(canvas.ignoresSafeArea())
        }
        .sheet(item: Binding(get: {
            model.report?.categories.first { $0.name == model.category }
        }, set: { model.category = $0?.name }), onDismiss: {
            #if os(macOS)
            developmentTab = 0
            #else
            openProjects = false
            #endif
        }) { category in
            details(category)
        }
        #if os(macOS)
        .onAppear {
            if !started { started = true; model.scan() }
        }
        #endif
    }

    private func content(short: Bool) -> some View {
        VStack(spacing: 0) {
            header.padding(.horizontal, compact ? 16 : 24).padding(.vertical, compact ? 8 : 16)
                #if os(macOS)
                .background(surface)
                #endif
            Divider()
            if !model.message.isEmpty {
                HStack {
                    Image(systemName: "info.circle.fill").foregroundStyle(accent)
                    ViewThatFits(in: .vertical) {
                        Text(model.message).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                        ScrollView { Text(model.message).textSelection(.enabled) }.frame(height: 62)
                    }.frame(maxWidth: .infinity, alignment: .leading)
                        .frame(maxHeight: 62).fixedSize(horizontal: false, vertical: true)
                    Button { model.message = "" } label: {
                        Image(systemName: "xmark").frame(width: 24, height: 24)
                    }.buttonStyle(.plain).accessibilityLabel("Zavřít zprávu")
                }.padding(.horizontal, 18).padding(.vertical, 10).background(accent.opacity(0.09))
            }
            if model.busy {
                scanProgress.onDisappear { stopping = false }
            } else if let report = model.report {
                results(report)
                if !model.selection.isEmpty { selectionBar }
            } else {
                welcome
            }
            GuidanceFooter(advice: model.advice(started: started, stopping: stopping),
                           category: model.report?.categories.first?.name, compact: compact, short: short)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(canvas.ignoresSafeArea())
    }

    private var scope: String {
        #if os(macOS)
        model.folder?.path ?? "Domovská složka a programy"
        #else
        model.folder?.lastPathComponent ?? "Soubory"
        #endif
    }

    private var header: some View {
        HStack(spacing: 10) {
            #if os(macOS)
            if model.report != nil && !model.busy {
                SearchField(title: "Hledat v návrzích", query: $filter.query)
                    .frame(maxWidth: 380).layoutPriority(-1)
            } else {
                Label(scope, systemImage: "internaldrive").lineLimit(1).truncationMode(.middle).foregroundStyle(muted)
            }
            #else
            Image(systemName: "chart.pie.fill").font(.system(size: 25, weight: .semibold))
                .symbolRenderingMode(.hierarchical).foregroundStyle(accent).accessibilityHidden(true)
            Text("Úklid").font(.system(.title, design: .rounded, weight: .bold)).lineLimit(1).minimumScaleFactor(0.7)
            if !compact {
                Divider().frame(height: 22).padding(.horizontal, 6)
                Image(systemName: model.folder == nil ? "internaldrive" : "folder").foregroundStyle(muted)
            }
            Text(scope).font(.callout).foregroundStyle(muted)
                .lineLimit(1).truncationMode(.middle).help(scope).textSelection(.enabled)
            #endif
            Spacer(minLength: 0)
            Group {
                #if os(macOS)
                if model.folder != nil {
                    Button { model.setFolder(nil) } label: {
                        Label("Výchozí sken", systemImage: "house").labelStyle(.iconOnly)
                    }.help("Prohledat domovskou složku a programy")
                }
                #endif
                Button { picker = true } label: {
                    Label("Vybrat složku", systemImage: "folder")
                }.help("Vybrat složku").keyboardShortcut("o")
                if model.folder != nil || started {
                    Button { model.scan() } label: {
                        Label("Nový sken", systemImage: "arrow.clockwise")
                    }.buttonStyle(PrimaryAction()).keyboardShortcut("r")
                }
            }
            .disabled(model.busy)
            .controlSize(.large)
            #if os(iOS)
            .labelStyle(.iconOnly)
            #endif
        }
    }

    private var scanProgress: some View {
        let scanning = !model.cleaning && !model.uninstalling && model.removing.isEmpty
        return VStack(spacing: 16) {
            ProgressView().controlSize(.large).tint(accent)
            Text(!model.removing.isEmpty ? "\(model.removing) · ověřuji a odebírám výběr…" :
                 model.uninstalling ? "Kontroluji výběr a stav Homebrew…" :
                 model.cleaning ? "Kontroluji výběr a přesouvám do Koše…" :
                 stopping ? "Zastavuji sken…" : "Procházím soubory…")
                .font(.title2.bold()).multilineTextAlignment(.center)
            if scanning {
                TimelineView(.periodic(from: .now, by: 0.4)) { _ in
                    Text("Zpracováno souborů  \(uklid_progress().formatted())")
                        .monospacedDigit().foregroundStyle(muted)
                }
                Button("Zastavit sken") { stopping = true; uklid_cancel() }
                    .disabled(stopping).keyboardShortcut(.cancelAction).controlSize(.large)
            }
        }.padding().frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private var welcome: some View {
        VStack(spacing: 14) {
            Image(systemName: "doc.text.magnifyingglass").font(.system(size: 50)).foregroundStyle(accent)
            Text(model.folder != nil || started ? "Sken není dokončený" : "Kterou složku chcete projít?")
                .font(.title.bold())
            Text("Sken pouze čte data. Přesun do Koše vždy nejdřív potvrdíte.")
                .foregroundStyle(muted)
            if model.folder != nil || started {
                Button("Zopakovat sken") { model.scan() }
                    .buttonStyle(PrimaryAction())
            } else {
                Button("Vybrat složku") { picker = true }
                    .buttonStyle(PrimaryAction())
            }
        }.controlSize(.large).multilineTextAlignment(.center).padding()
            .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    @ViewBuilder private func results(_ report: Report) -> some View {
        #if os(macOS)
        DesktopResults(report: report, scope: scope, model: model, filter: $filter, highlighted: $highlighted)
        #else
        if compact {
            VStack(spacing: 12) {
                Picker("Zobrazení výsledků", selection: $showCleanup) {
                    Text("Přehled").tag(false)
                    Text("Úklid (\(report.candidates.count))").tag(true)
                }.pickerStyle(.segmented).labelsHidden()
                ZStack {
                    Overview(report: report, model: model, openProjects: $openProjects).opacity(showCleanup ? 0 : 1)
                        .disabled(showCleanup).allowsHitTesting(!showCleanup).accessibilityHidden(showCleanup)
                    Suggestions(report: report, model: model).opacity(showCleanup ? 1 : 0)
                        .disabled(!showCleanup).allowsHitTesting(showCleanup).accessibilityHidden(!showCleanup)
                }
            }.padding(12)
        } else {
            GeometryReader { geo in
                HStack(spacing: 18) {
                    Overview(report: report, model: model, openProjects: $openProjects)
                        .frame(width: min(470, geo.size.width * 0.39))
                    Suggestions(report: report, model: model)
                }
            }.padding(20)
        }
        #endif
    }

    private var selectionBar: some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 3) {
                Text("Vybráno (\(model.selection.count))").font(.callout).foregroundStyle(muted)
                Text(size(model.selectedBytes)).font(.headline).monospacedDigit()
            }
            Spacer(minLength: 0)
            Button { model.selection.removeAll() } label: {
                if compact { Image(systemName: "xmark.circle").frame(width: 36, height: 44) }
                else { Text("Zrušit výběr") }
            }.accessibilityLabel("Zrušit výběr").help("Zrušit celý výběr")
            Button(compact ? "Zkontrolovat" : "Zkontrolovat výběr") { confirm = true }
                .buttonStyle(PrimaryAction())
                .controlSize(.large)
        }.padding(.horizontal, compact ? 12 : 24).padding(.vertical, 12)
            .background(surface).overlay(alignment: .top) { Divider() }
    }

    private func details(_ c: Category) -> some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack {
                Image(systemName: symbol(c.name)).foregroundStyle(categoryColor(c.name)).font(.title2)
                Text(c.name).font(.title2.bold())
                Spacer()
                Button("Hotovo") { model.category = nil }.controlSize(.large)
            }
            Divider()
            if c.name == "Vývoj", let report = model.report {
                #if os(macOS)
                DevelopmentView(data: report.development, total: c.bytes, model: model, tab: developmentTab)
                #else
                DevelopmentView(data: report.development, total: c.bytes, model: model, tab: openProjects ? 1 : 0)
                #endif
            } else {
                CategoryList(category: c)
            }
        }.padding(compact ? 16 : 22)
        #if os(macOS)
        .frame(width: 710, height: 550)
        #endif
        .background(canvas.ignoresSafeArea())
    }
}

private struct CategoryList: View {
    let category: Category
    @State private var query = ""

    var body: some View {
        let items = category.items.filter { query.isEmpty || $0.path.localizedStandardContains(query) }
        Text("\(size(category.bytes)) celkem  ·  Největší položky (až 30)").foregroundStyle(muted)
        SearchField(title: "Hledat podle názvu nebo cesty", query: $query)
        ScrollView {
            LazyVStack(spacing: 0) {
                if items.isEmpty { EmptyList(title: query.isEmpty ? "Žádné položky." : "Žádná shoda.") }
                ForEach(items) { item in
                    HStack {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(URL(fileURLWithPath: item.path).lastPathComponent).bold()
                                .lineLimit(2).truncationMode(.middle)
                            Text(item.path).font(.caption).foregroundStyle(muted)
                                .lineLimit(2).truncationMode(.middle).help(item.path).textSelection(.enabled)
                        }
                        Spacer()
                        Text(size(item.bytes)).monospacedDigit().fixedSize()
                        Reveal(path: item.path)
                    }.padding(.vertical, 10).padding(.horizontal, 12)
                    Divider()
                }
            }
        }.panel(12).scrollDismissesKeyboard(.interactively)
    }
}

#if os(iOS)
private func categoryColor(_ name: String) -> Color {
    switch name {
    case "Vývoj": return Color(red: 0.59, green: 0.56, blue: 1)
    case "Programy": return Color(red: 0.30, green: 0.70, blue: 1)
    case "Fotky": return Color(red: 0.29, green: 0.84, blue: 0.73)
    case "Cache": return accent
    case "Stažené": return .pink
    case "Videa": return Color(red: 0.82, green: 0.59, blue: 0.99)
    case "Dokumenty": return Color(red: 1, green: 0.56, blue: 0.36)
    case "Archivy": return .cyan
    case "Hudba": return .green
    default: return muted
    }
}

private struct Overview: View {
    let report: Report
    @ObservedObject var model: Storage
    @Binding var openProjects: Bool
    @State private var highlighted: Category?

    var body: some View {
        ScrollView {
            VStack(spacing: 12) {
                HStack {
                    Text("Využití místa").font(.title2.bold()).accessibilityAddTraits(.isHeader)
                    Spacer()
                    if !report.development.projects.isEmpty {
                        Button {
                            openProjects = true
                            model.category = "Vývoj"
                        } label: {
                            HStack(spacing: 4) {
                                Text("Projekty (\(report.development.projects.count))")
                                Image(systemName: "chevron.right").font(.caption.bold())
                            }
                        }.buttonStyle(.plain).foregroundStyle(secondaryText).help("Otevřít vývojové projekty")
                    }
                }
                ring.padding(.vertical, 6)
                VStack(spacing: 0) {
                    ForEach(report.categories) { category in
                        let color = categoryColor(category.name)
                        let share = Double(category.bytes) / Double(max(1, report.bytes))
                        Button { model.category = category.name } label: {
                            HStack(spacing: 10) {
                                Image(systemName: symbol(category.name)).foregroundStyle(color)
                                    .frame(width: 28, height: 28)
                                    .background(color.opacity(0.14), in: RoundedRectangle(cornerRadius: 8))
                                Text(category.name).fontWeight(.medium)
                                Spacer(minLength: 0)
                                Text(share > 0 && share < 0.01 ? "<1 %" : share.formatted(.percent.precision(.fractionLength(0))))
                                    .foregroundStyle(muted).font(.callout)
                                Text(size(category.bytes)).fontWeight(.semibold).monospacedDigit()
                                    .frame(minWidth: 72, alignment: .trailing)
                                Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(muted)
                            }
                            .frame(minHeight: 42).contentShape(Rectangle())
                            .background(highlighted?.id == category.id ? color.opacity(0.09) : .clear,
                                        in: RoundedRectangle(cornerRadius: 9))
                        }.buttonStyle(.plain).help("Otevřít podrobnosti · \(category.name)")
                        .onHover { inside in highlighted = inside ? category : nil }
                    }
                    if report.categories.isEmpty { EmptyList(title: "Žádná započítaná data.", icon: "folder") }
                }
                if report.skipped > 0 {
                    Divider()
                    Label("Vynecháno \(report.skipped.formatted()) položek včetně Koše, odkazů a nepřístupných cest.", systemImage: "info.circle")
                        .font(.footnote).foregroundStyle(muted).frame(maxWidth: .infinity, alignment: .leading)
                }
            }.padding(18)
        }.panel()
    }

    private var ring: some View {
        ZStack {
            Circle().stroke(.white.opacity(0.06), lineWidth: 17)
            ForEach(Array(report.categories.enumerated()), id: \.element.id) { i, category in
                let total = CGFloat(max(1, report.bytes))
                let start = CGFloat(report.categories.prefix(i).reduce(UInt64(0)) { $0 + $1.bytes }) / total
                let length = CGFloat(category.bytes) / total
                let gap = report.categories.count > 1 ? min(0.0025, length / 5) : 0
                Circle().trim(from: start + gap, to: start + length - gap)
                    .stroke(categoryColor(category.name), lineWidth: highlighted?.id == category.id ? 22 : 17)
                    .rotationEffect(.degrees(-90))
                    .opacity(highlighted == nil || highlighted?.id == category.id ? 1 : 0.45)
            }
            VStack(spacing: 5) {
                Text(highlighted?.name ?? "Prohledáno").font(.callout).foregroundStyle(muted)
                Text(size(highlighted?.bytes ?? report.bytes))
                    .font(.system(.title, design: .rounded, weight: .bold)).lineLimit(1).minimumScaleFactor(0.65)
                Text(highlighted == nil ? "\(report.files.formatted()) souborů" : "z \(size(report.bytes))")
                    .font(.caption).foregroundStyle(muted)
            }.frame(width: 136).accessibilityElement(children: .combine)
        }.frame(width: 180, height: 180).padding(12)
    }
}

private struct Suggestions: View {
    let report: Report
    @ObservedObject var model: Storage
    @State private var query = ""
    @State private var selectedOnly = false

    private var controls: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline) {
                Text("Návrhy k úklidu").font(.title2.bold()).accessibilityAddTraits(.isHeader)
                Spacer()
                Text(size(report.estimate)).foregroundStyle(accent)
                    .font(.system(.title, design: .rounded, weight: .bold)).monospacedDigit()
                    .accessibilityLabel("Odhad celkem \(size(report.estimate))")
            }
            Text("Odhad po vysypání Koše. Zahrnuje cache a výstupy projektů beze změn alespoň 7 dní.")
                .font(.callout).foregroundStyle(muted).fixedSize(horizontal: false, vertical: true)
            if !report.candidates.isEmpty {
                ViewThatFits(in: .horizontal) {
                    HStack {
                        SearchField(title: "Hledat název nebo cestu", query: $query).frame(minWidth: 200)
                        filter.fixedSize()
                    }
                    VStack { SearchField(title: "Hledat název nebo cestu", query: $query); filter }
                }
            }
        }.padding(18)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ScrollView {
                controls
                Divider()
                LazyVStack(spacing: 0) {
                    if report.candidates.isEmpty {
                        EmptyList(title: "Žádná položka nesplňuje podmínky úklidu.", icon: "checkmark.circle")
                    } else {
                        let matches = report.suggestions(matching: query, selected: selectedOnly ? model.selection : nil)
                        if matches.isEmpty {
                            EmptyList(title: selectedOnly && model.selection.isEmpty ? "Zatím jste nic nevybrali." : "Žádná shoda.")
                            Button("Zobrazit vše") { query = ""; selectedOnly = false }
                        }
                        ForEach(matches) { item in
                            candidate(item)
                            Divider().padding(.horizontal, 18)
                        }
                    }
                }
            }
            .id(selectedOnly)
            .scrollDismissesKeyboard(.interactively)
        }.panel()
        .onChange(of: model.selection.isEmpty) { empty in
            if empty { selectedOnly = false }
        }
    }

    private var filter: some View {
        Picker("Filtrovat návrhy", selection: $selectedOnly) {
            Text("Vše (\(report.candidates.count))").tag(false)
            Text("Vybrané (\(model.selection.count))").tag(true)
        }.pickerStyle(.segmented).labelsHidden()
    }

    private func candidate(_ item: Candidate) -> some View {
        let selected = model.selection.contains(item.id)
        return VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 6) {
                Button {
                    if !model.selection.insert(item.id).inserted { model.selection.remove(item.id) }
                } label: {
                    HStack(spacing: 10) {
                        Image(systemName: selected ? "checkmark.square.fill" : "square")
                            .font(.title3).foregroundStyle(selected ? accent : muted).frame(width: 20).accessibilityHidden(true)
                        Text(item.name).font(.headline).fixedSize(horizontal: false, vertical: true)
                        Spacer(minLength: 4)
                        Text(size(item.bytes)).fontWeight(.semibold).monospacedDigit().fixedSize()
                            .foregroundStyle(selected ? accent : Color.primary)
                    }
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                }.buttonStyle(.plain)
                    .accessibilityLabel("\(item.name), \(size(item.bytes)), \(item.path)")
                    .accessibilityValue(selected ? "Vybráno" : "Nevybráno")
                Reveal(path: item.path)
            }
            VStack(alignment: .leading, spacing: 6) {
                Text(item.path).font(.caption).foregroundStyle(secondaryText)
                    .lineLimit(2).truncationMode(.middle).help(item.path).textSelection(.enabled)
                Text(item.reason).font(.callout).foregroundStyle(muted).fixedSize(horizontal: false, vertical: true)
            }.padding(.leading, 30)
        }.padding(.leading, 18).padding(.trailing, 12).padding(.top, 7).padding(.bottom, 14)
            .background(selected ? accent.opacity(0.07) : .clear)
            .overlay(alignment: .leading) {
                if selected { Capsule().fill(accent).frame(width: 3).padding(.vertical, 10) }
            }
    }
}

#endif

private struct TrashReview: View {
    @ObservedObject var model: Storage
    let items: [Candidate]
    @Binding var confirm: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Label("Přesunout do Koše?", systemImage: "trash").font(.title2.bold())
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 12) {
                    Text("Vybráno \(items.count)   ·   odhad po vysypání Koše \(size(items.reduce(0) { $0 + $1.bytes }))")
                        .foregroundStyle(accent).font(.headline)
                    Text("Zastavte sestavení. Změněné položky přeskočíme. Před vysypáním Koše ověřte obnovu závislostí a buildů.")
                        .font(.callout).foregroundStyle(muted)
                    ForEach(items) { choice in
                        HStack {
                            VStack(alignment: .leading, spacing: 6) {
                                Text("\(choice.name)  ·  \(size(choice.bytes))").bold()
                                Text(choice.path).font(.callout).foregroundStyle(secondaryText).textSelection(.enabled)
                                Text(choice.reason).font(.callout).foregroundStyle(muted)
                            }
                            Spacer()
                            Reveal(path: choice.path)
                        }.padding(12).panel(12)
                    }
                }
            }
            Divider()
            HStack {
                Button(model.category == nil ? "Zrušit" : "Zpět k výběru", role: .cancel) {
                    confirm = false
                }.keyboardShortcut(.cancelAction)
                Spacer()
                Button("Přesunout do Koše", role: .destructive) {
                    confirm = false
                    model.clean(items)
                }.buttonStyle(.borderedProminent).tint(.red).disabled(items.isEmpty)
            }
        }
    }
}
