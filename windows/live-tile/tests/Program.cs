using System.Drawing.Imaging;
using System.Drawing.Drawing2D;
using System.Text.Json;

static void Check(bool condition, string message)
{
    if (!condition) throw new Exception(message);
}

// This same test apphost also serves as a native CLI fixture for the PowerShell tests.
if (Environment.GetEnvironmentVariable("FAKE_QUOTA_MODE") is { } mode)
{
    if (args.Length != 6 || !args.Take(5).SequenceEqual(
            ["--standalone", "api", "post", "/api/rpc/go-codex-quota/read", "--data"])) return 8;
    using var input = JsonDocument.Parse(args[5]);
    using var config = JsonDocument.Parse(Environment.GetEnvironmentVariable("OPENCODE_CONFIG_CONTENT") ?? "{}");
    if (input.RootElement.GetProperty("input").EnumerateObject().Any() ||
        config.RootElement.GetProperty("plugins")[0].GetString() != Directory.GetCurrentDirectory().Replace('\\', '/')) return 9;
    Console.Error.WriteLine("RAW_RPC_SECRET");
    if (mode == "fail") return 7;
    if (mode == "timeout") Thread.Sleep(TimeSpan.FromSeconds(60));
    if (mode == "bad") { Console.WriteLine("not-json"); return 0; }
    if (mode == "large") { Console.WriteLine(new string('x', 100000)); return 0; }
    var checkedAt = DateTimeOffset.UtcNow.AddMinutes(mode == "stale" ? -3 : 0).ToString("O");
    var go = mode is "transient" or "expired"
        ? """{"error":{"code":"CODE","message":"SECRET"}}""".Replace("CODE", mode == "expired" ? mode : "network")
        : """{"label":"SECRET","windows":[{"remainingPercent":93.9,"resetsAt":"2026-11-30T05:00:00Z"},{"remainingPercent":80},{"remainingPercent":70}]}""";
    if (mode == "missing") go = go.Replace("remainingPercent", "unexpected");
    if (mode == "badreset") go = go.Replace("2026-11-30T05:00:00Z", "SECRET");
    var payload = $$$"""{"checkedAt":"{{{checkedAt}}}","go":{{{go}}},"codex":{"windows":[{"remainingPercent":0,"resetsAt":null,"token":"SECRET"}]}}""";
    Console.WriteLine(mode == "bare" ? payload : "{\"output\":" + payload + "}");
    return 0;
}

var feed = Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString("N"));
Directory.CreateDirectory(feed);
try
{
    var shared = Path.Combine(feed, "quota.json");
    var local = Path.Combine(feed, "local-quota.json");
    var marker = Path.Combine(feed, "local.enabled");
    File.WriteAllText(shared, "shared");
    File.WriteAllText(local, "local");
    Check(TileContent.SelectFeed(feed) == shared, "Local file alone must not activate local mode.");
    File.WriteAllText(marker, "");
    File.WriteAllText(shared, "new shared");
    Check(TileContent.SelectFeed(feed) == local, "Shared writes must not override local data.");
    File.Delete(local);
    Check(TileContent.SelectFeed(feed) == local, "Opted-in watcher must not fall back to shared on failure.");
    File.Delete(marker);
    Check(TileContent.SelectFeed(feed) == shared, "Removing opt-in must restore the shared feed.");
}
finally { Directory.Delete(feed, recursive: true); }

var now = DateTimeOffset.Parse("2026-11-27T00:00:30Z");
using var data = JsonDocument.Parse("""
    {"checkedAt":"2026-11-27T00:00:00Z",
     "go":{"windows":[{"remainingPercent":0,"resetsAt":"2026-11-27T01:00:00Z"},
                         {"remainingPercent":99.99},{"remainingPercent":100}]},
     "codex":{"windows":[{"remainingPercent":99.99,"resetsAt":"2026-11-27T10:00:00Z"},{"remainingPercent":100}]}}
    """);
var quota = TileContent.Read(data.RootElement, now, out var expiry);
var rows = TileContent.Rows(quota);
Check(rows.SequenceEqual(["Go", "5h   0%", "주간 99.99%", "월간 100%", "Codex 99.99%", "      100%"]), "Unexpected quota rows.");
Check(expiry == now.AddSeconds(90), "Notification must expire 2 minutes from observation.");
var oldQuota = TileContent.Read(data.RootElement, expiry, out var staleExpiry);
Check(oldQuota is not null && staleExpiry == expiry, "An old observation stays readable with its real expiry.");
var staleRows = TileContent.Rows(oldQuota, stale: true);
Check(staleRows.SequenceEqual(["Go (지난 값)", "5h   0%", "주간 99.99%", "월간 100%", "Codex 99.99%", "      100%"]),
    "Stale tile must keep the last reading and mark it as old.");
using var daysOld = JsonDocument.Parse("""
    {"checkedAt":"2026-11-27T06:01:19Z",
     "go":{"windows":[{"remainingPercent":97.05,"resetsAt":"2026-11-27T09:27:53Z"},
                      {"remainingPercent":96.38,"resetsAt":"2026-11-30T00:00:00Z"}]},
     "codex":{"windows":[{"remainingPercent":79,"resetsAt":"2026-12-03T12:49:47Z"}]}}
    """);
