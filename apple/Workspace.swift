#if os(macOS)
import SwiftUI

enum Appearance: String, CaseIterable {
    case system, light, dark
    var scheme: ColorScheme? { self == .system ? nil : self == .dark ? .dark : .light }
    var title: String { self == .system ? "Systém" : self == .light ? "Světlý" : "Tmavý" }
    var icon: String { self == .system ? "display" : self == .light ? "sun.max" : "moon" }
}

struct WorkspaceFilter: Hashable {
    var query = ""
    var cleanup = false
    var selectedOnly = false
    var overview: Bool { !cleanup && query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
}

func categoryColor(_ name: String) -> Color {
    switch name {
    case "Vývoj": return adaptive(0x7464DA, 0xA794FF)
    case "Programy": return adaptive(0x3389CE, 0x75BEFF)
    case "Fotky": return adaptive(0xD87946, 0xFFAC74)
    case "Cache": return adaptive(0x209B86, 0x63D7BF)
    case "Dokumenty": return adaptive(0xB75FA3, 0xF199D9)
    case "Stažené": return adaptive(0xC89625, 0xEACC69)
    case "Videa": return adaptive(0xD45974, 0xFC8EA0)
    case "Archivy": return adaptive(0x348B9E, 0x5DCAD8)
    case "Hudba": return adaptive(0x59994D, 0x9CD87D)
    default: return adaptive(0x8089A0, 0xA6ADC5)
    }
}

private func percentage(_ category: Category, in report: Report) -> String {
    let fraction = Double(category.bytes) / Double(max(1, report.bytes))
    return fraction > 0 && fraction < 0.01 ? "<1 %" : fraction.formatted(.percent.precision(.fractionLength(0)))
}

struct Sidebar: View {
    static let footerHeight: CGFloat = 96

    @ObservedObject var model: Storage
    @Binding var appearance: Appearance
    @Binding var filter: WorkspaceFilter
    @Binding var highlighted: String?
    @Binding var developmentTab: Int

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 9) {
                Image(systemName: "square.stack.3d.up.fill")
                    .symbolRenderingMode(.hierarchical).font(.system(size: 26, weight: .semibold))
                    .foregroundStyle(accent).accessibilityHidden(true)
                Text("Úklid").font(.system(size: 22, weight: .bold, design: .rounded))
            }.frame(height: 68).padding(.leading, 22)
            ScrollView {
                if let report = model.report, !model.busy {
                    VStack(alignment: .leading, spacing: 4) {
                        link("Přehled", "square.grid.2x2", active: filter.overview) { filter = WorkspaceFilter() }
                        link("K úklidu", "sparkles", "\(report.candidates.count)", active: !filter.overview) {
                            filter.cleanup = true
                        }
                        if !report.development.projects.isEmpty {
                            link("Projekty", "folder", "\(report.development.projects.count)") {
                                developmentTab = 1
                                model.category = "Vývoj"
                            }
                        }
                        if !report.development.inventory.isEmpty {
                            link("Analýza", "chart.bar.xaxis") {
                                developmentTab = 2
                                model.category = "Vývoj"
                            }
                        }
                        if !report.categories.isEmpty {
                            Divider().padding(.vertical, 14)
                            Text("Kategorie").font(.callout.weight(.medium)).foregroundStyle(muted)
                                .padding(.leading, 12).padding(.bottom, 6)
                            ForEach(report.categories) { category in
                                link(category.name, symbol(category.name), percentage(category, in: report),
                                     color: categoryColor(category.name), active: highlighted == category.id) {
                                    model.category = category.name
                                }
                                .help("\(category.name) · \(size(category.bytes))")
                                .onHover { highlighted = $0 ? category.id : nil }
                            }
                        }
                    }.padding(.horizontal, 12).padding(.vertical, 6)
                }
            }.frame(maxHeight: .infinity)
            VStack(spacing: 10) {
                HStack {
                    Text("Vzhled")
                    Spacer()
                    Text(appearance.title).foregroundStyle(muted)
                }.font(.callout)
                HStack(spacing: 2) {
                    ForEach(Appearance.allCases, id: \.self) { mode in
                        let selected = mode == appearance
                        Button { appearance = mode } label: {
                            Image(systemName: mode.icon).frame(maxWidth: .infinity, minHeight: 28)
                                .foregroundStyle(selected ? accent : muted)
                                .background(selected ? surface : .clear, in: RoundedRectangle(cornerRadius: 7))
                                .contentShape(Rectangle())
                        }.buttonStyle(.plain).help(mode.title).accessibilityLabel(mode.title)
                            .accessibilityAddTraits(selected ? .isSelected : [])
                    }
                }.padding(3).background(Color.primary.opacity(0.055), in: RoundedRectangle(cornerRadius: 10))
            }.padding(18).frame(height: Self.footerHeight)
                .overlay(alignment: .top) { Divider().padding(.horizontal, 18) }
        }.frame(width: 204).background(surface.ignoresSafeArea())
    }

    private func link(_ text: String, _ icon: String, _ value: String = "", color: Color? = nil,
                      active: Bool = false, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Image(systemName: icon).frame(width: 18).foregroundStyle(color ?? (active ? accent : muted))
                Text(text).fontWeight(active ? .semibold : .medium).lineLimit(1)
                Spacer(minLength: 2)
                if !value.isEmpty {
                    Text(value).monospacedDigit().font(.callout).foregroundStyle(active ? accent : muted)
                }
            }
            .foregroundStyle(active ? accent : Color.primary)
            .padding(.horizontal, 11).frame(height: color == nil ? 37 : 32)
            .background(active ? (color ?? accent).opacity(0.11) : .clear, in: RoundedRectangle(cornerRadius: 9))
            .contentShape(Rectangle())
        }.buttonStyle(.plain).accessibilityAddTraits(active && color == nil ? .isSelected : [])
    }
}

