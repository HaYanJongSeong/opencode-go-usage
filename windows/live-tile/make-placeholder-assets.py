"""Generate temporary package validation assets, not a release icon."""

from pathlib import Path
from struct import pack
import sys
from zlib import compress, crc32


def chunk(kind: bytes, data: bytes) -> bytes:
    return pack(">I", len(data)) + kind + data + pack(">I", crc32(kind + data))


def png(width: int, height: int) -> bytes:
    line = b"\0" + b"\x20\x30\x40" * width
    return (b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", compress(line * height)) + chunk(b"IEND", b""))


output = Path(sys.argv[1])
output.mkdir(parents=True, exist_ok=True)
for name, width, height in (("Store", 50, 50), ("Small", 44, 44), ("Medium", 150, 150), ("Wide", 310, 150)):
    (output / f"{name}.png").write_bytes(png(width, height))
