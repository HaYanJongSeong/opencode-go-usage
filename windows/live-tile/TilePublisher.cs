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
if (args.Length != 0) return 2;
using var instance = new Mutex(true, "OpenCode.QuotaTile.Watcher", out var first);
if (!first) return 0;
var updater = TileUpdateManager.CreateTileUpdaterForApplication();
string? previous = null;
string? lastImageError = null;
while (true)
{
    var now = DateTimeOffset.Now;
    DateTimeOffset expiry = default;
    (string Go, string Codex)? quota = null;
    var stale = false;
    try
    {
        using var input = File.Open(TileContent.SelectFeed(feed), FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
        if (input.Length > 16384) throw new InvalidDataException();
        using var snapshot = JsonDocument.Parse(input);
        quota = TileContent.Read(snapshot.RootElement, now, out expiry);
        stale = quota is not null && expiry <= now;
    }
    catch (Exception error) when (error is IOException or JsonException) { }
    var rows = TileContent.Rows(quota, stale);
    var identity = string.Join('\n', rows) + "\n" + expiry.ToUnixTimeSeconds();
    if (identity != previous)
    {
        try
        {
            var folder = Path.Combine(ApplicationData.Current.LocalFolder.Path, "quota-tiles");
            var images = TileImages.Write(folder, rows, now);
            Publish(images);
            lastImageError = null;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or
            ArgumentException or InvalidOperationException or ExternalException)
        {
            if (lastImageError != error.Message) Console.Error.WriteLine($"Tile image unavailable: {error.Message}");
            lastImageError = error.Message;
            Publish(null);
        }
        previous = identity;
    }
    Thread.Sleep(TimeSpan.FromSeconds(5));

    void Publish(string[]? images)
    {
        var xml = new XmlDocument();
        xml.LoadXml(TileContent.Render(rows, images).ToString());
        var notification = new TileNotification(xml);
        if (quota is not null && !stale) notification.ExpirationTime = expiry;
        updater.Update(notification);
    }
}