struct DesktopResults: View {
    let report: Report
    let scope: String
    @ObservedObject var model: Storage
    @Binding var filter: WorkspaceFilter
    @Binding var highlighted: String?
    @State private var expanded = false
    @State private var showSkipped = false

    var body: some View {
        let matches = report.suggestions(matching: filter.query, selected: filter.selectedOnly ? model.selection : nil)
        GeometryReader { geo in
            let columns = geo.size.width < 750 ? 3 : 4
            ScrollView {
                VStack(alignment: .leading, spacing: 24) {
                    if filter.overview {
                        summary
                        if !report.categories.isEmpty { folders(columns) }
                    }
                    VStack(alignment: .leading, spacing: 14) {
                        heading(matches.count)
                        if matches.isEmpty {
                            empty
                        } else {
                            LazyVGrid(columns: [GridItem(.adaptive(minimum: 248), spacing: 16, alignment: .top)], spacing: 16) {
                                ForEach(matches) { item in
                                    ProposalCard(item: item, selected: model.selection.contains(item.id)) {
                                        if !model.selection.insert(item.id).inserted { model.selection.remove(item.id) }
                                    }
                                }
                            }
                        }
                    }
                }.padding(26).frame(maxWidth: 1400, alignment: .leading)
            }
            .id(filter)
        }
        .onChange(of: model.selection.isEmpty) { if $0 { filter.selectedOnly = false } }
    }

    private var summary: some View {
        VStack(alignment: .leading, spacing: 13) {
            HStack {
                Text("Přehled úložiště").font(.system(size: 26, weight: .semibold)).fixedSize()
                    .accessibilityAddTraits(.isHeader)
                Spacer()
                Label(scope, systemImage: model.folder == nil ? "internaldrive" : "folder")
                    .lineLimit(1).truncationMode(.middle).foregroundStyle(muted).help(scope).textSelection(.enabled)
            }
            HStack(spacing: 6) {
                Text(size(report.bytes)).fontWeight(.semibold)
                Text("prohledáno  ·  \(report.files.formatted()) souborů").foregroundStyle(muted)
                Spacer()
                if report.skipped > 0 {
                    Button { showSkipped.toggle() } label: {
                        Label("Vynecháno \(report.skipped.formatted())", systemImage: "info.circle")
                            .foregroundStyle(muted).font(.callout)
                    }.buttonStyle(.plain)
                        .popover(isPresented: $showSkipped) {
                            Text("Vynechané položky zahrnují Koš, odkazy a nepřístupné cesty. Jejich velikost není v součtu.")
                                .frame(width: 240).fixedSize(horizontal: false, vertical: true).padding()
                        }
                }
            }
            GeometryReader { geo in
                HStack(spacing: 0) {
                    ForEach(report.categories) { category in
                        let fraction = CGFloat(category.bytes) / CGFloat(max(1, report.bytes))
                        Button { model.category = category.name } label: {
                            RoundedRectangle(cornerRadius: 3).fill(categoryColor(category.name))
                                .opacity(highlighted == nil || highlighted == category.id ? 1 : 0.35)
                                .padding(.trailing, 2).frame(width: geo.size.width * fraction)
                        }.buttonStyle(.plain).onHover { highlighted = $0 ? category.id : nil }
                            .accessibilityLabel("\(category.name), \(size(category.bytes))")
                            .help("\(category.name) · \(size(category.bytes)) · \(percentage(category, in: report))")
                    }
                }
            }.frame(height: 11)
        }
    }

