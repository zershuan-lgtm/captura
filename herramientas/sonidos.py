"""Sintetiza los sonidos de captura: src/sonidos/*.qoa. No usa muestras ni librerías.

Uso: python herramientas/sonidos.py [carpeta para .wav de escucha]

Criterios (de las charlas de Apple "Designing Sound" y "Designing Audio-Haptic Experiences"):
- Causalidad: el golpe suena en el instante del gesto, como un objeto físico, no una melodía.
- Un solo gesto corto y claro, con materiales reales: piedra, mecanismo, agua, vidrio.
- Sin graves que un altavoz pequeño no reproduce ni agudos que cansen al repetirse.
- La calma la pone una sala pequeña muy tenue detrás, no un ataque blando.

Cada objeto es un conjunto de resonancias (frecuencia, duración, nivel) golpeado por un
pulso: cuanto más corto el contacto, más duro y brillante. Archivo: muestras por canal
(u32 LE) + bloques QOA de 8 bytes del canal izquierdo y luego del derecho.
"""
import math, os, random, struct, sys

HZ = 44100

def golpe(s, t, modos, contacto_ms, nivel=1.0, afinar=1.0):
    """Suma a `s` un objeto golpeado en el segundo t. Modos: (Hz, ms hasta -60 dB, nivel)."""
    n, ini = max(2, int(contacto_ms / 1000 * HZ)), int(t * HZ)
    pulso = [math.sin(math.pi * (i + .5) / n) ** 2 for i in range(n)]
    area = sum(pulso)
    for f, ms, g in modos:
        w = 2 * math.pi * f * afinar / HZ
        r = 10 ** (-3 / (ms / 1000 * HZ))
        a, b, y1, y2, k = 2 * r * math.cos(w), -r * r, 0.0, 0.0, g * nivel * math.sin(w) / area
        for i in range(len(s) - ini):
            y = (pulso[i] * k if i < n else 0) + a * y1 + b * y2
            y1, y2 = y, y1
            s[ini + i] += y

def burbuja(s, t, f0, f1, subida_ms, caida_ms, nivel):
    """Una gota: el tono sube al cerrarse la burbuja de aire."""
    fase, ini = 0.0, int(t * HZ)
    for i in range(len(s) - ini):
        x = i / HZ * 1000
        fase += 2 * math.pi * (f1 - (f1 - f0) * math.exp(-x / subida_ms)) / HZ
        s[ini + i] += nivel * math.sin(fase) * math.exp(-x / caida_ms) * min(1, x / 1.5)

def roce(s, t, ms, nivel):
    """Aire muy tenue entre dos piezas que se mueven."""
    rnd, a, b, n, ini = random.Random(7), 0.0, 0.0, int(ms / 1000 * HZ), int(t * HZ)
    for i in range(n):
        x = rnd.uniform(-1, 1)
        a += 0.42 * (x - a)   # pasabajos ~4 kHz
        b += 0.18 * (a - b)   # y quitar lo de abajo de ~1,4 kHz
        s[ini + i] += nivel * (a - b) * math.sin(math.pi * i / n) ** 2

def sala(s, nivel, cola, semilla):
    """Reverberación corta y oscura (Schroeder). Cada canal usa retardos distintos."""
    out = [0.0] * len(s)
    for d in (557, 641, 743, 839):
        d += semilla
        buf, lp = [0.0] * d, 0.0
        g = 10 ** (-3 * d / HZ / cola)
        for i, x in enumerate(s):
            y = buf[i % d]
            lp += 0.35 * (y - lp)
            buf[i % d] = x + lp * g
            out[i] += y / 4
    for d in (113, 41):
        buf = [0.0] * d
        for i, x in enumerate(out):
            y = buf[i % d]
            buf[i % d] = x + 0.6 * y
            out[i] = y - 0.6 * buf[i % d]
    return [a + nivel * b for a, b in zip(s, out)]

# ---------- Los sonidos ----------

