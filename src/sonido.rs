//! Sonido de captura. Las muestras vienen de VCSL (CC0), comprimidas con QOA
//! por herramientas/sonidos.py.

use std::cell::RefCell;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Media::Audio::*;

pub const NOMBRES: [&str; 4] = ["ninguno", "madera", "cristal", "kalimba"];
const HZ: u32 = 44100;

thread_local! {
    /// WAV en uso: Windows lo lee mientras suena, así que no se puede mover ni liberar.
    static WAV: RefCell<(String, u32, Vec<u8>)> = const { RefCell::new((String::new(), 0, Vec::new())) };
}

pub fn tocar(nombre: &str, volumen: u32) {
    let datos: &[u8] = match nombre {
        "madera" => include_bytes!("sonidos/madera.qoa"),
        "cristal" => include_bytes!("sonidos/cristal.qoa"),
        "kalimba" => include_bytes!("sonidos/kalimba.qoa"),
        _ => return,
    };
    if volumen == 0 {
        return;
    }
    WAV.with_borrow_mut(|w| {
        if w.0 != nombre || w.1 != volumen {
            parar();
            *w = (nombre.to_string(), volumen, wav(&descomprimir(datos), volumen));
        }
        unsafe { PlaySoundW(w.2.as_ptr() as _, null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    });
}

pub fn parar() {
    unsafe { PlaySoundW(null(), null_mut(), 0) };
}

fn wav(m: &[i16], volumen: u32) -> Vec<u8> {
    let n = m.len() as u32 * 2;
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
    // Curva cuadrática: el oído percibe el volumen de forma logarítmica
    let g = (volumen as f32 / 100.0).powi(2);
    for s in m {
        v.extend(((*s as f32 * g) as i16).to_le_bytes());
    }
    v
}

fn descomprimir(d: &[u8]) -> Vec<i16> {
    let n = u32::from_le_bytes(d[..4].try_into().unwrap()) as usize;
    let (mut h, mut w) = ([0i32; 4], [0i32, 0, -(1 << 13), 1 << 14]);
    let mut m = Vec::with_capacity(n + 20);
    for b in d[4..].chunks_exact(8) {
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
        let m = super::descomprimir(include_bytes!("sonidos/madera.qoa"));
        let s = m.iter().enumerate().fold(0i64, |s, (i, v)| s + (i as i64 + 1) * *v as i64);
        assert_eq!((m.len(), s as u32), (26460, 734463495));
    }
}