    private func folders(_ columns: Int) -> some View {
        let count = report.categories.count
        return VStack(alignment: .leading, spacing: 13) {
            HStack {
                Text(expanded || count <= columns ? "Kategorie" : "Největší kategorie")
                    .font(.title3.weight(.semibold)).accessibilityAddTraits(.isHeader)
                Spacer()
                if count > columns {
                    Button { expanded.toggle() } label: {
                        HStack(spacing: 6) {
                            Text(expanded ? "Sbalit" : "Zobrazit vše (\(count))")
                            Image(systemName: expanded ? "chevron.up" : "chevron.down").font(.caption.bold())
                        }.foregroundStyle(muted)
                    }.buttonStyle(.plain)
                }
            }
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 16), count: columns), spacing: 14) {
                ForEach(report.categories.prefix(expanded ? count : columns)) { category in
                    let color = categoryColor(category.name)
                    Button { model.category = category.name } label: {
                        VStack(alignment: .leading, spacing: 12) {
                            HStack {
                                Image(systemName: symbol(category.name)).font(.title3.weight(.semibold))
                                Spacer()
                                Image(systemName: "arrow.up.right").font(.caption.bold())
                            }.foregroundStyle(Color.primary.opacity(0.7))
                            HStack(alignment: .firstTextBaseline, spacing: 4) {
                                Text(category.name).fontWeight(.medium)
                                Spacer(minLength: 0)
                                Text(size(category.bytes)).fontWeight(.semibold).monospacedDigit()
                            }.lineLimit(1).minimumScaleFactor(0.8)
                        }
                        .padding(16).padding(.top, 18)
                        .background {
                            ZStack {
                                FolderShape().fill(color.opacity(0.32))
                                RoundedRectangle(cornerRadius: 12).fill(surface.opacity(0.6)).padding(.horizontal, 6).padding(.top, 15)
                                FolderShape().fill(surface).padding(.top, 8)
                                FolderShape().fill(LinearGradient(colors: [color.opacity(0.13), color.opacity(0.26)],
                                                                  startPoint: .topLeading, endPoint: .bottomTrailing))
                                    .padding(.top, 8)
                                FolderShape().stroke(color.opacity(highlighted == category.id ? 1 : 0.22)).padding(.top, 8)
                            }
                        }.contentShape(Rectangle())
                    }.buttonStyle(.plain).onHover { highlighted = $0 ? category.id : nil }
                        .help("Otevřít podrobnosti · \(category.name)")
                }
            }
        }
    }

    private func heading(_ count: Int) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            HStack {
                Text("Návrhy k úklidu").font(filter.overview ? .title3.weight(.semibold) : .title.bold())
                    .accessibilityAddTraits(.isHeader)
                Text(count == report.candidates.count ? "\(count)" : "\(count) z \(report.candidates.count)")
                    .font(.callout.weight(.medium)).foregroundStyle(muted)
                    .padding(.horizontal, 7).padding(.vertical, 2).background(hairline, in: Capsule())
                Spacer()
                if !report.candidates.isEmpty {
                    Picker("Filtrovat návrhy", selection: $filter.selectedOnly) {
                        Text("Vše").tag(false)
                        Text("Vybrané (\(model.selection.count))").tag(true)
                    }.pickerStyle(.segmented).labelsHidden().fixedSize()
                }
            }
            if !report.candidates.isEmpty {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(size(report.estimate)).fontWeight(.semibold).foregroundStyle(accent).fixedSize()
                    Text("celkový odhad po vysypání Koše · Cache a výstupy beze změn alespoň 7 dní.")
                        .font(.callout).foregroundStyle(muted).fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    private var empty: some View {
        VStack {
            if report.candidates.isEmpty {
                EmptyList(title: "Žádná položka nesplňuje podmínky úklidu.", icon: "checkmark.circle")
            } else {
                EmptyList(title: filter.selectedOnly && model.selection.isEmpty ? "Zatím jste nic nevybrali." : "Žádná shoda.")
                Button("Zobrazit vše") { filter = WorkspaceFilter(cleanup: true) }
            }
        }.padding(.bottom, 20).panel()
    }
}

