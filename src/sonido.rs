//! Sonido de captura: grabaciones reales montadas por herramientas/sonidos.py.

use std::cell::{Cell, RefCell};
use std::hash::{BuildHasher, Hasher};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Media::Audio::*;

pub const NOMBRES: [&str; 7] = ["ninguno", "obturador", "clic", "madera", "piedra", "gota", "vidrio"];

macro_rules! tomas {
    ($($f:literal)*) => { &[$(include_bytes!(concat!("sonidos/", $f, ".snd"))),*] };
}

/// Varias tomas de cada objeto: un sonido real nunca se repite exactamente igual.
fn tomas(nombre: &str) -> &'static [&'static [u8]] {
    match nombre {
        "obturador" => tomas!("obturador1" "obturador2"),
        "clic" => tomas!("clic1" "clic2" "clic3"),
        "madera" => tomas!("madera1" "madera2" "madera3"),
        "piedra" => tomas!("piedra1" "piedra2" "piedra3"),
        "gota" => tomas!("gota1" "gota2" "gota3"),
        "vidrio" => tomas!("vidrio1" "vidrio2" "vidrio3"),
        _ => &[],
    }
}

const HZ: u32 = 44100;

thread_local! {
    /// WAV en uso: Windows lo lee mientras suena, así que no se puede liberar hasta pararlo.
    static WAV: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static ULTIMA: Cell<usize> = const { Cell::new(0) };
}

/// Nombre válido para lo escrito en config.txt; traduce los sonidos de la versión 0.2.
pub fn nombre(v: &str) -> Option<&'static str> {
    let v = match v {
        "cristal" => "vidrio",
        "kalimba" => "gota",
        _ => v,
    };
    NOMBRES.into_iter().find(|n| *n == v)
}

pub fn tocar(nombre: &str, volumen: u32) {
    let tomas = tomas(nombre);
    if tomas.is_empty() || volumen == 0 {
        return;
    }
    let r = std::collections::hash_map::RandomState::new().build_hasher().finish();
    let azar = |x: u64| (x & 0xFFFF) as f32 / 65535.0;
    // Otra toma que la última vez, y además ±0,8 % de tono y hasta 1 dB menos
    let i = (ULTIMA.get() + 1 + (r >> 32) as usize % (tomas.len() - 1)) % tomas.len();
    ULTIMA.set(i);
    let paso = 0.992 + 0.016 * azar(r);
    // Curva cuadrática: el oído percibe el volumen de forma logarítmica
    let ganancia = (volumen as f32 / 100.0).powi(2) * (1.0 - 0.11 * azar(r >> 16));
    parar();
    WAV.with_borrow_mut(|w| {
        *w = wav(&descomprimir(tomas[i]), paso, ganancia);
        unsafe { PlaySoundW(w.as_ptr() as _, null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    });
}

pub fn parar() {
    unsafe { PlaySoundW(null(), null_mut(), 0) };
}

/// WAV mono de 16 bits, leyendo las muestras a velocidad `paso`.
fn wav(m: &[i16], paso: f32, ganancia: f32) -> Vec<u8> {
    let cuadros = ((m.len() - 1) as f32 / paso) as usize;
    let n = cuadros as u32 * 2;
    let mut v = Vec::with_capacity(44 + n as usize);
    v.extend(b"RIFF");
    v.extend((36 + n).to_le_bytes());
    v.extend(b"WAVEfmt ");
    v.extend(16u32.to_le_bytes());
    v.extend([1, 0, 1, 0]); // PCM, un canal
    v.extend(HZ.to_le_bytes());
    v.extend((HZ * 2).to_le_bytes());
    v.extend([2, 0, 16, 0]);
    v.extend(b"data");
    v.extend(n.to_le_bytes());
    for i in 0..cuadros {
        let t = i as f32 * paso;
        let (k, f) = (t as usize, t.fract());
        let (a, b) = (m[k] as f32, m[(k + 1).min(m.len() - 1)] as f32);
        v.extend((((a + (b - a) * f) * ganancia) as i16).to_le_bytes());
    }
    v
}

/// Sin pérdida: cada muestra es la predicción de las dos anteriores más un error en código Rice.
fn descomprimir(d: &[u8]) -> Vec<i16> {
    let n = u32::from_le_bytes(d[..4].try_into().unwrap()) as usize;
    let mut pos = 32;
    let mut bit = || {
        let b = d[pos / 8] >> (7 - pos % 8) & 1;
        pos += 1;
        b as i32
    };
    let (mut m, mut a, mut b, mut r) = (Vec::with_capacity(n), 0i32, 0i32, 0);
    for i in 0..n {
        if i % 64 == 0 {
            r = (0..5).fold(0, |x, _| x << 1 | bit());
        }
        let mut alto = 0;
        while bit() == 1 {
            alto += 1;
        }
        let e = (0..r).fold(alto, |x, _| x << 1 | bit());
        let e = if e & 1 == 0 { e >> 1 } else { -((e + 1) >> 1) };
        (a, b) = (2 * a - b + e, a);
        m.push(a as i16);
    }
    m
}

#[cfg(test)]
mod tests {
    #[test]
    fn descomprime_igual_que_el_generador() {
        // Suma de control que imprime herramientas/sonidos.py
        let m = super::descomprimir(super::tomas("obturador")[0]);
        let s = m.iter().enumerate().fold(0i64, |s, (i, v)| s + (i as i64 + 1) * *v as i64);
        assert_eq!((m.len(), s as u32), (16286, 1594772));
    }

    #[test]
    fn todas_las_tomas_suenan() {
        for n in &super::NOMBRES[1..] {
            assert!(super::tomas(n).len() > 1, "{n}");
            for t in super::tomas(n) {
                let m = super::descomprimir(t);
                assert!(m.iter().any(|v| v.abs() > 8000), "{n}");
                for paso in [0.992, 1.0, 1.008] {
                    let w = super::wav(&m, paso, 1.0);
                    assert_eq!(w.len(), 44 + u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize);
                }
            }
        }
    }

    #[test]
    fn nombres_antiguos() {
        assert_eq!(super::nombre("cristal"), Some("vidrio"));
        assert_eq!(super::nombre("gota"), Some("gota"));
        assert_eq!(super::nombre("otro"), None);
    }
}
