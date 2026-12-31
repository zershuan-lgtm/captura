//! Busca e instala versiones nuevas desde las releases de GitHub.
//! Solo se conecta cuando el usuario pulsa el botón.

use crate::textos::{self, causa};
use crate::{ancho, WM_ACTUALIZACION};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Security::Cryptography::*;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

const REPO: &str = "zershuan-lgtm/captura";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const ARGUMENTO: &str = "--actualizado";
const MAXIMO: usize = 50 << 20;

#[derive(Clone)]
pub struct Nueva {
    pub version: String,
    sha256: String,
}

#[derive(Clone)]
pub enum Estado {
    Reposo,
    Buscando,
    AlDia,
    Hay(Nueva),
    Instalando,
    Reiniciar,
    Actualizado,
    /// Con `nueva`, lo que falló fue instalarla.
    Fallo { causa: String, nueva: Option<Nueva> },
}

fn en_segundo_plano(hwnd: HWND, nueva: Option<Nueva>, f: impl FnOnce() -> Result<Estado, String> + Send + 'static) {
    let destino = hwnd as usize;
    std::thread::spawn(move || {
        let e = Box::into_raw(Box::new(f().unwrap_or_else(|causa| Estado::Fallo { causa, nueva })));
        unsafe { PostMessageW(destino as HWND, WM_ACTUALIZACION, 0, e as LPARAM) };
    });
}

pub fn buscar(hwnd: HWND) {
    en_segundo_plano(hwnd, None, || {
        let d = bajar(&format!("/{REPO}/releases/latest/download/version.txt"))?;
        let n = leer_version(&String::from_utf8_lossy(&d)).ok_or(textos::C_RESPUESTA.t())?;
        Ok(if numeros(&n.version) > numeros(VERSION) { Estado::Hay(n) } else { Estado::AlDia })
    });
}

pub fn instalar(hwnd: HWND, n: Nueva) {
    en_segundo_plano(hwnd, Some(n.clone()), move || {
        let d = bajar(&format!("/{REPO}/releases/download/v{}/captura.exe", n.version))?;
        if sha256(&d) != n.sha256 {
            return Err(textos::C_HUELLA.t().into());
        }
        // Un .exe en uso no se puede sobrescribir, pero sí renombrar
        let exe = std::env::current_exe().map_err(|e| causa(&e))?;
        let (nuevo, anterior) = (exe.with_extension("nuevo"), exe.with_extension("anterior"));
        let fallo = |e: std::io::Error| causa(&e);
        std::fs::write(&nuevo, &d).map_err(fallo)?;
        std::fs::rename(&exe, &anterior).map_err(fallo)?;
        if let Err(e) = std::fs::rename(&nuevo, &exe) {
            let _ = std::fs::rename(&anterior, &exe);
            return Err(fallo(e));
        }
        Ok(Estado::Reiniciar)
    });
}

/// Se llama tras `instalar`; `current_exe` conserva la ruta con la que se abrió el programa.
pub fn lanzar_nueva() -> std::io::Result<()> {
    std::process::Command::new(std::env::current_exe()?).arg(ARGUMENTO).spawn().map(|_| ())
}

/// Borra lo que dejó la actualización anterior.
pub fn limpiar() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_extension("anterior"));
        let _ = std::fs::remove_file(exe.with_extension("nuevo"));
    }
}

/// "0.3.0 <sha256 de captura.exe>"
fn leer_version(t: &str) -> Option<Nueva> {
    let mut p = t.split_whitespace();
    let (v, h) = (p.next()?, p.next()?);
    numeros(v)?;
    (h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| Nueva { version: v.into(), sha256: h.to_lowercase() })
}

fn numeros(v: &str) -> Option<[u32; 3]> {
    let p: Vec<u32> = v.split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    p.try_into().ok()
}

fn sha256(d: &[u8]) -> String {
    let mut h = [0u8; 32];
    let r = unsafe {
        BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null(), 0, d.as_ptr(), d.len() as u32, h.as_mut_ptr(), 32)
    };
    if r != 0 {
        return String::new(); // no coincide con ninguna huella
    }
    h.iter().map(|b| format!("{b:02x}")).collect()
}

struct Http(*mut core::ffi::c_void);
impl Drop for Http {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

/// GET por HTTPS a github.com, siguiendo redirecciones.
fn bajar(ruta: &str) -> Result<Vec<u8>, String> {
    let sin_red = || textos::C_CONEXION.t().to_string();
    let abrir = |h: *mut core::ffi::c_void| if h.is_null() { Err(sin_red()) } else { Ok(Http(h)) };
    unsafe {
        let s = abrir(WinHttpOpen(ancho("Captura").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0))?;
        let c = abrir(WinHttpConnect(s.0, ancho("github.com").as_ptr(), 443, 0))?;
        let r = abrir(WinHttpOpenRequest(c.0, ancho("GET").as_ptr(), ancho(ruta).as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE))?;
        if WinHttpSendRequest(r.0, null(), 0, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(r.0, null_mut()) == 0 {
            return Err(sin_red());
        }
        let (mut codigo, mut tam) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(),
            &mut codigo as *mut _ as _, &mut tam, null_mut());
        if codigo != 200 {
            return Err(textos::C_GITHUB.con(codigo));
        }
        let (mut datos, mut trozo) = (Vec::new(), vec![0u8; 64 << 10]);
        loop {
            let mut n = 0;
            if WinHttpReadData(r.0, trozo.as_mut_ptr() as _, trozo.len() as u32, &mut n) == 0 {
                return Err(textos::C_CORTE.t().into());
            }
            if n == 0 {
                return Ok(datos);
            }
            datos.extend_from_slice(&trozo[..n as usize]);
            if datos.len() > MAXIMO {
                return Err(textos::C_RESPUESTA.t().into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versiones() {
        assert!(numeros("0.10.0") > numeros("0.9.9"));
        assert!(numeros(VERSION).is_some());
        let h = "a".repeat(64);
        assert_eq!(leer_version(&format!("1.2.3 {h}\r\n")).unwrap().version, "1.2.3");
        for mala in ["", "1.2.3", "1.2 x", "../x aaaa", &format!("1.2.x {h}"), &format!("1.2.3 {}", &h[1..])] {
            assert!(leer_version(mala).is_none(), "{mala}");
        }
    }

    #[test]
    fn huella() {
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
