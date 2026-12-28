import Foundation

// Only labels, counts and byte totals leave the in-memory report.
struct Audit {
    private let run = UUID().uuidString
    let folder: URL?

    func write(_ type: String, _ status: String, _ result: String, _ data: [String: Any]) throws {
        let manager = FileManager.default
        let directory = try manager.url(for: .applicationSupportDirectory, in: .userDomainMask,
                                        appropriateFor: nil, create: true).appendingPathComponent("Volno")
        try manager.createDirectory(at: directory, withIntermediateDirectories: true)
        let file = directory.appendingPathComponent("uklid.jsonl")
        let volume = folder ?? URL(fileURLWithPath: NSHomeDirectory())
        var values = data
        values["free_bytes"] = try? volume.resourceValues(forKeys: [.volumeAvailableCapacityKey]).volumeAvailableCapacity
        let formatter = ISO8601DateFormatter()
        formatter.timeZone = .current
        var event: [String: Any] = [
            "id": UUID().uuidString, "run": run, "at": formatter.string(from: Date()), "source": "live",
            "type":type, "status":status, "area":"volno.gui", "targets": [folder == nil ? "home+apps" : "folder"],
            "method": type == "scan" ? "Rust, metadata a pravidla obnovitelných dat 7 dní" : "FileManager.trashItem a kontrola cest",
            "result":result, "data":values
        ]
        let brew = data["homebrew_selected"] != nil
        if brew {
            event["area"] = "volno.homebrew"
            event["targets"] = ["Homebrew/Cellar"]
            event["method"] = "Kontrolní sken, brew uninstall --formula s přesným seznamem, ověření verzí"
        }
        let sdk = data["sdk_packages"] != nil
        if sdk {
            event["area"] = "volno.sdk"
            event["targets"] = ["SDK", "simulátory"]
            event["method"] = "Nový sken, správce nebo systémový Koš podle plánu a ověření po jednotlivých položkách"
        }
        let docker = data["docker_images"] != nil
        if docker {
            event["area"] = "volno.docker"
            event["targets"] = ["Docker Engine"]
            event["method"] = "Místní API, výběr přesných ID a kontrola stavu Dockeru"
        }
        if type == "plan" || type == "cleanup" {
            event["authorization"] = "Uživatel potvrdil výběr."
            event["guards"] = sdk
                ? ["Jednorázový plán", "Kontrola projektů, verze, souborů a stavu zařízení", "Pouze vybraná ID"]
                : docker
                ? ["Jednorázový plán", "Stejný místní engine", "Kontrola kontejnerů a cache", "Bez vynucení"]
                : brew
                ? ["Jednorázový plán", "Nový sken", "Shoda verzí a vazeb", "Bez automatického autoremove"]
                : ["Jednorázové ID", "Kontrola metadat a pravidel položky", "Pouze Koš"]
        }
        var line = try JSONSerialization.data(withJSONObject: event)
        line.append(10)
        if !manager.fileExists(atPath: file.path) {
            try line.write(to: file, options: .withoutOverwriting)
        } else {
            let handle = try FileHandle(forWritingTo: file)
            defer { try? handle.close() }
            try handle.seekToEnd()
            try handle.write(contentsOf: line)
        }
    }
}
