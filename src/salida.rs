//! Qué se hace con la imagen: portapapeles y archivos.

use crate::aviso::Aviso;
use crate::textos::{self, causa};
use crate::{M_AJUSTES, M_DESCARGAS, M_GUARDAR};
use crate::config::{contador, expandir_patron, Config};
use crate::pantalla::Imagen;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::BITMAPINFOHEADER;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

const CF_DIB: u32 = 8;

/// Nombres ya elegidos por capturas que aún se están comprimiendo.
static RESERVADOS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Copia como DIB de 24 bits, que es lo que entienden todos los programas.
pub fn copiar(img: &Imagen, ventana: HWND) -> Result<(), String> {
    let cab = size_of::<BITMAPINFOHEADER>();
    let (w, h) = (img.w as usize, img.h as usize);
    let fila = (w * 3 + 3) & !3;
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, cab + fila * h);
        if mem.is_null() {
            return Err(textos::C_MEMORIA.t().into());
        }
        let p = GlobalLock(mem) as *mut u8;
        let mut bi: BITMAPINFOHEADER = std::mem::zeroed();
        bi.biSize = cab as u32;
        bi.biWidth = img.w;
        bi.biHeight = img.h;
        bi.biPlanes = 1;
        bi.biBitCount = 24;
        bi.biSizeImage = (fila * h) as u32;
        std::ptr::write_unaligned(p as *mut BITMAPINFOHEADER, bi);
        let destino = std::slice::from_raw_parts_mut(p.add(cab), fila * h);
        // Las filas de un DIB van de abajo arriba
        let filas = h.div_ceil(4); // por hilo
        std::thread::scope(|s| {
            for (d, o) in destino.rchunks_mut(fila * filas).zip(img.bgrx.chunks(w * 4 * filas)) {
                s.spawn(move || {
                    for (d, o) in d.chunks_exact_mut(fila).rev().zip(o.chunks_exact(w * 4)) {
                        for (d, o) in d.chunks_exact_mut(3).zip(o.chunks_exact(4)) {
                            d.copy_from_slice(&o[..3]);
                        }
                    }
                });
            }
        });
        GlobalUnlock(mem);
        // Otro programa puede tenerlo abierto un instante
        for _ in 0..20 {
            if OpenClipboard(ventana) != 0 {
                EmptyClipboard();
                let ok = !SetClipboardData(CF_DIB, mem).is_null();
                CloseClipboard();
                if ok {
                    return Ok(()); // la memoria pasa a ser de Windows
                }
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        GlobalFree(mem);
    }
    Err(textos::C_PORTAPAPELES.t().into())
}

/// Guarda en cada formato activado. Un formato que falla no impide el otro.
/// Un aviso con la orden M_GUARDAR significa que no quedó ningún archivo.
pub fn guardar(img: &Imagen, cfg: &Config, programa: &str) -> Result<(), Aviso> {
    let nada = |causa: String| Aviso::nuevo(textos::E_GUARDAR.t(), causa, textos::ELEGIR_CARPETA, M_GUARDAR);
    let carpeta = Path::new(&cfg.carpeta).join(expandir_patron(&cfg.subcarpeta, programa));
    std::fs::create_dir_all(&carpeta).map_err(|e| nada(causa(&e)))?;
    let base = nombre_libre(&carpeta, &expandir_patron(&cfg.nombre, programa));
    let en = |x: &str, datos: Result<Vec<u8>, String>| {
        datos.and_then(|d| escribir(&PathBuf::from(format!("{}.{x}", base.display())), &d))
    };
    let r_jxl = cfg.jxl.then(|| en("jxl", jxl(img, cfg)));
    // Si falla un formato y no hay otro, se usa el otro: mejor eso que perder la captura
    let r_webp = (cfg.webp || matches!(r_jxl, Some(Err(_)))).then(|| en("webp", webp(img, cfg)));
    let r_jxl = r_jxl.or_else(|| matches!(r_webp, Some(Err(_))).then(|| en("jxl", jxl(img, cfg))));
    RESERVADOS.lock().unwrap().retain(|r| *r != base);

    let a_medias = |fallo: &str, bueno: &str, causa: String| {
        let falta = causa == textos::C_CJXL_FALTA.t();
        let (boton, orden) = if falta { (textos::ABRIR_DESCARGAS, M_DESCARGAS) } else { (textos::CAMBIAR_FORMATO, M_AJUSTES) };
        Aviso::nuevo(textos::E_FORMATO.con(fallo), format!("{} {causa}", textos::C_OTRO_FORMATO.con(bueno)), boton, orden)
    };
    match (r_webp, r_jxl) {
        (Some(Err(e)), Some(Ok(()))) => Err(a_medias("WebP", "JPEG XL", e)),
        (Some(Ok(())), Some(Err(e))) => Err(a_medias("JPEG XL", "WebP", e)),
        // Si solo se pidió JPEG XL, su causa es la que importa
        (Some(Err(w)), Some(Err(j))) => Err(nada(if cfg.webp { w } else { j })),
        _ => Ok(()),
    }
}

