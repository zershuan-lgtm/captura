//! Instalación para el usuario actual, sin permisos de administrador:
//! archivos, acceso en el menú Inicio (lo que encuentra la búsqueda) y entrada en Aplicaciones.

use crate::actualizar::VERSION;
use crate::ajustes::{metodo, Obj};
use crate::aviso::{self, Aviso};
use crate::textos::{self, causa};
use crate::{ancho, CLAVE_RUN, M_SALIR};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const INSTALAR: &str = "--instalar";
pub const DESINSTALAR: &str = "--desinstalar";
pub const SILENCIO: &str = "--silencio";
/// Lo recibe la copia instalada en su primer arranque.
pub const INSTALADO: &str = "--instalado";

const CLAVE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Captura";
const EXE: &str = "captura.exe";
const ACOMPANANTES: [&str; 2] = ["cjxl.exe", "LICENSE.libjxl"];

fn variable(v: &str) -> Result<PathBuf, String> {
    std::env::var_os(v).map(PathBuf::from).filter(|p| p.is_absolute()).ok_or_else(|| textos::C_FALTA_CARPETA.t().into())
}

fn carpeta() -> Result<PathBuf, String> {
    Ok(variable("LOCALAPPDATA")?.join("Programs\\Captura"))
}

fn acceso() -> Result<PathBuf, String> {
    Ok(variable("APPDATA")?.join("Microsoft\\Windows\\Start Menu\\Programs\\Captura.lnk"))
}

fn misma(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// ¿Este proceso es la copia instalada?
pub fn instalada() -> bool {
    matches!((std::env::current_exe(), carpeta()), (Ok(e), Ok(c)) if misma(&e, &c.join(EXE)))
}

/// Instala o repara, y abre la copia instalada. Quien llama debe cerrarse después.
pub fn instalar() -> Result<(), String> {
    let origen = std::env::current_exe().map_err(|e| causa(&e))?;
    let dir = carpeta()?;
    let exe = dir.join(EXE);
    cerrar_abierta()?;
    if !misma(&origen, &exe) {
        std::fs::create_dir_all(&dir).map_err(|e| causa(&e))?;
        let copiar = |de: &Path, a: &Path| std::fs::copy(de, a).map(|_| ()).map_err(|e| causa(&e));
        copiar(&origen, &exe)?;
        for n in ACOMPANANTES {
            let de = origen.with_file_name(n);
            if de.exists() {
                copiar(&de, &dir.join(n))?;
            }
        }
        // Conservar los ajustes, sin pisar los de una instalación anterior
        let (de, a) = (origen.with_file_name("config.txt"), dir.join("config.txt"));
        if de.exists() && !a.exists() {
            copiar(&de, &a)?;
        }
    }
    crear_acceso(&exe, &acceso()?)?;
    registrar(&exe)?;
    if crate::inicia_con_windows() {
        escribir(CLAVE_RUN, "Captura", &format!("\"{}\"", exe.display()))?;
    }
    Command::new(&exe).arg(INSTALADO).spawn().map(|_| ()).map_err(|e| causa(&e))
}

/// Mantiene al día la versión que muestra Windows después de actualizar.
pub fn refrescar_registro() {
    if let (true, Ok(exe)) = (instalada(), std::env::current_exe()) {
        let _ = registrar(&exe);
    }
}

fn registrar(exe: &Path) -> Result<(), String> {
    let e = exe.display();
    for (k, v) in [
        ("DisplayName", "Captura".to_string()),
        ("DisplayVersion", VERSION.to_string()),
        ("DisplayIcon", format!("{e}")),
        ("Publisher", "zershuan-lgtm".to_string()),
        ("InstallLocation", exe.parent().unwrap_or(exe).display().to_string()),
        ("UninstallString", format!("\"{e}\" {DESINSTALAR}")),
        ("QuietUninstallString", format!("\"{e}\" {DESINSTALAR} {SILENCIO}")),
    ] {
        escribir(CLAVE, k, &v)?;
    }
    for k in ["NoModify", "NoRepair"] {
        let uno = 1u32;
        unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, ancho(CLAVE).as_ptr(), ancho(k).as_ptr(), REG_DWORD, &uno as *const _ as _, 4)
        };
    }
    Ok(())
}

fn escribir(clave: &str, nombre: &str, valor: &str) -> Result<(), String> {
    let v = ancho(valor);
    let r = unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, ancho(clave).as_ptr(), ancho(nombre).as_ptr(), REG_SZ, v.as_ptr() as _, v.len() as u32 * 2)
    };
    if r == ERROR_SUCCESS { Ok(()) } else { Err(textos::C_REGISTRO.con(r)) }
}

