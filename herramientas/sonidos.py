"""Monta los sonidos de captura a partir de grabaciones reales: src/sonidos/*.snd.

Uso: python herramientas/sonidos.py [carpeta para .wav de escucha]
Necesita: pip install pedalboard numpy

Las grabaciones son de Joseph Sardin y colaboradores, https://bigsoundbank.com, en CC0
(dominio público). Se descargan a una carpeta temporal.

Criterios:
- Nada sintetizado: cada sonido es un objeto que alguien tocó delante de un micrófono.
- Varias tomas de cada uno, que la app alterna. Lo que delata a un sonido artificial es
  oírlo idéntico dos veces.
- Edición mínima: recortar, quitar retumbe, suavizar los agudos que cansan al repetirse
  y un poco de sala. Las irregularidades de la grabación se quedan.

Archivo: número de muestras (u32 LE) y bloques de 64 en código Rice, sin pérdida. Un formato con
pérdida como QOA ensucia justo el ataque, que es lo que hace creíble un golpe.
"""
import math, os, struct, sys, tempfile, urllib.request
from concurrent.futures import ProcessPoolExecutor
import numpy as np
from pedalboard import Pedalboard, HighpassFilter, HighShelfFilter, Reverb
from pedalboard.io import AudioFile

HZ, BLOQUE = 44100, 64
WAV = "https://bigsoundbank.com/UPLOAD/bwf-en/%s.wav"

# nombre: (tomas [(grabación, segundo donde buscar el golpe)], duración, recorte de agudos en dB, sala)
SONIDOS = {
    "obturador": ([("2821", .05), ("2822", .045)], .42, -4, .05),   # Kodak Instamatic 133-X
    "clic": ([("0540", .19), ("0540", 1.68), ("0540", 4.62)], .26, -3, .07),  # interruptor de pared antiguo
    "madera": ([("1588", .01), ("1589", .015), ("1589", .335)], .30, -4, .05),  # mazo de madera
    "piedra": ([("1022", .19), ("1022", 1.70), ("1022", 6.215)], .30, -4, .06),  # piedra que cae
    "gota": ([("1387", 2.135), ("1384", 1.575), ("1387", 4.165)], .42, -5, .05),  # gotas en agua
    "vidrio": ([("1204", .18), ("1204", 12.64), ("1204", 21.70)], .40, 0, .06),  # vaso que se posa en la mesa
}

def grabacion(n):
    f = os.path.join(tempfile.gettempdir(), "captura-grabacion-%s.wav" % n)
    if not os.path.exists(f):
        with urllib.request.urlopen(urllib.request.Request(WAV % n, headers={"User-Agent": "Mozilla/5.0"})) as r:
            datos = r.read()
        with open(f, "wb") as a:
            a.write(datos)
    with AudioFile(f).resampled_to(HZ) as a:
        return a.read(a.frames).mean(0)

def fuerza(x):
    """Potencia de los 40 ms más fuertes, para que todos suenen igual de alto."""
    p = np.convolve(x ** 2, np.ones(int(.04 * HZ)) / int(.04 * HZ), "valid")
    return math.sqrt(p.max())

def toma(n, desde, dur, agudos, sala):
    x = grabacion(n)[int(desde * HZ):][:int(.12 * HZ + dur * HZ)]
    # El golpe suena en cuanto se suelta el ratón: empezar 1,5 ms antes de que asome
    ini = max(0, int(np.argmax(np.abs(x[:int(.12 * HZ)]) > .12 * np.abs(x[:int(.12 * HZ)]).max())) - int(.0015 * HZ))
    x = x[ini:ini + int(dur * HZ)]
    x = Pedalboard([
        HighpassFilter(110), HighShelfFilter(5500, agudos),
        Reverb(room_size=.12, damping=.75, wet_level=sala, dry_level=1 - sala, width=0),
    ])(np.vstack([x, x]).astype(np.float32), HZ).mean(0)
    entra, sale = int(.0007 * HZ), int(.45 * len(x))
    x[:entra] *= np.linspace(0, 1, entra)
    x[-sale:] *= np.cos(np.linspace(0, math.pi / 2, sale)) ** 2
    # Igualar el volumen; a un pico suelto se le bajan 5 dB como mucho, con la ganancia suavizada
    x *= min(.13 / fuerza(x), .89 * 10 ** (5 / 20) / np.abs(x).max())
    n = int(.0015 * HZ)
    g = np.minimum(1, .89 / np.maximum(np.abs(np.pad(x, 2 * n)), 1e-9))
    g = np.lib.stride_tricks.sliding_window_view(g, 2 * n + 1).min(1)
    h = np.hanning(2 * n + 3)[1:-1]
    x *= np.convolve(g, h / h.sum(), "valid")
    return [round(float(v) * 32767) for v in x]

def comprimir(m):
    """Sin pérdida: cada muestra se predice con las dos anteriores y el error va en código Rice."""
    bits, a, b = [], 0, 0
    for k in range(0, len(m), BLOQUE):
        e = []
        for v in m[k:k + BLOQUE]:
            d = v - (2 * a - b)
            a, b = v, a
            e.append(d << 1 if d >= 0 else (-d << 1) - 1)  # signo en el bit bajo
        coste = lambda r: sum((x >> r) + 1 + r for x in e)
        r = min(range(18), key=coste)
        bits.append(f"{r:05b}")
        bits += ["1" * (x >> r) + "0" + (f"{x & (1 << r) - 1:0{r}b}" if r else "") for x in e]
    t = "".join(bits)
    t += "0" * (-len(t) % 8)
    return struct.pack("<I", len(m)) + int(t, 2).to_bytes(len(t) // 8, "big")

def montar(tarea):
    nombre, args = tarea
    m = toma(*args)
    return nombre, comprimir(m), np.array(m)

if __name__ == "__main__":
    escucha = sys.argv[1] if len(sys.argv) > 1 else None
    destino = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "src", "sonidos")
    tareas = [(f"{k}{i + 1}", (*t, *r)) for k, (tomas, *r) in SONIDOS.items() for i, t in enumerate(tomas)]
    for n in {t[1][0] for t in tareas}:
        grabacion(n)
    with ProcessPoolExecutor() as ex:
        for nombre, datos, m in ex.map(montar, tareas):
            with open(os.path.join(destino, nombre + ".snd"), "wb") as f:
                f.write(datos)
            print(f"{nombre}: {len(datos)} bytes de {2 * len(m)}, pico {np.abs(m).max() / 32768:.2f}, fuerza {fuerza(m / 32768):.3f}, "
                  f"suma de control {sum((i + 1) * int(v) for i, v in enumerate(m)) & 0xffffffff}")
            if escucha:
                with AudioFile(os.path.join(escucha, nombre + ".wav"), "w", HZ, 1, bit_depth=16) as a:
                    a.write((m / 32768).astype(np.float32))
