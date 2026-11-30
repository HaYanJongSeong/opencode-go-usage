#nullable enable
using System.Globalization;
using System.Text.Json;
using System.Xml.Linq;

internal static class TileContent
{
    internal static readonly TimeSpan Lifetime = TimeSpan.FromMinutes(2);
    internal static readonly (string Template, int Width, int Height)[] Sizes =
        [("TileMedium", 150, 150), ("TileWide", 310, 150)];

    internal static string SelectFeed(string folder) =>
        Path.Combine(folder, File.Exists(Path.Combine(folder, "local.enabled")) ? "local-quota.json" : "quota.json");

    internal static (string Go, string Codex)? Read(JsonElement snapshot, DateTimeOffset now, out DateTimeOffset expires)
    {
        expires = default;
        if (snapshot.ValueKind == JsonValueKind.Object &&
            snapshot.TryGetProperty("checkedAt", out var stamp) && stamp.ValueKind == JsonValueKind.String &&
            stamp.TryGetDateTimeOffset(out var checkedAt) && checkedAt <= now)
        {
            expires = checkedAt + Lifetime;
            return (Provider(snapshot, "go", "Go"), Provider(snapshot, "codex", "Codex"));
        }
        return null;
    }

    internal static string[] Rows((string Go, string Codex)? sample, bool stale = false)
    {
        if (sample is not { } quota) return ["조회 필요"];
        var go = quota.Go[3..];
        var windows = go.Split(" · ");
        // The feed preserves the service's rolling, weekly, monthly order.
        string[] goRows = windows.Length switch
        {
            3 => ["Go", "5h   " + windows[0], "주간 " + windows[1], "월간 " + windows[2]],
            2 => ["Go " + windows[0], "     " + windows[1]],
            _ => [quota.Go],
        };
        var codex = quota.Codex.Split(" · ");
        string[] rows = [..goRows, ..codex.Select((row, index) => index == 0 ? row : "      " + row)];
        // An old reading is still useful, but never present it as current.
        if (stale) rows[0] += " (지난 값)";
        return rows;
    }

    internal static XElement Render(string[] rows, string[]? images = null)
    {
        return new XElement("tile", new XElement("visual",
            new XAttribute("branding", "none"),
            Sizes.Select((size, index) => new XElement("binding", new XAttribute("template", size.Template),
                images is null
                    ? rows.Select(row => new XElement("text", new XAttribute("hint-wrap", "true"),
                        new XAttribute("hint-style", "caption"), row)).ToArray()
                    : [new XElement("image", new XAttribute("placement", "background"),
                        new XAttribute("hint-overlay", "0"), new XAttribute("src", images[index]),
                        new XAttribute("alt", string.Join(", ", rows)))]))));
    }

    private static string Provider(JsonElement snapshot, string key, string name)
    {
        if (!snapshot.TryGetProperty(key, out var section) || section.ValueKind != JsonValueKind.Object)
            return name + " 조회 불가";
        if (section.TryGetProperty("error", out var error))
            return name + (error.ValueKind == JsonValueKind.Object &&
                error.TryGetProperty("code", out var code) && code.ValueKind == JsonValueKind.String &&
                code.GetString() == "expired" ? " 구독 만료" : " 조회 불가");
        if (!section.TryGetProperty("windows", out var windows) || windows.ValueKind != JsonValueKind.Array)
            return name + " 조회 불가";
        var labels = new List<string>();
        foreach (var window in windows.EnumerateArray())
        {
            if (window.ValueKind != JsonValueKind.Object ||
                !window.TryGetProperty("remainingPercent", out var amount) || amount.ValueKind != JsonValueKind.Number ||
                !amount.TryGetDouble(out var percent) || !double.IsFinite(percent) || percent is < 0 or > 100)
                return name + " 조회 불가";
            labels.Add(percent.ToString("0.##", CultureInfo.InvariantCulture) + "%");
        }
        return labels.Count == 0 ? name + " 조회 불가" : name + " " + string.Join(" · ", labels);
    }
}
