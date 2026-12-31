//! Sonido de captura, sintetizado y comprimido con QOA por herramientas/sonidos.py.

use std::cell::RefCell;
use std::hash::{BuildHasher, Hasher};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Media::Audio::*;

pub const NOMBRES: [&str; 5] = ["ninguno", "piedra", "clic", "gota", "vidrio"];
const HZ: u32 = 44100;

thread_local! {
    /// WAV en uso: Windows lo lee mientras suena, así que no se puede liberar hasta pararlo.
    static WAV: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Nombre válido para lo escrito en config.txt; traduce los sonidos de la versión 0.2.
pub fn nombre(v: &str) -> Option<&'static str> {
    let v = match v {
        "madera" => "piedra",
        "cristal" => "vidrio",
        "kalimba" => "gota",
        _ => v,
    };
    NOMBRES.into_iter().find(|n| *n == v)
}

pub fn tocar(nombre: &str, volumen: u32) {
    let datos: &[u8] = match nombre {
        "piedra" => include_bytes!("sonidos/piedra.qoa"),
        "clic" => include_bytes!("sonidos/clic.qoa"),
        "gota" => include_bytes!("sonidos/gota.qoa"),
        "vidrio" => include_bytes!("sonidos/vidrio.qoa"),
        _ => return,
    };
    if volumen == 0 {
        return;
    }
    // Cada golpe es un poco distinto, como en un objeto real: tono ±1,5 % y hasta 1 dB menos
    let r = std::collections::hash_map::RandomState::new().build_hasher().finish();
    let azar = |x: u64| (x & 0xFFFF) as f32 / 65535.0;
    let paso = 0.985 + 0.03 * azar(r);
    // Curva cuadrática: el oído percibe el volumen de forma logarítmica
    let ganancia = (volumen as f32 / 100.0).powi(2) * (1.0 - 0.11 * azar(r >> 16));
    parar();
    WAV.with_borrow_mut(|w| {
        *w = wav(&descomprimir(datos), paso, ganancia);
        unsafe { PlaySoundW(w.as_ptr() as _, null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    });
}

pub fn parar() {
    unsafe { PlaySoundW(null(), null_mut(), 0) };
}

/// WAV estéreo de 16 bits, leyendo las muestras a velocidad `paso`.
fn wav(canales: &[Vec<i16>; 2], paso: f32, ganancia: f32) -> Vec<u8> {
    let cuadros = ((canales[0].len() - 1) as f32 / paso) as usize;
    let n = cuadros as u32 * 4;
    let mut v = Vec::with_capacity(44 + n as usize);
    v.extend(b"RIFF");
    v.extend((36 + n).to_le_bytes());
    v.extend(b"WAVEfmt ");
    v.extend(16u32.to_le_bytes());
    v.extend([1, 0, 2, 0]); // PCM, dos canales
    v.extend(HZ.to_le_bytes());
    v.extend((HZ * 4).to_le_bytes());
    v.extend([4, 0, 16, 0]);
    v.extend(b"data");
    v.extend(n.to_le_bytes());
    for i in 0..cuadros {
        let t = i as f32 * paso;
        let (k, f) = (t as usize, t.fract());
        for c in canales {
            let (a, b) = (c[k] as f32, c[(k + 1).min(c.len() - 1)] as f32);
            v.extend((((a + (b - a) * f) * ganancia) as i16).to_le_bytes());
        }
    }
    v
}

fn descomprimir(d: &[u8]) -> [Vec<i16>; 2] {
    let n = u32::from_le_bytes(d[..4].try_into().unwrap()) as usize;
    let (izq, der) = d[4..].split_at((d.len() - 4) / 2);
    [canal(izq, n), canal(der, n)]
}

fn canal(d: &[u8], n: usize) -> Vec<i16> {
    let (mut h, mut w) = ([0i32; 4], [0i32, 0, -(1 << 13), 1 << 14]);
    let mut m = Vec::with_capacity(n + 20);
    for b in d.chunks_exact(8) {
        let b = u64::from_be_bytes(b.try_into().unwrap());
        let sf = ((b >> 60) as f64 + 1.0).powf(2.75).round();
        for i in 0..20 {
            let q = (b >> (57 - 3 * i) & 7) as usize;
            let r = ([0.75, 2.5, 4.5, 7.0][q / 2] * sf + 0.5).floor() as i32;
            let r = if q % 2 == 0 { r } else { -r };
            let p = (0..4).map(|k| h[k] as i64 * w[k] as i64).sum::<i64>() >> 13;
            let s = (p + r as i64).clamp(-32768, 32767) as i32;
            for k in 0..4 {
                w[k] += if h[k] < 0 { -(r >> 4) } else { r >> 4 };
            }
            h = [h[1], h[2], h[3], s];
            m.push(s as i16);
        }
    }
    m.truncate(n);
    m
}

#[cfg(test)]
mod tests {
    #[test]
    fn descomprime_igual_que_el_generador() {
        // Suma de control que imprime herramientas/sonidos.py
        let [a, b] = super::descomprimir(include_bytes!("sonidos/piedra.qoa"));
        let junto = a.iter().zip(&b).flat_map(|(a, b)| [*a, *b]);
        let s = junto.enumerate().fold(0i64, |s, (i, v)| s + (i as i64 + 1) * v as i64);
        assert_eq!((a.len(), b.len(), s as u32), (20286, 20286, 4085085966));
    }

    #[test]
    fn wav_bien_formado() {
        let c = super::descomprimir(include_bytes!("sonidos/vidrio.qoa"));
        for paso in [0.985, 1.0, 1.015] {
            let w = super::wav(&c, paso, 1.0);
            let n = u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize;
            assert_eq!((w.len(), n % 4), (44 + n, 0));
        }
    }

    #[test]
    fn nombres_antiguos() {
        assert_eq!(super::nombre("madera"), Some("piedra"));
        assert_eq!(super::nombre("gota"), Some("gota"));
        assert_eq!(super::nombre("otro"), None);
    }
}
