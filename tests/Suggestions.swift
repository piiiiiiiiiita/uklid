@main
struct SuggestionsTest {
    @MainActor static func main() {
        let report = Report(scope: "Test", bytes: 60, files: 3, skipped: 0, categories: [], candidates: [
            Candidate(id: 1, name: "node_modules", reason: "", path: "/A/Účet/node_modules", bytes: 30),
            Candidate(id: 2, name: "node_modules", reason: "", path: "/B/Web/node_modules", bytes: 20),
            Candidate(id: 3, name: "npm", reason: "", path: "/B/.npm/_cacache", bytes: 10)
        ], development: Development(items: [], groups: [], projects: [], inventory: []))
        let model = Storage()
        model.report = report
        model.selection = [1, 3]

        precondition(report.suggestions(matching: " NODE_MODULES ", selected: nil).map(\.id) == [1, 2])
        precondition(report.suggestions(matching: "ucet", selected: model.selection).map(\.id) == [1])
        precondition(report.suggestions(matching: "Web", selected: model.selection).isEmpty)
        precondition(report.suggestions(matching: "", selected: model.selection).map(\.id) == [1, 3])
        precondition(model.chosen.map(\.id) == [1, 3] && model.selectedBytes == 40)
        model.selection.removeAll()
        precondition(report.suggestions(matching: "", selected: model.selection).isEmpty)
        precondition(model.selectedBytes == 0 && report.estimate == 60 && size(0) == "0 B")

        precondition(ScanAdvice.lowSpace(available: 0, total: 100) == 0)
        precondition(ScanAdvice.lowSpace(available: 9, total: 100) == 9)
        precondition(ScanAdvice.lowSpace(available: 10, total: 100) == nil)
        precondition(ScanAdvice.lowSpace(available: nil, total: 100) == nil)
        precondition(ScanAdvice.lowSpace(available: 0, total: 0) == nil)
        precondition(ScanAdvice.tips(for: "Vývoj").first != ScanAdvice.tips(for: "Fotky").first)

        func step() -> ScanAdvice { model.advice(started: true, stopping: false) }
        precondition(step().detail.contains("node_modules") && !step().caution)
        model.selection = [3]
        precondition(step().detail.contains("vybraných"))
        model.lowSpace = 0
        precondition(step().caution && step().title.contains("0 B") && step().detail.contains("vybraných"))
        model.busy = true
        precondition(!step().caution && step().title.contains("sken"))
        model.cleaning = true
        precondition(step().title.contains("úklid"))
        model.cleaning = false
        model.busy = false
        model.selection = []
        model.lowSpace = nil
        model.report = nil
        precondition(step().caution && !model.advice(started: false, stopping: false).caution)
        model.report = Report(scope: "Test", bytes: 60, files: 3, skipped: 2,
                              categories: [Category(name: "Fotky", bytes: 60, items: [])],
                              candidates: [], development: report.development)
        precondition(step().title.contains("vynecháno") && step().detail.contains("Fotky"))
        model.report = Report(scope: "Test", bytes: 0, files: 0, skipped: 1, categories: [],
                              candidates: [], development: report.development)
        precondition(step().caution && step().detail.contains("přístup"))
    }
}