/// Elige un nombre que no exista y lo reserva hasta que la captura esté guardada.
fn nombre_libre(carpeta: &Path, nombre: &str) -> PathBuf {
    let mut reservados = RESERVADOS.lock().unwrap();
    let partes = contador(nombre);
    let mut n = partes.map_or(1, |(antes, ..)| ultimo(carpeta, antes) + 1);
    loop {
        let base = carpeta.join(match partes {
            Some((antes, cifras, despues)) => format!("{antes}{n:0cifras$}{despues}"),
            None if n == 1 => nombre.to_string(),
            None => format!("{nombre} ({n})"),
        });
        let existe = |x| Path::new(&format!("{}.{x}", base.display())).exists();
        if !reservados.contains(&base) && !existe("webp") && !existe("jxl") {
            reservados.push(base.clone());
            return base;
        }
        n += 1;
    }
}

/// El número más alto que sigue a `antes` en los archivos de la carpeta.
fn ultimo(carpeta: &Path, antes: &str) -> u64 {
    let numero = |e: std::io::Result<std::fs::DirEntry>| {
        let nombre = e.ok()?.file_name().into_string().ok()?;
        let resto = nombre.strip_prefix(antes)?;
        let fin = resto.find(|c: char| !c.is_ascii_digit()).unwrap_or(resto.len());
        // Más de 9 cifras no es un contador: será una fecha o un identificador
        resto[..fin].parse().ok().filter(|_| fin <= 9)
    };
    std::fs::read_dir(carpeta).map_or(0, |d| d.filter_map(numero).max().unwrap_or(0))
}

fn escribir(ruta: &Path, datos: &[u8]) -> Result<(), String> {
    // create_new: nunca pisa un archivo existente
    let r = std::fs::File::create_new(ruta).and_then(|mut f| {
        f.write_all(datos).inspect_err(|_| {
            // Disco lleno, por ejemplo: no dejar una imagen a medias
            drop(f);
            let _ = std::fs::remove_file(ruta);
        })
    });
    r.map_err(|e| causa(&e))
}

pub fn webp(img: &Imagen, cfg: &Config) -> Result<Vec<u8>, String> {
    use libwebp_sys::*;
    unsafe {
        let mut c: WebPConfig = std::mem::zeroed();
        let mut pic: WebPPicture = std::mem::zeroed();
        if !WebPInitConfig(&mut c) || !WebPPictureInit(&mut pic) {
            return Err(textos::C_WEBP.con(0));
        }
        c.quality = cfg.webp_calidad;
        c.method = cfg.webp_esfuerzo;
        c.thread_level = 1;
        pic.width = img.w;
        pic.height = img.h;
        let mut salida: WebPMemoryWriter = std::mem::zeroed();
        WebPMemoryWriterInit(&mut salida);
        pic.writer = Some(WebPMemoryWrite);
        pic.custom_ptr = &mut salida as *mut _ as _;
        let ok = WebPPictureImportBGRX(&mut pic, img.bgrx.as_ptr(), img.w * 4) != 0 && WebPEncode(&c, &mut pic) != 0;
        let r = if ok {
            Ok(std::slice::from_raw_parts(salida.mem, salida.size).to_vec())
        } else {
            Err(if img.w > 16383 || img.h > 16383 {
                textos::C_WEBP_TAMANO.t().into()
            } else {
                textos::C_WEBP.con(pic.error_code as i32)
            })
        };
        WebPPictureFree(&mut pic);
        WebPMemoryWriterClear(&mut salida);
        r
    }
}

/// Usa el cjxl.exe oficial, que debe estar junto a captura.exe.
/// Al ser un proceso aparte, no ocupa nada mientras no se usa.
pub fn jxl(img: &Imagen, cfg: &Config) -> Result<Vec<u8>, String> {
    let exe = std::env::current_exe().unwrap_or_default().with_file_name("cjxl.exe");
    let mut hijo = Command::new(&exe)
        .args(["-", "-", "--quiet"])
        .args(["-q", &cfg.jxl_calidad.to_string(), "-e", &cfg.jxl_esfuerzo.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => textos::C_CJXL_FALTA.t().into(),
            _ => causa(&e),
        })?;
    let mut ppm = format!("P6\n{} {}\n255\n", img.w, img.h).into_bytes();
    ppm.reserve(img.bgrx.len() / 4 * 3);
    for p in img.bgrx.chunks_exact(4) {
        ppm.extend_from_slice(&[p[2], p[1], p[0]]);
    }
    // cjxl lee toda la entrada antes de escribir, así que no hay bloqueo mutuo
    let enviado = hijo.stdin.take().unwrap().write_all(&ppm);
    let r = hijo.wait_with_output().map_err(|e| causa(&e))?;
    if enviado.is_err() || !r.status.success() || r.stdout.is_empty() {
        return Err(textos::C_CJXL.t().into());
    }
    Ok(r.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombres_sin_repetir() {
        let d = std::env::temp_dir().join(format!("captura-prueba-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let libre = |p: &str| nombre_libre(&d, p).file_name().unwrap().to_str().unwrap().to_string();
        // Sin archivos todavía: solo cuentan las reservas
        assert_eq!([libre("a %i{3}"), libre("a %i{3}")], ["a 001", "a 002"]);
        assert_eq!([libre("f 10.20.30"), libre("f 10.20.30")], ["f 10.20.30", "f 10.20.30 (2)"]);
        // Sigue al último, sin rellenar huecos, y pasa de 999
        for n in ["b 007.webp", "b 999.jxl", "b 20261230101010.webp", "b x.webp"] {
            std::fs::write(d.join(n), "").unwrap();
        }
        assert_eq!(libre("b %i{3}"), "b 1000");
        assert_eq!(libre("c %i{3}"), "c 001");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
