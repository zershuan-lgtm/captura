//! Captura: captura una región, la copia al portapapeles y la guarda por fecha.
#![windows_subsystem = "windows"]

mod actualizar;
mod ajustes;
mod config;
mod instalar;
mod pantalla;
mod salida;
mod seleccion;
mod sonido;

use config::Config;
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use std::thread::JoinHandle;
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_BANDEJA: u32 = WM_APP + 1;
const WM_ERROR_GUARDANDO: u32 = WM_APP + 2;
pub const WM_ACTUALIZACION: u32 = WM_APP + 3;
const ID_TECLA: i32 = 1;
const M_CAPTURAR: usize = 1;
const M_CARPETA: usize = 2;
const M_CONFIG: usize = 3;
const M_RECARGAR: usize = 4;
const M_AJUSTES: usize = 5;
pub const M_SALIR: usize = 6;

thread_local! {
    static CONFIG: RefCell<Option<Config>> = const { RefCell::new(None) };
    static OCUPADO: Cell<bool> = const { Cell::new(false) };
    static GUARDANDO: RefCell<Vec<JoinHandle<()>>> = const { RefCell::new(Vec::new()) };
}

pub fn ancho(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn instancia() -> HINSTANCE {
    unsafe { GetModuleHandleW(null()) }
}

/// Con la variable de entorno CAPTURA_TIEMPOS, escribe lo que tarda cada paso en stderr.
pub fn tiempo(que: &str, desde: Instant) {
    if std::env::var_os("CAPTURA_TIEMPOS").is_some() {
        use std::io::Write;
        let ms = desde.elapsed().as_secs_f64() * 1000.0;
        let _ = writeln!(std::io::stderr(), "{que}: {ms:.1} ms");
    }
}

pub fn config() -> Config {
    CONFIG.with_borrow(|c| c.clone().expect("configuración sin cargar"))
}

/// El flujo completo. Para añadir pasos tras la captura, este es el sitio.
fn capturar_region(hwnd: HWND) {
    if OCUPADO.replace(true) {
        return;
    }
    let t0 = Instant::now();
    let cfg = config();
    let img = match pantalla::capturar() {
        Some((x, y, mut l)) => {
            tiempo("captura de pantalla", t0);
            seleccion::elegir(x, y, &mut l, &cfg, t0).map(|r| {
                let usa = [&cfg.nombre, &cfg.subcarpeta].iter().any(|p| p.contains("%pn"));
                let programa = if usa { pantalla::programa(x, y, &l, r) } else { String::new() };
                (l.recortar(r), programa)
            })
        }
        None => {
            avisar(hwnd, "No se pudo capturar la pantalla");
            None
        }
    };
    OCUPADO.set(false);
    let Some((img, programa)) = img else { return };

    let t1 = Instant::now();
    if cfg.portapapeles {
        if let Err(e) = salida::copiar(&img, hwnd) {
            avisar(hwnd, &e);
        }
        tiempo("soltar ratón -> portapapeles", t1);
    }
    sonido::tocar(&cfg.sonido, cfg.volumen);
    tiempo("soltar ratón -> sonido lanzado", t1);
    // Comprimir va en otro hilo para poder capturar otra vez enseguida
    let destino = hwnd as usize;
    let hilo = std::thread::spawn(move || {
        if let Err(e) = salida::guardar(&img, &cfg, &programa) {
            let p = Box::into_raw(Box::new(e));
            unsafe { PostMessageW(destino as HWND, WM_ERROR_GUARDANDO, 0, p as LPARAM) };
        }
        tiempo("soltar ratón -> archivo guardado", t1);
    });
    GUARDANDO.with_borrow_mut(|g| {
        g.retain(|h| !h.is_finished());
        g.push(hilo);
    });
}

// ---------- Bandeja ----------

fn datos_bandeja(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut n: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = hwnd;
    n.uID = 1;
    n
}

fn escribir_texto(destino: &mut [u16], s: &str) {
    let max = destino.len() - 1;
    for (d, o) in destino[..max].iter_mut().zip(s.encode_utf16()) {
        *d = o;
    }
}

fn poner_icono(hwnd: HWND) {
    let mut n = datos_bandeja(hwnd);
    n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    n.uCallbackMessage = WM_BANDEJA;
    n.hIcon = icono(unsafe { GetSystemMetrics(SM_CXSMICON) });
    escribir_texto(&mut n.szTip, "Captura");
    unsafe { Shell_NotifyIconW(NIM_ADD, &n) };
}

pub fn avisar(hwnd: HWND, texto: &str) {
    let mut n = datos_bandeja(hwnd);
    n.uFlags = NIF_INFO;
    n.dwInfoFlags = NIIF_WARNING;
    escribir_texto(&mut n.szInfoTitle, "Captura");
    escribir_texto(&mut n.szInfo, texto);
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &n) };
}