var daysOldRows = TileContent.Rows(
    TileContent.Read(daysOld.RootElement, DateTimeOffset.Parse("2026-11-30T00:00:00Z"), out _), stale: true);
Check(daysOldRows.Contains("Go 97.05% (지난 값)") && daysOldRows.Contains("Codex 79%") &&
      !daysOldRows.Contains("조회 필요"), "A days-old feed must show the last reading instead of only 조회 필요.");
using var partial = JsonDocument.Parse("""
    {"checkedAt":"2026-11-27T00:00:00Z","go":{"error":{"code":"expired"}},"codex":{"windows":[{"remainingPercent":0}]}}
    """);
var partialRows = TileContent.Rows(TileContent.Read(partial.RootElement, now, out _));
Check(partialRows.SequenceEqual(["Go 구독 만료", "Codex 0%"]), "Partial expiry or zero lost.");
var unavailable = TileContent.Rows(null);
Check(unavailable.SequenceEqual(["조회 필요"]), "A missing or unusable snapshot still requires a fresh lookup.");
var fallback = TileContent.Render(rows);
Check(fallback.Descendants("binding").Count(b => b.Elements("text").Select(t => t.Value).SequenceEqual(rows)) == 2,
    "Both sizes need readable adaptive fallback.");

using var fonts = TileImages.OpenFontCollection();
Console.WriteLine($"Resolved Windows font: {fonts.Families.Single().Name}");
var artifacts = Path.GetFullPath("preview");
Directory.CreateDirectory(artifacts);
foreach (var sample in new[] { ("Quota", rows), ("Stale", staleRows), ("Unavailable", unavailable),
    ("Partial", partialRows), ("LongStatus", new[] { "Go 구독 만료", "Codex 조회 불가" }) })
foreach (var size in TileContent.Sizes)
{
    using var image = TileImages.Draw(sample.Item2, size.Width, size.Height, out var fontPixels);
    var path = Path.Combine(artifacts, sample.Item1 + "-" + size.Width + ".png");
    image.Save(path, ImageFormat.Png);
    using var png = new Bitmap(path);
    var count = 0;
    var smooth = 0;
    var left = png.Width;
    var top = png.Height;
    var right = -1;
    var bottom = -1;
    var paintedRows = new bool[png.Height];
    for (var y = 0; y < png.Height; y++)
    for (var x = 0; x < png.Width; x++)
    {
        var pixel = png.GetPixel(x, y);
        if (pixel.ToArgb() == TileImages.Background.ToArgb()) continue;
        if (pixel.ToArgb() != TileImages.Ink.ToArgb() && pixel.ToArgb() != TileImages.Accent.ToArgb()) smooth++;
        count++;
        left = Math.Min(left, x);
        top = Math.Min(top, y);
        right = Math.Max(right, x);
        bottom = Math.Max(bottom, y);
        paintedRows[y] = true;
    }
    Check(png.Width == size.Width && png.Height == size.Height && count > 40, "PNG had wrong size or no text.");
    var padding = TileImages.Padding;
    Check(left >= padding && top >= padding && right < png.Width - padding && bottom < png.Height - padding, "Text overflowed tile margins.");
    var codexStart = Array.FindIndex(sample.Item2, row => row.StartsWith("Codex "));
    var expectedRows = size.Width > size.Height && codexStart > 0
        ? Math.Max(codexStart, sample.Item2.Length - codexStart) : sample.Item2.Length;
    Check(paintedRows.Where((painted, y) => painted && (y == 0 || !paintedRows[y - 1])).Count() >= expectedRows,
        "A row is missing or vertically overlaps another row.");
    Check(sample.Item1 == "Quota" ? fontPixels > 18 : fontPixels >= 16, "Auto-fit selected an unexpectedly small size.");
    if (sample.Item1 == "Quota") Check(smooth > 40, "Expected grayscale-antialiased strokes in the native quota PNG.");
    Console.WriteLine($"{size.Width}x{size.Height}, font {fontPixels}px, bounds ({left},{top})–({right},{bottom}), {smooth} edge pixels: {path}");
    if (sample.Item1 == "Quota")
    {
        var previewWidth = (size.Width * 125 + 75) / 150;
        using var preview = new Bitmap(previewWidth, 125);
        using (var graphics = Graphics.FromImage(preview))
        {
            graphics.Clear(TileImages.Background);
            graphics.InterpolationMode = InterpolationMode.HighQualityBicubic;
            graphics.DrawImage(png, new Rectangle(0, 0, previewWidth, 125));
        }
        var reducedPath = Path.Combine(artifacts, $"Quota-{previewWidth}x125.png");
        preview.Save(reducedPath, ImageFormat.Png);
        Console.WriteLine($"{previewWidth}x125 reduced preview: {reducedPath}");
    }
}
var folder = Path.Combine(artifacts, "quota-tiles");
var images = TileImages.Write(folder, rows, now);
Check(TileContent.Render(rows, images).Descendants("image").Select(e => e.Attribute("src")!.Value).SequenceEqual(images) &&
    images.All(uri => uri.StartsWith("ms-appdata:///local/quota-tiles/") && File.Exists(Path.Combine(folder, uri.Split('/').Last()))),
    "Image bindings must use available package-local files.");
Console.WriteLine("PASS: percentages only, true zero, provider expiry, stale last reading with marker, adaptive fallback, and local PNG bindings");

return 0;