/// Quita lo que puso `instalar`. Las capturas no se tocan.
pub fn desinstalar() -> Result<(), String> {
    let dir = carpeta()?;
    cerrar_abierta()?;
    let _ = std::fs::remove_file(acceso()?);
    unsafe {
        RegDeleteKeyW(HKEY_CURRENT_USER, ancho(CLAVE).as_ptr());
        RegDeleteKeyValueW(HKEY_CURRENT_USER, ancho(CLAVE_RUN).as_ptr(), ancho("Captura").as_ptr());
    }
    // Solo los archivos propios: si hubiera algo más en la carpeta, se queda
    for n in ACOMPANANTES.iter().chain(&["config.txt", "config.tmp", "captura.anterior", "captura.nuevo"]) {
        let _ = std::fs::remove_file(dir.join(n));
    }
    let exe = dir.join(EXE);
    if instalada() {
        // Un .exe no puede borrarse a sí mismo: lo hace cmd cuando este proceso ya terminó
        let orden = format!("/d /c \"ping -n 3 127.0.0.1 >nul & del /q \"{}\" & rmdir \"{}\"\"", exe.display(), dir.display());
        Command::new("cmd.exe").raw_arg(orden).current_dir(std::env::temp_dir()).creation_flags(CREATE_NO_WINDOW)
            .spawn().map(|_| ()).map_err(|e| causa(&e))
    } else {
        let _ = std::fs::remove_file(exe);
        let _ = std::fs::remove_dir(dir);
        Ok(())
    }
}

/// Pide a otra copia abierta que se cierre y espera a que termine.
fn cerrar_abierta() -> Result<(), String> {
    unsafe {
        let nombre = ancho("Captura");
        let otra = FindWindowW(nombre.as_ptr(), nombre.as_ptr());
        let mut pid = 0;
        if otra.is_null() || GetWindowThreadProcessId(otra, &mut pid) == 0 || pid == std::process::id() {
            return Ok(());
        }
        let p = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        PostMessageW(otra, WM_COMMAND, M_SALIR, 0);
        let r = if p.is_null() { WAIT_FAILED } else { WaitForSingleObject(p, 10_000) };
        CloseHandle(p);
        if r == WAIT_OBJECT_0 { Ok(()) } else { Err(textos::C_ABIERTA.t().into()) }
    }
}

/// Crea el .lnk con IShellLinkW e IPersistFile.
fn crear_acceso(exe: &Path, lnk: &Path) -> Result<(), String> {
    const CLSID: GUID = GUID::from_u128(0x00021401_0000_0000_C000_000000000046);
    const IID_LINK: GUID = GUID::from_u128(0x000214F9_0000_0000_C000_000000000046);
    const IID_ARCHIVO: GUID = GUID::from_u128(0x0000010B_0000_0000_C000_000000000046);
    use std::mem::transmute as como;
    type Texto = unsafe extern "system" fn(Obj, *const u16) -> i32;
    type Soltar = unsafe extern "system" fn(Obj) -> u32;
    if let Some(d) = lnk.parent() {
        std::fs::create_dir_all(d).map_err(|e| causa(&e))?;
    }
    let texto = |p: &Path| ancho(&p.display().to_string());
    unsafe {
        let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let mut l: Obj = null_mut();
        let mut r = CoCreateInstance(&CLSID, null_mut(), CLSCTX_INPROC_SERVER, &IID_LINK, &mut l);
        if r >= 0 {
            como::<_, Texto>(metodo(l, 20))(l, texto(exe).as_ptr()); // SetPath
            como::<_, Texto>(metodo(l, 9))(l, texto(exe.parent().unwrap_or(exe)).as_ptr()); // SetWorkingDirectory
            como::<_, Texto>(metodo(l, 7))(l, ancho(textos::DESCRIPCION.t()).as_ptr()); // SetDescription
            let mut f: Obj = null_mut();
            r = como::<_, unsafe extern "system" fn(Obj, *const GUID, *mut Obj) -> i32>(metodo(l, 0))(l, &IID_ARCHIVO, &mut f);
            if r >= 0 {
                r = como::<_, unsafe extern "system" fn(Obj, *const u16, BOOL) -> i32>(metodo(f, 6))(f, texto(lnk).as_ptr(), 1); // Save
                como::<_, Soltar>(metodo(f, 2))(f);
            }
            como::<_, Soltar>(metodo(l, 2))(l);
        }
        if com {
            CoUninitialize();
        }
        if r >= 0 { Ok(()) } else { Err(textos::C_ACCESO.con(format!("0x{r:08X}"))) }
    }
}

/// Órdenes de línea de comandos. Devuelve true si había una y ya se atendió.
pub fn orden() -> bool {
    let hay = |x: &str| std::env::args().any(|a| a == x);
    let (instala, desinstala, silencio) = (hay(INSTALAR), hay(DESINSTALAR), hay(SILENCIO));
    if !instala && !desinstala {
        return false;
    }
    // El idioma elegido, sin crear config.txt si no lo hay
    textos::fijar(None);
    if crate::config::ruta().exists() {
        crate::config::cargar();
    }
    let pregunta = Aviso::nuevo(textos::P_DESINSTALAR.t(), textos::C_DESINSTALAR.t(), textos::DESINSTALAR_CAPTURA, 0);
    if !instala && !silencio && !aviso::preguntar(pregunta, textos::CONSERVAR_CAPTURA) {
        return true;
    }
    while let Err(e) = if instala { instalar() } else { desinstalar() } {
        let (titulo, boton) = if instala {
            (textos::E_INSTALAR, textos::REPETIR_INSTALACION)
        } else {
            (textos::E_DESINSTALAR, textos::REPETIR_DESINSTALACION)
        };
        if silencio || !aviso::preguntar(Aviso::nuevo(titulo.t(), e, boton, 0), textos::CERRAR_AVISO) {
            std::process::exit(1);
        }
    }
    true
}
