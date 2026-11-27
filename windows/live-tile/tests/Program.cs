using System.Drawing.Imaging;
using System.Drawing.Drawing2D;
using System.Text.Json;

static void Check(bool condition, string message)
{
    if (!condition) throw new Exception(message);
}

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
var stale = TileContent.Rows(TileContent.Read(data.RootElement, expiry, out var staleExpiry));
Check(stale.SequenceEqual(["조회 필요"]) && staleExpiry == default, "Stale status must persist without percentages.");
using var partial = JsonDocument.Parse("""
    {"checkedAt":"2026-11-27T00:00:00Z","go":{"error":{"code":"expired"}},"codex":{"windows":[{"remainingPercent":0}]}}
    """);
var partialRows = TileContent.Rows(TileContent.Read(partial.RootElement, now, out _));
Check(partialRows.SequenceEqual(["Go 구독 만료", "Codex 0%"]), "Partial expiry or zero lost.");
var fallback = TileContent.Render(rows);
Check(fallback.Descendants("binding").Count(b => b.Elements("text").Select(t => t.Value).SequenceEqual(rows)) == 2,
    "Both sizes need readable adaptive fallback.");

using var fonts = TileImages.OpenFontCollection();
Console.WriteLine($"Resolved Windows font: {fonts.Families.Single().Name}");
var artifacts = Path.GetFullPath("preview");
Directory.CreateDirectory(artifacts);
foreach (var sample in new[] { ("Quota", rows), ("Unavailable", stale), ("Partial", partialRows),
    ("LongStatus", new[] { "Go 구독 만료", "Codex 조회 불가" }) })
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
Console.WriteLine("PASS: percentages only, true zero, provider expiry, stale state, adaptive fallback, and local PNG bindings");
