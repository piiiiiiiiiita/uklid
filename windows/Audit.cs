using System.Text.Json;
using System.Text.Json.Serialization;

namespace Volno;

internal class Audit(string folder)
{
    readonly Guid run = Guid.NewGuid();

    public bool Write(string type, string status, string result, object data, string? manager = null)
    {
        try
        {
            string local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            string dir = Directory.CreateDirectory(Path.Combine(local, "Volno")).FullName;
            long? free = null;
            try { free = new DriveInfo(Path.GetPathRoot(folder.Length == 0 ? local : folder)!).AvailableFreeSpace; }
            catch (Exception) { /* A disconnected drive still needs a log entry. */ }
            bool change = type is "plan" or "cleanup";
            bool docker = manager == "Docker";
            bool sdk = manager == "SDK a simulátory";
            var entry = new {
                id = Guid.NewGuid(), run, at = DateTimeOffset.Now, source = "live", type, status,
                area = sdk ? "volno.sdk" : docker ? "volno.docker" : "volno.gui",
                targets = new[] {sdk ? "SDK a simulátory" : docker ? "Docker Engine" : folder.Length == 0 ? "home+apps" : "folder"},
                method = sdk ? "Kontrolní sken, správce nebo systémový Koš podle plánu a ověření položek" : docker ? "Místní API, výběr přesných ID a kontrola stavu Dockeru" : type == "scan" ? "Rust, metadata a pravidla obnovitelných dat 7 dní" : "IFileOperation a kontrola cest",
                authorization = change ? "Uživatel potvrdil výběr." : null,
                guards = sdk ? new[] {"Jednorázový plán", "Kontrola projektů, verze, souborů a stavu zařízení", "Pouze vybraná ID"} : docker ? new[] {"Jednorázový plán", "Stejný místní engine", "Kontrola kontejnerů a cache", "Bez vynucení"} : change ? new[] {"Jednorázové ID", "Kontrola metadat a pravidel položky", "Pouze Koš"} : null,
                result, data = new {free_bytes = free, metrics = data}
            };
            string json = JsonSerializer.Serialize(entry, new JsonSerializerOptions {
                DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull
            });
            File.AppendAllText(Path.Combine(dir, "uklid.jsonl"), json + "\n");
            return true;
        }
        catch (Exception) { return false; }
    }
}
