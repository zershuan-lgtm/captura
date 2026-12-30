//! Qué se hace con la imagen: portapapeles y archivos.

use crate::config::{expandir_patron, Config};
use crate::pantalla::Imagen;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::BITMAPINFOHEADER;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

const CF_DIB: u32 = 8;

/// Copia como DIB de 24 bits, que es lo que entienden todos los programas.
pub fn copiar(img: &Imagen, ventana: HWND) -> Result<(), String> {
    let cab = size_of::<BITMAPINFOHEADER>();
    let (w, h) = (img.w as usize, img.h as usize);
    let fila = (w * 3 + 3) & !3;
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, cab + fila * h);
        if mem.is_null() {
            return Err("Sin memoria para el portapapeles".into());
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
        std::ptr::write_bytes(p.add(cab), 0, fila * h);
        let destino = std::slice::from_raw_parts_mut(p.add(cab), fila * h);
        // Las filas de un DIB van de abajo arriba
        for (d, o) in destino.chunks_exact_mut(fila).rev().zip(img.bgrx.chunks_exact(w * 4)) {
            for (d, o) in d.chunks_exact_mut(3).zip(o.chunks_exact(4)) {
                d.copy_from_slice(&o[..3]);
            }
        }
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
    Err("No se pudo copiar al portapapeles".into())
}

/// Guarda en cada formato activado. Un formato que falla no impide el otro.
pub fn guardar(img: &Imagen, cfg: &Config) -> Result<(), String> {
    let carpeta = Path::new(&cfg.carpeta).join(expandir_patron(&cfg.subcarpeta));
    std::fs::create_dir_all(&carpeta).map_err(|e| format!("{}: {e}", carpeta.display()))?;
    let base = nombre_libre(&carpeta, &cfg.nombre);
    let con_ext = |x: &str| PathBuf::from(format!("{}.{x}", base.display()));
    let mut errores = Vec::new();
    if cfg.webp {
        if let Err(e) = webp(img, cfg).and_then(|d| escribir(&con_ext("webp"), &d)) {
            errores.push(e);
        }
    }
    if cfg.jxl {
        if let Err(e) = jxl(img, cfg).and_then(|d| escribir(&con_ext("jxl"), &d)) {
            errores.push(e);
        }
    }
    if errores.is_empty() { Ok(()) } else { Err(errores.join("\n")) }
}

fn nombre_libre(carpeta: &Path, patron: &str) -> PathBuf {
    let nombre = expandir_patron(patron);
    let mut n = 1;
    let mut base = carpeta.join(&nombre);
    while ["webp", "jxl"].iter().any(|x| Path::new(&format!("{}.{x}", base.display())).exists()) {
        n += 1;
        base = carpeta.join(format!("{nombre} ({n})"));
    }
    base
}

fn escribir(ruta: &Path, datos: &[u8]) -> Result<(), String> {
    // create_new: nunca pisa un archivo existente
    std::fs::File::create_new(ruta)
        .and_then(|mut f| f.write_all(datos))
        .map_err(|e| format!("{}: {e}", ruta.display()))
}

pub fn webp(img: &Imagen, cfg: &Config) -> Result<Vec<u8>, String> {
    use libwebp_sys::*;
    unsafe {
        let mut c: WebPConfig = std::mem::zeroed();
        let mut pic: WebPPicture = std::mem::zeroed();
        if !WebPInitConfig(&mut c) || !WebPPictureInit(&mut pic) {
            return Err("WebP: versión incompatible".into());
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
            Err(format!("WebP: error {:?} ({}x{}, máximo 16383 por lado)", pic.error_code, img.w, img.h))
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
        .map_err(|e| format!("{}: {e}", exe.display()))?;
    let mut ppm = format!("P6\n{} {}\n255\n", img.w, img.h).into_bytes();
    ppm.reserve(img.bgrx.len() / 4 * 3);
    for p in img.bgrx.chunks_exact(4) {
        ppm.extend_from_slice(&[p[2], p[1], p[0]]);
    }
    // cjxl lee toda la entrada antes de escribir, así que no hay bloqueo mutuo
    let enviado = hijo.stdin.take().unwrap().write_all(&ppm);
    let r = hijo.wait_with_output().map_err(|e| format!("cjxl: {e}"))?;
    if enviado.is_err() || !r.status.success() || r.stdout.is_empty() {
        return Err(format!("cjxl falló ({})", r.status));
    }
    Ok(r.stdout)
}
