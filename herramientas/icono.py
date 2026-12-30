"""Genera recursos/captura.ico: dos esquinas de selección y un punto."""
import os, struct, zlib
def caja(x, y, x0, y0, x1, y1, r):
    dx = max(x0 + r - x, x - (x1 - r), 0); dy = max(y0 + r - y, y - (y1 - r), 0)
    return x0 <= x <= x1 and y0 <= y <= y1 and dx * dx + dy * dy <= r * r
def color(x, y):
    if x + y > 1: x, y = 1 - x, 1 - y  # la figura es simétrica respecto al centro
    esquina = caja(x, y, .08, .08, .60, .21, .065) or caja(x, y, .08, .08, .21, .60, .065)
    punto = (x - .5) ** 2 + (y - .5) ** 2 <= .11 ** 2
    return (0x4D, 0xA8, 0xFF) if esquina or punto else None
def imagen(n, s=4):
    f = []
    for y in range(n):
        for x in range(n):
            c = [color((x + (i + .5) / s) / n, (y + (j + .5) / s) / n) for i in range(s) for j in range(s)]
            v = [k for k in c if k]
            f.append(tuple(sum(k[i] for k in v) // len(v) for i in range(3)) + (255 * len(v) // len(c),) if v else (0, 0, 0, 0))
    return f
def png(n):
    p = imagen(n)
    crudo = b"".join(b"\0" + b"".join(bytes(p[y * n + x]) for x in range(n)) for y in range(n))
    t = lambda k, d: struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d))
    return b"\x89PNG\r\n\x1a\n" + t(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 6, 0, 0, 0)) + t(b"IDAT", zlib.compress(crudo, 9)) + t(b"IEND", b"")
ims = [(n, png(n)) for n in (16, 20, 24, 32, 40, 48, 64, 256)]
pos, cab, cuerpo = 6 + 16 * len(ims), struct.pack("<HHH", 0, 1, len(ims)), b""
for n, d in ims:
    cab += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(d), pos + len(cuerpo)); cuerpo += d
open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "recursos", "captura.ico"), "wb").write(cab + cuerpo)