def piedra(s, lado):
    """Un canto rodado que se posa: contacto firme y un rebote mínimo."""
    modos = [(236, 95, .55), (742, 105, 1), (1588, 62, .8), (2476, 40, .75), (3910, 24, .5)]
    golpe(s, 0, modos, 0.5)
    golpe(s, .068, modos[1:], 0.45, .17, 1.035)

def clic(s, lado):
    """Obturador en miniatura: una pieza ligera y, enseguida, otra con cuerpo."""
    golpe(s, 0, [(1340, 26, .8), (2870, 18, .75), (4650, 11, .4)], 0.35, .6)
    roce(s, .004, 44, .05)
    golpe(s, .046, [(318, 72, .8), (835, 48, 1), (1920, 28, .8), (3300, 16, .7)], 0.55)

def gota(s, lado):
    """Una gota redonda y otra pequeña que le responde."""
    golpe(s, 0, [(2300, 14, .6), (3600, 9, .4)], 0.4)
    burbuja(s, 0, 430, 1010, 26, 27, 1)
    burbuja(s, .092, 900, 1580, 14, 15, .2)

def vidrio(s, lado):
    """Una uña sobre una copa fina. Los canales vibran casi igual: da anchura."""
    d = 1 + lado * .0011
    golpe(s, 0, [(392, 70, .5), (1175 * d, 360, .8), (2726 * d, 190, .5), (4990 * d, 70, .35)], 0.6)

SONIDOS = {  # función, duración (s), nivel de sala, cola de sala (s)
    "piedra": (piedra, .46, .55, .42),
    "clic": (clic, .40, .40, .34),
    "gota": (gota, .52, .50, .45),
    "vidrio": (vidrio, .62, .40, .50),
}

def fuerza(canales):
    """Potencia de los 40 ms más fuertes, para que todos suenen igual de alto."""
    n = int(.04 * HZ)
    p = [sum(c[i] ** 2 for c in canales) / len(canales) for i in range(len(canales[0]))]
    a = m = sum(p[:n])
    for i in range(n, len(p)):
        a += p[i] - p[i - n]
        m = max(m, a)
    return math.sqrt(m / n)

def crear(f, dur, nivel, cola):
    can = []
    for lado in (-1, 1):
        s = [0.0] * int(dur * HZ)
        f(s, lado)
        s = sala(s, nivel, cola, 0 if lado < 0 else 23)
        x1 = y1 = 0.0  # pasaaltos ~150 Hz: lo que no reproduce un altavoz pequeño
        for i, x in enumerate(s):
            y1 = .979 * (y1 + x - x1)
            x1 = x
            s[i] = y1 * min(1, (len(s) - i) / (.35 * len(s)))
        can.append(s)
    k = min(.16 / fuerza(can), .85 / max(abs(v) for c in can for v in c))
    return [[round(v * k * 32767) for v in c] for c in can]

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
    escucha = sys.argv[1] if len(sys.argv) > 1 else None
    destino = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "src", "sonidos")
    for nombre, receta in SONIDOS.items():
        can = crear(*receta)
        partes = [qoa(c) for c in can]
        datos = struct.pack("<I", len(can[0])) + b"".join(p[0][4:] for p in partes)
        with open(os.path.join(destino, nombre + ".qoa"), "wb") as f:
            f.write(datos)
        dec = [p[1] for p in partes]
        ruido = sum((x - y) ** 2 for c, d in zip(can, dec) for x, y in zip(c, d))
        snr = 10 * math.log10(sum(x * x for c in can for x in c) / ruido)
        junto = [v for par in zip(*dec) for v in par]
        print(f"{nombre}: {len(datos)} bytes, señal/ruido {snr:.1f} dB, "
              f"suma de control {sum((i + 1) * v for i, v in enumerate(junto)) & 0xffffffff}")
        if escucha:
            p = struct.pack(f"<{len(junto)}h", *junto)
            with open(os.path.join(escucha, nombre + ".wav"), "wb") as f:
                f.write(b"RIFF" + struct.pack("<I", 36 + len(p)) + b"WAVEfmt " + struct.pack(
                    "<IHHIIHH", 16, 1, 2, HZ, HZ * 4, 4, 16) + b"data" + struct.pack("<I", len(p)) + p)
