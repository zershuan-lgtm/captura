"""Genera src/sonidos/*.qoa a partir de cinco muestras de VCSL (CC0).

Uso: python herramientas/sonidos.py <carpeta con los .wav> [carpeta para .wav de escucha]
Cada sonido son dos notas suaves encadenadas, en mono a 44,1 kHz, comprimidas con el
esquema QOA (3,2 bits por muestra). Archivo: nº de muestras (u32 LE) + bloques de 8 bytes.
"""
import math, os, struct, sys

HZ = 44100
SONIDOS = {  # nombre: (nota 1, nota 2, separación en s, duración en s)
    "madera": ("mar_c4", "mar_g4", 0.075, 0.60),
    "cristal": ("vib_c5", "vib_e5", 0.080, 0.85),
    "kalimba": ("kal_e5", "kal_e5*1.5", 0.080, 0.75),
}

def leer(ruta):
    d = open(ruta, "rb").read()
    i, fmt = 12, None
    while i + 8 <= len(d):
        tag, n = d[i:i+4], struct.unpack_from("<I", d, i + 4)[0]
        if tag == b"fmt ":
            fmt = struct.unpack_from("<HHIIHH", d, i + 8)
        if tag == b"data":
            datos = d[i+8:i+8+n]
        i += 8 + n + (n & 1)
    _, can, hz, _, paso, bits = fmt
    assert bits in (16, 24), fmt
    b = bits // 8
    esc = float(1 << (bits - 1))
    m = [sum(int.from_bytes(datos[k+c*b:k+c*b+b], "little", signed=True) for c in range(can)) / can / esc
         for k in range(0, len(datos) - paso + 1, paso)]
    if hz != HZ:  # remuestreo cúbico
        r, sal = hz / HZ, []
        for i in range(int((len(m) - 4) / r)):
            k = int(i * r)
            t = i * r - k
            p0, p1, p2, p3 = m[max(k - 1, 0)], m[k], m[k + 1], m[k + 2]
            sal.append(p1 + 0.5 * t * (p2 - p0 + t * (2*p0 - 5*p1 + 4*p2 - p3 + t * (3*(p1 - p2) + p3 - p0))))
        m = sal
    # quitar el silencio previo al golpe y normalizar
    pico = max(map(abs, m))
    ini = next(k for k, v in enumerate(m) if abs(v) > pico * 0.02)
    return [v / pico for v in m[max(0, ini - 40):]]

def nota(carpeta, n):
    """"x" es la muestra x.wav; "x*1.5" es la misma, una quinta más aguda."""
    n, _, k = n.partition("*")
    m = leer(os.path.join(carpeta, n + ".wav"))
    if not k:
        return m
    k = float(k)
    return [m[int(i * k)] + (m[int(i * k) + 1] - m[int(i * k)]) * (i * k % 1) for i in range(int((len(m) - 2) / k))]

def suavizar(m, corte=3500):
    k, y, sal = 1 - math.exp(-2 * math.pi * corte / HZ), 0, []
    for v in m:
        y += k * (v - y)
        sal.append(y)
    return sal

def frecuencia(m):
    """Pico espectral, para comprobar que cada muestra es la nota que dice."""
    t = m[2000:2000+8192]
    def e(f):
        w = 2 * math.pi * f / HZ
        return math.hypot(sum(v * math.cos(w * i) for i, v in enumerate(t)), sum(v * math.sin(w * i) for i, v in enumerate(t)))
    return max((220 * 2 ** (n / 24) for n in range(72)), key=e)

def montar(a, b, sep, dur):
    n, s = int(dur * HZ), int(sep * HZ)
    out = []
    for i in range(n):
        v = 0.75 * (a[i] if i < len(a) else 0) + (b[i - s] if 0 <= i - s < len(b) else 0)
        x = i / n
        out.append(v * min(1, i / 40) * (1 - x) ** 1.5)  # entrada sin clic y salida progresiva
    p = max(map(abs, out))
    return [round(v / p * 0.7 * 32767) for v in out]

SF = [round((s + 1) ** 2.75) for s in range(16)]
DQ = [[int(math.copysign(math.floor(abs(k * f) + 0.5), k)) for k in (0.75, -0.75, 2.5, -2.5, 4.5, -4.5, 7, -7)] for f in SF]

def qoa(m):
    h, w = [0] * 4, [0, 0, -(1 << 13), 1 << 14]
    sal, dec = bytearray(struct.pack("<I", len(m))), []
    m2 = m + [0] * (-len(m) % 20)
    for k in range(0, len(m2), 20):
        mejor = None
        for s in range(16):
            hh, ww, err, bits, d = h[:], w[:], 0, s, []
            for v in m2[k:k+20]:
                p = sum(x * y for x, y in zip(hh, ww)) >> 13
                q = min(range(8), key=lambda q: abs(v - p - DQ[s][q]))
                r = max(-32768, min(32767, p + DQ[s][q]))
                err += (v - r) ** 2
                if mejor and err >= mejor[0]:
                    break
                dl = DQ[s][q] >> 4
                ww = [y + (-dl if x < 0 else dl) for x, y in zip(hh, ww)]
                hh = hh[1:] + [r]
                bits = bits << 3 | q
                d.append(r)
            else:
                mejor = (err, bits, hh, ww, d)
        _, bits, h, w, d = mejor
        sal += struct.pack(">Q", bits)
        dec += d
    return bytes(sal), dec[:len(m)]

if __name__ == "__main__":
    origen, escucha = sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else None
    destino = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "src", "sonidos")
    for nombre, (a, b, sep, dur) in SONIDOS.items():
        a, b = (nota(origen, x) for x in (a, b))
        if nombre == "kalimba":  # su púa es áspera: atenuar agudos
            a, b = suavizar(suavizar(a)), suavizar(suavizar(b))
        m = montar(a, b, sep, dur)
        datos, dec = qoa(m)
        open(os.path.join(destino, nombre + ".qoa"), "wb").write(datos)
        ruido = sum((x - y) ** 2 for x, y in zip(m, dec))
        snr = 10 * math.log10(sum(x * x for x in m) / ruido)
        print(f"{nombre}: {frecuencia(a):.0f} + {frecuencia(b):.0f} Hz, {len(m)*2} -> {len(datos)} bytes, señal/ruido {snr:.1f} dB, "
              f"suma de control {sum((i + 1) * v for i, v in enumerate(dec)) & 0xffffffff}")
        if escucha:
            p = struct.pack(f"<{len(dec)}h", *dec)
            open(os.path.join(escucha, nombre + ".wav"), "wb").write(
                b"RIFF" + struct.pack("<I", 36 + len(p)) + b"WAVEfmt " + struct.pack("<IHHIIHH", 16, 1, 1, HZ, HZ * 2, 2, 16) + b"data" + struct.pack("<I", len(p)) + p)