/// Icono incrustado en el .exe (recursos/captura.rc). No hay que destruirlo.
pub fn icono(tam: i32) -> HICON {
    unsafe { LoadImageW(instancia(), 1 as _, IMAGE_ICON, tam, tam, LR_SHARED) }
}

fn menu(hwnd: HWND) {
    unsafe {
        let m = CreatePopupMenu();
        let poner = |id: usize, t: &str| {
            AppendMenuW(m, MF_STRING, id, ancho(t).as_ptr());
        };
        poner(M_CAPTURAR, "Capturar región");
        poner(M_CARPETA, "Abrir carpeta de capturas");
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        poner(M_AJUSTES, "Ajustes…");
        poner(M_CONFIG, "Editar config.txt");
        poner(M_RECARGAR, "Recargar configuración");
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        poner(M_SALIR, "Salir");
        let mut p: POINT = std::mem::zeroed();
        GetCursorPos(&mut p);
        SetForegroundWindow(hwnd); // sin esto el menú no se cierra al hacer clic fuera
        TrackPopupMenu(m, TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, null());
        DestroyMenu(m);
    }
}

fn abrir(hwnd: HWND, programa: &str, arg: &str) {
    let r = unsafe {
        ShellExecuteW(hwnd, null(), ancho(programa).as_ptr(), ancho(&format!("\"{arg}\"")).as_ptr(), null(), SW_SHOWNORMAL)
    };
    if r as isize <= 32 {
        avisar(hwnd, &format!("No se pudo abrir {arg}"));
    }
}

pub fn soltar_tecla(hwnd: HWND) {
    unsafe { UnregisterHotKey(hwnd, ID_TECLA) };
}

pub fn aplicar_config(hwnd: HWND) {
    let (c, mut errores) = config::cargar();
    unsafe {
        UnregisterHotKey(hwnd, ID_TECLA);
        if RegisterHotKey(hwnd, ID_TECLA, c.mods | MOD_NOREPEAT, c.tecla) == 0 {
            errores.push("La tecla de captura la está usando otro programa (¿ShareX?). Ciérralo y pulsa Recargar configuración.".into());
        }
    }
    sonido::parar();
    CONFIG.set(Some(c));
    if !errores.is_empty() {
        avisar(hwnd, &errores.join("\n"));
    }
}

// ---------- Inicio con Windows ----------

pub const CLAVE_RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

pub fn inicia_con_windows() -> bool {
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, ancho(CLAVE_RUN).as_ptr(), ancho("Captura").as_ptr(),
            RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == ERROR_SUCCESS
    }
}

pub fn alternar_inicio(hwnd: HWND) {
    let (clave, nombre) = (ancho(CLAVE_RUN), ancho("Captura"));
    let r = unsafe {
        if inicia_con_windows() {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, clave.as_ptr(), nombre.as_ptr())
        } else {
            let exe = ancho(&format!("\"{}\"", std::env::current_exe().unwrap_or_default().display()));
            RegSetKeyValueW(HKEY_CURRENT_USER, clave.as_ptr(), nombre.as_ptr(), REG_SZ,
                exe.as_ptr() as _, exe.len() as u32 * 2)
        }
    };
    if r != ERROR_SUCCESS {
        avisar(hwnd, "No se pudo cambiar el inicio con Windows");
    }
}

