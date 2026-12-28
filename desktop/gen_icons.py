import math, os, struct, zlib

def make_png(size):
    c = (size - 1) / 2.0
    r_outer = size * 0.45
    r_ring = size * 0.32
    r_ring_w = size * 0.055
    r_core = size * 0.13
    rows = []
    for y in range(size):
        row = bytearray([0])
        for x in range(size):
            d = math.hypot(x - c, y - c)
            if d <= r_outer:
                if abs(d - r_ring) <= r_ring_w:
                    row += bytes([240, 240, 244, 255])
                elif d <= r_core:
                    row += bytes([22, 185, 129, 255])
                else:
                    row += bytes([15, 15, 18, 255])
            else:
                row += bytes([0, 0, 0, 0])
        rows.append(bytes(row))
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xffffffff)
    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b"")

os.makedirs("desktop/src-tauri/icons", exist_ok=True)
open("desktop/src-tauri/icons/icon.png", "wb").write(make_png(128))
png32 = make_png(32)
ico = struct.pack("<HHH", 0, 1, 1) + struct.pack("<BBBBHHII", 32, 32, 0, 0, 1, 32, len(png32), 22) + png32
open("desktop/src-tauri/icons/icon.ico", "wb").write(ico)
print("Icons generated successfully.")
