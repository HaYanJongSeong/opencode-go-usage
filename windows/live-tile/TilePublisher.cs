using System.Diagnostics;
#nullable enable
using System.Text.Json;
using System.Runtime.InteropServices;
using Windows.Data.Xml.Dom;
using Windows.Storage;
using Windows.UI.Notifications;

var feed = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
    "OpenCodeQuotaTileFeed");
if (args is ["--receive"])
{
    var inbox = Path.Combine(feed, "quota.json");
    using var stdin = Console.OpenStandardInput();
    var bytes = new byte[16385];
    var length = stdin.ReadAtLeast(bytes, bytes.Length, false);
    if (length == bytes.Length || length == 0) return 2;
    using var sample = JsonDocument.Parse(bytes.AsMemory(0, length));
    var clock = DateTimeOffset.Now;
    if (TileContent.Read(sample.RootElement, clock, out var expires) is not { } quota || expires <= clock) return 3;
    Directory.CreateDirectory(Path.GetDirectoryName(inbox)!);
    var pending = inbox + "." + Guid.NewGuid().ToString("N") + ".tmp";
    try
    {
        File.WriteAllBytes(pending, bytes.AsSpan(0, length));
        File.Move(pending, inbox, overwrite: true);
    }
    finally { File.Delete(pending); }
    Console.WriteLine($"Accepted {expires - TileContent.Lifetime:O}: Go percent={quota.Go.Contains('%')}; Codex percent={quota.Codex.Contains('%')}");
    return 0;
}
if (args is not ["--refresh", var tick] || !long.TryParse(tick,out var started)) return 2;
using var instance = new Mutex(true, "OpenCode.QuotaTile.OneShot", out var first);
if (!first) return 0;
var state = ApplicationData.Current.LocalFolder.Path;
var status = Path.Combine(state, "start-status.txt");
var fastStatus = Path.Combine(state, "fast-status.txt");
long firstUpdateMs = -1;
int lastImageCount = 0;
string? lastKey = null;
Refresh(Environment.ProcessId);
return 0;
void Report(string value)
{
    try { File.WriteAllText(status, $"{DateTimeOffset.Now:O} {value}"); }
    catch (IOException) { }
}
void FastReport(int number, long workMs)
{
    try { File.WriteAllText(fastStatus, $"{DateTimeOffset.Now:O} {number} fast via=cache images={lastImageCount} workMs={workMs} totalMs={Environment.TickCount64-started}"); }
    catch (IOException) { }
}
void Refresh(int number)
{
    var watch = Stopwatch.StartNew();
    var cached = Render(number, watch, "cache", false, true, false);
    if (cached != null)
    {
        firstUpdateMs = watch.ElapsedMilliseconds;
        FastReport(number, firstUpdateMs);
    }
    var ok = TryReader("quota-reader.exe", out var source) || TryReader("quota-reader-open.exe", out source);
    Render(number, watch, ok ? source : "cache", ok, false, true);
}
bool TryReader(string file, out string source)
{
    source = "none";
    try {
        var info = new ProcessStartInfo(Path.Combine(AppContext.BaseDirectory, file)) {
            UseShellExecute=false, CreateNoWindow=true, RedirectStandardOutput=true
        };
        using var reader = Process.Start(info);
        if (reader == null) return false;
        var output = reader.StandardOutput.ReadToEndAsync();
        if (!reader.WaitForExit(30000)) { reader.Kill(true); return false; }
        if (reader.ExitCode != 0 || !output.Wait(1000)) return false;
        var json = output.Result;
        using var doc = JsonDocument.Parse(json);
        var now = DateTimeOffset.Now;
        if (TileContent.Read(doc.RootElement, now, out var expires) == null || expires <= now) return false;
        var candidate = expires - TileContent.Lifetime;
        try {
            using var old = File.OpenRead(Path.Combine(feed, "local-quota.json"));
            using var previous = JsonDocument.Parse(old);
            if (TileContent.Read(previous.RootElement, now, out var oldExpires) != null &&
                oldExpires - TileContent.Lifetime > candidate) return false;
        } catch (Exception e) when (e is IOException or JsonException or InvalidDataException or UnauthorizedAccessException) { }
        Directory.CreateDirectory(feed);
        var pending = Path.Combine(feed,"manual.pending");
        File.WriteAllText(pending,json);
        File.Move(pending,Path.Combine(feed,"local-quota.json"),true);
        source = file;
        return true;
    } catch (Exception e) when (e is System.ComponentModel.Win32Exception or IOException or UnauthorizedAccessException or JsonException or AggregateException) { return false; }
}
string? Render(int number, Stopwatch watch, string source, bool ok, bool forceFresh, bool report)
{
    var now = DateTimeOffset.Now;
    DateTimeOffset expiry = default;
    (string Go, string Codex)? quota = null;
    try {
        using var input = File.OpenRead(Path.Combine(feed,"local-quota.json"));
        if (input.Length > 16384) throw new InvalidDataException();
        using var snapshot = JsonDocument.Parse(input);
        quota = TileContent.Read(snapshot.RootElement, now, out expiry);
    } catch (Exception e) when (e is IOException or JsonException or InvalidDataException or UnauthorizedAccessException) { }
    if (quota == null && !ok && !report) return null;
    var fresh = quota != null && (forceFresh || expiry > now);
    var rows = TileContent.Rows(quota, !fresh);
    var key = string.Join('\n', rows);
    if (key == lastKey)
    {
        if (report) Report($"{number} {(fresh ? "updated" : "stale")} via={(ok ? source : "cached")} unchanged workMs={watch.ElapsedMilliseconds} totalMs={Environment.TickCount64-started} fastMs={firstUpdateMs}");
        return key;
    }
    string[]? images = null;
    try { images = TileImages.Write(Path.Combine(state,"quota-tiles"),rows,now); }
    catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException or InvalidOperationException or ExternalException) { }
    lastImageCount = images?.Length ?? 0;
    var tileUpdater = TileUpdateManager.CreateTileUpdaterForApplication();
    var setting = tileUpdater.Setting;
    var xml = new XmlDocument();
    xml.LoadXml(TileContent.Render(rows, images).ToString());
    tileUpdater.Update(new TileNotification(xml));
    lastKey = key;
    if (report) Report($"{number} {(fresh ? "updated" : "stale")} via={(ok ? source : "cached")} images={images?.Length ?? 0} setting={setting} workMs={watch.ElapsedMilliseconds} totalMs={Environment.TickCount64-started} fastMs={firstUpdateMs}");
    return key;
}