// ---------- Ventana principal (invisible) ----------

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY => capturar_region(hwnd),
        WM_BANDEJA => match l as u32 {
            WM_LBUTTONUP => capturar_region(hwnd),
            WM_RBUTTONUP => menu(hwnd),
            _ => {}
        },
        WM_COMMAND => match w & 0xFFFF {
            M_CAPTURAR => capturar_region(hwnd),
            M_CARPETA => {
                let c = config().carpeta;
                let _ = std::fs::create_dir_all(&c);
                abrir(hwnd, "explorer.exe", &c);
            }
            M_CONFIG => abrir(hwnd, "notepad.exe", &config::ruta().display().to_string()),
            M_RECARGAR => aplicar_config(hwnd),
            M_AJUSTES => ajustes::abrir(hwnd),
            M_SALIR => {
                DestroyWindow(hwnd);
            }
            _ => {}
        },
        WM_ERROR_GUARDANDO => {
            let e = Box::from_raw(l as *mut String);
            avisar(hwnd, &format!("No se guardó la captura: {e}"));
        }
        WM_ACTUALIZACION => {
            let e = Box::from_raw(l as *mut actualizar::Estado);
            let reiniciar = matches!(*e, actualizar::Estado::Reiniciar);
            ajustes::estado_actualizacion(*e);
            if reiniciar {
                match actualizar::lanzar_nueva() {
                    Ok(()) => {
                        DestroyWindow(hwnd);
                    }
                    Err(e) => avisar(hwnd, &format!("Actualizado, pero no se pudo reiniciar: {e}. Abre Captura a mano.")),
                }
            }
        }
        WM_DESTROY => {
            Shell_NotifyIconW(NIM_DELETE, &datos_bandeja(hwnd));
            PostQuitMessage(0);
        }
        // El Explorador se reinició: hay que volver a poner el icono
        _ if msg == RegisterWindowMessageW(ancho("TaskbarCreated").as_ptr()) => poner_icono(hwnd),
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if instalar::orden() {
            return;
        }
        let nombre = ancho("Captura");
        // Tras actualizar, la versión anterior tarda un momento en cerrarse
        let actualizado = std::env::args().any(|a| a == actualizar::ARGUMENTO);
        let instalado = std::env::args().any(|a| a == instalar::INSTALADO);
        let mut intentos = if actualizado || instalado { 100 } else { 0 };
        loop {
            let m = CreateMutexW(null(), 0, nombre.as_ptr());
            if GetLastError() != ERROR_ALREADY_EXISTS {
                break;
            }
            CloseHandle(m);
            if intentos == 0 {
                // Ya está abierta: mostrar sus ajustes
                let otra = FindWindowW(nombre.as_ptr(), nombre.as_ptr());
                let mut pid = 0;
                GetWindowThreadProcessId(otra, &mut pid);
                AllowSetForegroundWindow(pid);
                PostMessageW(otra, WM_COMMAND, M_AJUSTES, 0);
                return;
            }
            intentos -= 1;
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        actualizar::limpiar();
        instalar::refrescar_registro();
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = instancia();
        wc.lpszClassName = nombre.as_ptr();
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(0, nombre.as_ptr(), nombre.as_ptr(), WS_POPUP, 0, 0, 0, 0,
            null_mut(), null_mut(), instancia(), null());
        if hwnd.is_null() {
            return;
        }
        poner_icono(hwnd);
        aplicar_config(hwnd);
        if actualizado {
            ajustes::estado_actualizacion(actualizar::Estado::Actualizado);
        }
        if actualizado || instalado {
            ajustes::abrir(hwnd);
        }
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if ajustes::tecla(&m) {
                continue;
            }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        // No salir a mitad de guardar una captura
        for h in GUARDANDO.take() {
            let _ = h.join();
        }
    }
}
