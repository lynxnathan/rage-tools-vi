#!/usr/bin/env python3
"""Convert a raw RGBA dump (u32 width, u32 height, then pixels) to a PNG.

`rage-formats image` writes the raw form because a PNG needs a deflate stream and that
crate has no dependencies; the converter is here, in the layer that already has zlib.
"""
import struct
import sys
import zlib


def chunk(kind: bytes, body: bytes) -> bytes:
    return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)


def main():
    source, target = sys.argv[1], sys.argv[2]
    blob = open(source, "rb").read()
    width, height = struct.unpack_from("<2I", blob, 0)
    pixels = blob[8:]
    stride = width * 4
    rows = b"".join(b"\x00" + pixels[y * stride:(y + 1) * stride] for y in range(height))
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">2I5B", width, height, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(rows, 9))
        + chunk(b"IEND", b"")
    )
    open(target, "wb").write(png)
    print(f"{target}: {width}x{height}, {len(png)} bytes")


if __name__ == "__main__":
    main()