private struct FolderShape: Shape {
    func path(in rect: CGRect) -> Path {
        let tab = rect.width * 0.34
        var p = Path()
        p.move(to: CGPoint(x: 0, y: 14))
        p.addQuadCurve(to: CGPoint(x: 14, y: 0), control: .zero)
        p.addLine(to: CGPoint(x: tab, y: 0))
        p.addCurve(to: CGPoint(x: tab + 26, y: 12), control1: CGPoint(x: tab + 14, y: 0), control2: CGPoint(x: tab + 12, y: 12))
        p.addLine(to: CGPoint(x: rect.width - 14, y: 12))
        p.addQuadCurve(to: CGPoint(x: rect.width, y: 26), control: CGPoint(x: rect.width, y: 12))
        p.addLine(to: CGPoint(x: rect.width, y: rect.height - 14))
        p.addQuadCurve(to: CGPoint(x: rect.width - 14, y: rect.height), control: CGPoint(x: rect.width, y: rect.height))
        p.addLine(to: CGPoint(x: 14, y: rect.height))
        p.addQuadCurve(to: CGPoint(x: 0, y: rect.height - 14), control: CGPoint(x: 0, y: rect.height))
        p.closeSubpath()
        return p
    }
}

private struct ProposalCard: View {
    let item: Candidate
    let selected: Bool
    let toggle: () -> Void
    @State private var hovering = false
    private static let covers = (0..<6).map { index in
        Bundle.main.url(forResource: "ridge-\(index)", withExtension: "jpg").flatMap(NSImage.init(contentsOf:))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Button(action: toggle) {
                VStack(spacing: 0) {
                    Color.clear.frame(height: 64).background {
                        accent.opacity(0.14)
                        if let cover = Self.covers[Int((item.id &- 1) % UInt64(Self.covers.count))] {
                            Image(nsImage: cover).resizable().scaledToFill()
                        }
                    }.clipped()
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(item.name).fontWeight(.semibold).fixedSize(horizontal: false, vertical: true)
                        Spacer(minLength: 0)
                        Text(size(item.bytes)).monospacedDigit().fontWeight(.semibold)
                            .foregroundStyle(selected ? accent : Color.primary).fixedSize()
                    }.padding(.horizontal, 15).padding(.top, 13)
                }
                .overlay(alignment: .topTrailing) {
                    Image(systemName: selected ? "checkmark.square.fill" : "square")
                        .font(.system(size: 16, weight: .medium)).foregroundStyle(selected ? accent : muted)
                        .frame(width: 32, height: 27).background(surface, in: RoundedRectangle(cornerRadius: 9))
                        .padding(9)
                }
                .contentShape(Rectangle())
            }.buttonStyle(.plain).onHover { hovering = $0 }
                .accessibilityLabel("\(item.name), \(size(item.bytes)), \(item.path)")
                .accessibilityValue(selected ? "Vybráno" : "Nevybráno")
            HStack(spacing: 0) {
                Text(item.path).font(.callout).foregroundStyle(secondaryText)
                    .lineLimit(2).fixedSize(horizontal: false, vertical: true)
                    .help(item.path).textSelection(.enabled)
                Spacer(minLength: 2)
                Reveal(path: item.path)
            }.padding(.leading, 15).padding(.trailing, 5).padding(.vertical, 2)
            Divider().padding(.horizontal, 15)
            Text(item.reason).font(.callout).foregroundStyle(muted).fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, 15).padding(.top, 10).padding(.bottom, 15)
        }
        .frame(maxHeight: .infinity, alignment: .top)
        .background(selected ? accent.opacity(0.06) : .clear)
        .panel(17)
        .overlay(RoundedRectangle(cornerRadius: 17, style: .continuous)
            .strokeBorder(selected ? accent : hovering ? accent.opacity(0.45) : .clear, lineWidth: selected ? 2 : 1))
        .shadow(color: .black.opacity(0.04), radius: 4, y: 2)
    }
}
#endif
