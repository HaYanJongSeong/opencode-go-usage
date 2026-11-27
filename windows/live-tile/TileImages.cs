using System.Drawing;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.Security.Cryptography;
using System.Text;

internal static class TileImages
{
    internal const string Family = "NeoDunggeunmo Code";
    internal const int Padding = 8;
    private const int Gutter = 12;
    private const int RowGap = 4;
    internal static readonly Color Background = Color.FromArgb(21, 37, 48);
    internal static readonly Color Ink = Color.FromArgb(195, 207, 216);
    internal static readonly Color Accent = Color.FromArgb(163, 204, 197);
    internal static PrivateFontCollection OpenFontCollection()
    {
        var path = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Fonts), "neodgm_code.ttf");
        if (!File.Exists(path)) throw new FileNotFoundException($"Installed font file not found: {path}");
        var fonts = new PrivateFontCollection();
        try
        {
            fonts.AddFontFile(path);
            var names = fonts.Families.Select(family => family.Name).ToArray();
            if (names.Length == 1 && names[0] is Family or "Neo둥근모 Code") return fonts;
            throw new InvalidOperationException($"Expected {Family}; installed file reported {string.Join(", ", names)}.");
        }
        catch
        {
            fonts.Dispose();
            throw;
        }
    }

    internal static Bitmap Draw(string[] rows, int width, int height, out int fontPixels)
    {
        var bitmap = new Bitmap(width, height);
        try
        {
            using var graphics = Graphics.FromImage(bitmap);
            using var fonts = OpenFontCollection();
            using var family = fonts.Families.Single();
            using var format = StringFormat.GenericTypographic;
            using var accent = new SolidBrush(Accent);
            using var ink = new SolidBrush(Ink);
            // Grayscale coverage survives Start's resampling without RGB subpixel fringes.
            graphics.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
            graphics.Clear(Background);
            var codexStart = Array.FindIndex(rows, row => row.StartsWith("Codex "));
            var split = width > height && codexStart > 0 ? codexStart : rows.Length;
            var depth = Math.Max(split, rows.Length - split);
            var cells = rows.Select(row =>
            {
                if (!row.EndsWith('%')) return (Label: row, Value: "");
                var end = row.LastIndexOf(' ');
                return end < 0 ? (Label: "", Value: row) : (Label: row[..end].TrimEnd(), Value: row[(end + 1)..]);
            }).ToArray();
            for (var size = height - 2 * Padding; size >= 12; size--)
            {
                using var font = new Font(family, size, FontStyle.Regular, GraphicsUnit.Pixel);
                var lineHeight = (int)Math.Ceiling(font.GetHeight(graphics));
                var blockHeight = depth * lineHeight + (depth - 1) * RowGap;
                if (blockHeight > height - 2 * Padding) continue;
                int Measure(string text) => (int)Math.Ceiling(graphics.MeasureString(text, font, PointF.Empty, format).Width);
                var labels = cells.Select(cell => Measure(cell.Label)).ToArray();
                var values = cells.Select(cell => Measure(cell.Value)).ToArray();
                int ColumnWidth(int start, int count) => Enumerable.Range(start, count)
                    .Select(i => labels[i] + (labels[i] > 0 && values[i] > 0 ? 8 : 0) + values[i]).DefaultIfEmpty().Max();
                var leftWidth = ColumnWidth(0, split);
                var rightWidth = ColumnWidth(split, rows.Length - split);
                var blockWidth = leftWidth + (rightWidth > 0 ? Gutter + rightWidth : 0);
                if (blockWidth > width - 2 * Padding) continue;
                var freeWidth = width - 2 * Padding - blockWidth;
                // Use spare width to separate providers, and center a single status line.
                var left = rows.Length == 1 ? Padding + freeWidth / 2 : Padding;
                var right = Padding + leftWidth + Gutter + freeWidth;
                var top = (height - blockHeight) / 2;
                for (var i = 0; i < rows.Length; i++)
                {
                    var secondColumn = i >= split;
                    var line = secondColumn ? i - split : i;
                    var x = secondColumn ? right : left;
                    var y = top + line * (lineHeight + RowGap);
                    var brush = i == 0 || i == codexStart ? accent : ink;
                    if (cells[i].Label.Length > 0) graphics.DrawString(cells[i].Label, font, brush, new PointF(x, y), format);
                    if (cells[i].Value.Length > 0)
                        graphics.DrawString(cells[i].Value, font, brush,
                            new PointF(x + (secondColumn ? rightWidth : leftWidth) - values[i], y), format);
                }
                fontPixels = size;
                return bitmap;
            }
            throw new InvalidOperationException("Quota text does not fit the tile bitmap.");
        }
        catch
        {
            bitmap.Dispose();
            throw;
        }
    }

    internal static string[] Write(string folder, string[] rows, DateTimeOffset now)
    {
        Directory.CreateDirectory(folder);
        // Include the rendering revision so upgrades don't reuse smaller cached PNGs.
        var key = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes("smooth1\n" + string.Join('\n', rows))))[..20];
        var uris = new List<string>();
        foreach (var size in TileContent.Sizes)
        {
            var filename = $"q1-{key}-{size.Width}.png";
            var path = Path.Combine(folder, filename);
            if (!File.Exists(path))
            {
                using var bitmap = Draw(rows, size.Width, size.Height, out _);
                var pending = path + ".tmp";
                try
                {
                    bitmap.Save(pending, ImageFormat.Png);
                    File.Move(pending, path);
                }
                finally { File.Delete(pending); }
            }
            File.SetLastWriteTimeUtc(path, now.UtcDateTime);
            uris.Add("ms-appdata:///local/quota-tiles/" + filename);
        }
        foreach (var path in Directory.EnumerateFiles(folder, "q1-*.png"))
            if (File.GetLastWriteTimeUtc(path) < now.UtcDateTime - 2 * TileContent.Lifetime) File.Delete(path);
        return uris.ToArray();
    }
}
