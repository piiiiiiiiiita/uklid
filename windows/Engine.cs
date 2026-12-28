using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Uklid;

internal record DiskItem(string Path, ulong Bytes);
internal record Category(string Name, ulong Bytes, DiskItem[] Items);
internal record Candidate(ulong Id, string Name, string Reason, string Path, ulong Bytes);
internal record DevItem(string Kind, string Path, string? Project, ulong Bytes, ulong Reclaimable, ulong? Candidate, string Advice);
internal record DevGroup(string Name, string? Path, ulong Bytes, ulong Reclaimable, int[] Items,
    [property: JsonPropertyName("node_modules_bytes")] ulong? NodeModulesBytes);
internal record InventoryEntry(string Name, string? Path, ulong? Bytes, ulong? Unique, string Status, string Reason,
    [property: JsonPropertyName("docker_id")] ulong? DockerId,
    [property: JsonPropertyName("sdk_id")] ulong? SdkId);
internal record SdkItem(string Kind, string Id, string Name, string Path, ulong Bytes)
{
    public string Action => Kind switch { "Trash" => "Do Koše", "Rust" => "Odinstalovat · rustup", _ => "Trvale odebrat" };
}
internal record SdkPlan(SdkItem[] Items, [property: JsonPropertyName("sdk_count")] int SdkCount,
    [property: JsonPropertyName("trash_bytes")] ulong TrashBytes,
    [property: JsonPropertyName("estimated_bytes")] ulong EstimatedBytes)
{
    public int Devices => Items.Length - SdkCount;
    public bool TrashOnly => TrashBytes == EstimatedBytes;
    public string Confirm => TrashOnly ? "Přesunout do Koše" : TrashBytes > 0 ? "Potvrdit odebrání" : "Trvale odebrat";
}
internal record SdkPreview(ulong Token, SdkPlan Plan);
internal record DockerItem(string Id, string Name, ulong Bytes);
internal record DockerPlan(DockerItem[] Images, DockerItem[] Cache, bool Partial, string? Blocked,
    [property: JsonPropertyName("image_bytes")] ulong ImageBytes,
    [property: JsonPropertyName("cache_bytes")] ulong CacheBytes,
    [property: JsonPropertyName("estimated_bytes")] ulong EstimatedBytes,
    [property: JsonPropertyName("overlap_bytes")] ulong OverlapBytes);
internal record DockerPreview(ulong Token, DockerPlan Plan);
internal record RemovalOutcome(bool Success, int Removed, bool Verified,
    [property: JsonPropertyName("cache_reclaimed")] ulong? CacheReclaimed);
internal record InventoryPanel(string Owner, string Title, string Note, InventoryEntry[] Rows);
internal record Development(DevItem[] Items, DevGroup[] Groups, DevGroup[] Projects, InventoryPanel[] Inventory);
internal record Report(string Scope, ulong Bytes, ulong Files, ulong Skipped, Category[] Categories, Candidate[] Candidates, Development Development);

internal static class Engine
{
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    static extern bool GetDiskFreeSpaceExW(string directory, out ulong available, out ulong total, out ulong free);

    public static ulong? LowSpace(string folder)
    {
        var path = folder.Length == 0 ? Environment.GetFolderPath(Environment.SpecialFolder.UserProfile) : folder;
        if (path.Length == 0) return null;
        if (!Path.EndsInDirectorySeparator(path)) path += Path.DirectorySeparatorChar;
        return GetDiskFreeSpaceExW(path, out var available, out var total, out _) && total > 0 && (double)available / total < 0.1
            ? available : null;
    }

    const string Library = "uklid_core.dll";
    [DllImport(Library)] internal static extern void uklid_begin();
    [DllImport(Library)] internal static extern void uklid_cancel();
    [DllImport(Library)] internal static extern ulong uklid_progress();
    [DllImport(Library)] static extern IntPtr uklid_scan([MarshalAs(UnmanagedType.LPUTF8Str)] string root);
    [DllImport(Library)] static extern IntPtr uklid_sdk_preview([MarshalAs(UnmanagedType.LPUTF8Str)] string ids);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    delegate int Recycle([MarshalAs(UnmanagedType.LPUTF8Str)] string path);
    [DllImport(Library)] static extern IntPtr uklid_sdk_remove(ulong token, Recycle recycle);
    [DllImport(Library)] static extern IntPtr uklid_docker_preview([MarshalAs(UnmanagedType.LPUTF8Str)] string ids);
    [DllImport(Library)] static extern IntPtr uklid_docker_remove(ulong token);
    [DllImport(Library)] static extern IntPtr uklid_take(ulong id);
    [DllImport(Library)] static extern void uklid_free(IntPtr text);
    [DllImport(Library, CharSet = CharSet.Unicode, ExactSpelling = true)]
    static extern int uklid_recycle(string path, IntPtr owner);

    private static string? TakeString(IntPtr ptr)
    {
        if (ptr == IntPtr.Zero) return null;
        try { return Marshal.PtrToStringUTF8(ptr); }
        finally { uklid_free(ptr); }
    }

    public static Report Scan(string path) => Decode<Report>(uklid_scan(path)) ?? throw new IOException("Neúplná zpráva skeneru.");
    public static SdkPreview? PreviewSdk(ulong[] ids) => Decode<SdkPreview>(uklid_sdk_preview(JsonSerializer.Serialize(ids)));
    public static RemovalOutcome RemoveSdk(ulong token, IntPtr owner) =>
        OnSta(() => Decode<RemovalOutcome>(uklid_sdk_remove(token, path => {
            try { return uklid_recycle(path, owner); }
            catch (Exception) { return 0; }
        })) ?? throw new IOException("Výsledek odebrání SDK není znám.")).GetAwaiter().GetResult();
    public static DockerPreview? PreviewDocker(ulong[] ids) => Decode<DockerPreview>(uklid_docker_preview(JsonSerializer.Serialize(ids)));
    public static RemovalOutcome RemoveDocker(ulong token) => Decode<RemovalOutcome>(uklid_docker_remove(token)) ?? throw new IOException("Výsledek změny Dockeru není znám.");

    static T? Decode<T>(IntPtr ptr) where T : class
    {
        string json = TakeString(ptr) ?? throw new IOException("Jádro nevrátilo výsledek.");
        using var document = JsonDocument.Parse(json);
        if (document.RootElement.ValueKind == JsonValueKind.Null) return null;
        if (document.RootElement.TryGetProperty("error", out var error))
            throw new IOException(error.GetString());
        return document.Deserialize<T>(new JsonSerializerOptions(JsonSerializerDefaults.Web))
            ?? throw new IOException("Neúplná zpráva skeneru.");
    }

    public static Task<int> Trash(Candidate[] items, IntPtr owner) => OnSta(() => {
        int moved = 0;
        foreach (var choice in items)
        {
            var path = TakeString(uklid_take(choice.Id));
            if (path != null && path == choice.Path && uklid_recycle(path, owner) != 0) moved++;
        }
        return moved;
    });

    static Task<T> OnSta<T>(Func<T> action)
    {
        // Shell operations require an STA. Keep metadata checks off the UI thread.
        var done = new TaskCompletionSource<T>(TaskCreationOptions.RunContinuationsAsynchronously);
        var worker = new Thread(() =>
        {
            try { done.SetResult(action()); }
            catch (Exception error) { done.SetException(error); }
        });
        worker.SetApartmentState(ApartmentState.STA);
        worker.Start();
        return done.Task;
    }
}
