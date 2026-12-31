//! Captura: captura una región, la copia al portapapeles y la guarda por fecha.
#![windows_subsystem = "windows"]

mod actualizar;
mod ajustes;
mod aviso;
mod config;
mod dibujo;
mod instalar;
mod pantalla;
mod salida;
mod seleccion;
mod sonido;
mod textos;

use aviso::Aviso;
use config::Config;
use pantalla::Imagen;
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use std::sync::Arc;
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
pub const M_CAPTURAR: usize = 1;
const M_CARPETA: usize = 2;
pub const M_CONFIG: usize = 3;
pub const M_RECARGAR: usize = 4;
pub const M_AJUSTES: usize = 5;
pub const M_SALIR: usize = 6;
// Las que llegan de los botones de los avisos
const M_TECLA: usize = 7;
const M_CARPETA_NUEVA: usize = 8;
const M_COPIAR: usize = 9;
pub const M_GUARDAR: usize = 10;
const M_INICIO: usize = 11;
const M_ACTUALIZAR: usize = 12;
const M_INSTALAR: usize = 13;
const M_REABRIR: usize = 14;
pub const M_DESCARGAS: usize = 15;
/// Se cerró un aviso sin resolverlo; lParam es la orden que tenía.
pub const M_DESCARTAR: usize = 16;

const DESCARGAS: &str = "https://github.com/zershuan-lgtm/captura/releases/latest";

/// Una captura que no se pudo guardar.
struct Pendiente {
    img: Arc<Imagen>,
    programa: String,
}

thread_local! {
    static CONFIG: RefCell<Option<Config>> = const { RefCell::new(None) };
    static BARRA_CREADA: Cell<u32> = const { Cell::new(0) };
    static OCUPADO: Cell<bool> = const { Cell::new(false) };
    /// Capturas que esperan a que se resuelva el fallo del que avisa la app.
    static SIN_COPIAR: RefCell<Option<Arc<Imagen>>> = const { RefCell::new(None) };
    static SIN_GUARDAR: RefCell<Vec<Pendiente>> = const { RefCell::new(Vec::new()) };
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

pub fn ocupado() -> bool {
    OCUPADO.get()
}

/// El flujo completo. Para añadir pasos tras la captura, este es el sitio.
fn capturar_region(hwnd: HWND) {
    if OCUPADO.replace(true) {
        return;
    }
    aviso::ocultar();
    aviso::quitar(M_CAPTURAR);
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
            aviso::mostrar(hwnd, Aviso::nuevo(textos::E_PANTALLA.t(), textos::C_PANTALLA.t(), textos::REPETIR_CAPTURA, M_CAPTURAR));
            None
        }
    };
    OCUPADO.set(false);
    aviso::reanudar(hwnd);
    let Some((img, programa)) = img else { return };
    let img = Arc::new(img);

    let t1 = Instant::now();
    if cfg.portapapeles {
        copiar(hwnd, &img);
        tiempo("soltar ratón -> portapapeles", t1);
    }
    sonido::tocar(&cfg.sonido, cfg.volumen);
    tiempo("soltar ratón -> sonido lanzado", t1);
    guardar(hwnd, img, programa, t1);
}

fn copiar(hwnd: HWND, img: &Arc<Imagen>) {
    aviso::quitar(M_COPIAR);
    SIN_COPIAR.set(None);
    if let Err(causa) = salida::copiar(img, hwnd) {
        SIN_COPIAR.set(Some(img.clone()));
        aviso::mostrar(hwnd, Aviso::nuevo(textos::E_COPIAR.t(), causa, textos::COPIAR_CAPTURA, M_COPIAR));
    }
}

/// Comprimir va en otro hilo para poder capturar otra vez enseguida.
fn guardar(hwnd: HWND, img: Arc<Imagen>, programa: String, t1: Instant) {
    let (destino, cfg) = (hwnd as usize, config());
    let hilo = std::thread::spawn(move || {
        if let Err(a) = salida::guardar(&img, &cfg, &programa) {
            let p = Box::into_raw(Box::new((a, Pendiente { img, programa })));
            unsafe { PostMessageW(destino as HWND, WM_ERROR_GUARDANDO, 0, p as LPARAM) };
        }
        tiempo("soltar ratón -> archivo guardado", t1);
    });
    GUARDANDO.with_borrow_mut(|g| {
        g.retain(|h| !h.is_finished());
        g.push(hilo);
    });
}

/// Para no cerrarse a mitad de guardar una captura.
fn esperar_guardado() {
    for h in GUARDANDO.take() {
        let _ = h.join();
    }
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
    escribir_texto(&mut n.szTip, textos::ICONO.t());
    // Si ya está puesto, solo cambia el texto
    unsafe {
        if Shell_NotifyIconW(NIM_ADD, &n) == 0 {
            Shell_NotifyIconW(NIM_MODIFY, &n);
        }
    }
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
        poner(M_CAPTURAR, textos::CAPTURAR_REGION.t());
        poner(M_CARPETA, textos::ABRIR_CARPETA.t());
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        poner(M_AJUSTES, textos::ABRIR_AJUSTES.t());
        poner(M_CONFIG, textos::EDITAR_CONFIG.t());
        poner(M_RECARGAR, textos::RECARGAR_AJUSTES.t());
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        poner(M_SALIR, textos::CERRAR_CAPTURA.t());
        let mut p: POINT = std::mem::zeroed();
        GetCursorPos(&mut p);
        SetForegroundWindow(hwnd); // sin esto el menú no se cierra al hacer clic fuera
        TrackPopupMenu(m, TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, null());
        DestroyMenu(m);
    }
}

/// Abre un programa, una carpeta o una dirección. En caso de fallo devuelve la causa.
fn abrir(hwnd: HWND, que: &str, arg: &str) -> Result<(), String> {
    let r = unsafe {
        ShellExecuteW(hwnd, null(), ancho(que).as_ptr(), ancho(arg).as_ptr(), null(), SW_SHOWNORMAL)
    };
    if r as isize > 32 { Ok(()) } else { Err(textos::causa(&std::io::Error::from_raw_os_error(r as i32))) }
}

pub fn soltar_tecla(hwnd: HWND) {
    unsafe { UnregisterHotKey(hwnd, ID_TECLA) };
}

/// `avisos`: al cambiar un ajuste no se repiten los que ya se dieron al arrancar.
pub fn aplicar_config(hwnd: HWND, avisos: bool) {
    let (c, mut errores) = config::cargar();
    unsafe {
        UnregisterHotKey(hwnd, ID_TECLA);
        if RegisterHotKey(hwnd, ID_TECLA, c.mods | MOD_NOREPEAT, c.tecla) != 0 {
            aviso::quitar(M_TECLA);
        } else {
            let tecla = config::tecla_visible(c.mods, c.tecla);
            errores.push(Aviso::nuevo(textos::E_TECLA.con(tecla), textos::C_TECLA.t(), textos::CAMBIAR_TECLA, M_TECLA));
        }
    }
    sonido::parar();
    CONFIG.set(Some(c));
    poner_icono(hwnd); // su texto puede cambiar de idioma
    if avisos {
        aviso::quitar(M_CONFIG);
        for a in errores {
            aviso::mostrar(hwnd, a);
        }
    }
}

/// Pide una carpeta nueva y la aplica. Procesa mensajes mientras el diálogo está abierto.
pub fn cambiar_carpeta(principal: HWND, encima_de: HWND) -> bool {
    let Some(r) = ajustes::elegir_carpeta(encima_de) else { return false };
    fijar(principal, "carpeta", &config::abreviar(&r));
    ajustes::refrescar();
    true
}

/// Escribe un ajuste en config.txt y lo aplica al momento.
pub fn fijar(hwnd: HWND, clave: &str, valor: &str) {
    if let Err(e) = config::guardar_clave(clave, valor) {
        aviso::mostrar(hwnd, Aviso::nuevo(textos::E_AJUSTE.t(), textos::causa(&e), textos::EDITAR_CONFIG, M_CONFIG));
    }
    aplicar_config(hwnd, false);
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
        aviso::mostrar(hwnd, Aviso::nuevo(textos::E_INICIO.t(), textos::C_REGISTRO.con(r), textos::REPETIR_CAMBIO, M_INICIO));
    }
}

/// Abre la versión recién instalada y cierra esta.
fn reabrir(hwnd: HWND) {
    match actualizar::lanzar_nueva() {
        Ok(()) => unsafe {
            DestroyWindow(hwnd);
        },
        Err(e) => aviso::mostrar(hwnd, Aviso::nuevo(textos::E_REABRIR.t(), textos::causa(&e), textos::ABRIR_CAPTURA, M_REABRIR)),
    }
}

/// Instala una copia en este equipo; la instalada ya está arrancando, así que esta se cierra.
pub fn instalar_aqui(hwnd: HWND) {
    match instalar::instalar() {
        Ok(()) => unsafe {
            PostMessageW(hwnd, WM_COMMAND, M_SALIR, 0);
        },
        Err(e) => aviso::mostrar(hwnd, Aviso::nuevo(textos::E_INSTALAR.t(), e, textos::REPETIR_INSTALACION, M_INSTALAR)),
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
                let r = std::fs::create_dir_all(&c).map_err(|e| textos::causa(&e)).and_then(|_| abrir(hwnd, &c, ""));
                if let Err(e) = r {
                    aviso::mostrar(hwnd, Aviso::nuevo(textos::E_CARPETA.t(), e, textos::CAMBIAR_CARPETA, M_CARPETA_NUEVA));
                }
            }
            M_CONFIG => {
                if let Err(e) = abrir(hwnd, "notepad.exe", &format!("\"{}\"", config::ruta().display())) {
                    aviso::mostrar(hwnd, Aviso::nuevo(textos::E_EDITAR.t(), e, textos::ABRIR_AJUSTES, M_AJUSTES));
                }
            }
            M_RECARGAR => {
                aplicar_config(hwnd, true);
                ajustes::refrescar();
            }
            M_TECLA => ajustes::pedir_tecla(hwnd),
            M_CARPETA_NUEVA => {
                cambiar_carpeta(hwnd, hwnd);
            }
            M_COPIAR => {
                if let Some(img) = SIN_COPIAR.take() {
                    copiar(hwnd, &img);
                }
            }
            M_GUARDAR => {
                // Si se cancela el diálogo, el aviso vuelve: la captura sigue sin guardar
                if cambiar_carpeta(hwnd, hwnd) {
                    aviso::quitar(M_GUARDAR);
                    for p in SIN_GUARDAR.take() {
                        guardar(hwnd, p.img, p.programa, Instant::now());
                    }
                } else if !SIN_GUARDAR.with_borrow(|s| s.is_empty()) {
                    let causa = textos::C_FALTA_CARPETA_ELEGIR.t();
                    aviso::mostrar(hwnd, Aviso::nuevo(textos::E_GUARDAR.t(), causa, textos::ELEGIR_CARPETA, M_GUARDAR));
                }
            }
            M_INICIO => {
                alternar_inicio(hwnd);
                ajustes::refrescar();
            }
            M_ACTUALIZAR => ajustes::actualizar(hwnd),
            M_INSTALAR => instalar_aqui(hwnd),
            M_REABRIR => reabrir(hwnd),
            M_DESCARGAS => {
                let _ = abrir(hwnd, DESCARGAS, "");
            }
            M_DESCARTAR => match l as usize {
                M_COPIAR => SIN_COPIAR.set(None),
                M_GUARDAR => {
                    SIN_GUARDAR.set(Vec::new());
                    aviso::quitar(M_GUARDAR);
                }
                _ => {}
            },
            M_AJUSTES => ajustes::abrir(hwnd),
            M_SALIR => {
                DestroyWindow(hwnd);
            }
            _ => {}
        },
        WM_ERROR_GUARDANDO => {
            let (a, p) = *Box::from_raw(l as *mut (Aviso, Pendiente));
            if a.orden == M_GUARDAR {
                SIN_GUARDAR.with_borrow_mut(|s| s.push(p));
            }
            aviso::mostrar(hwnd, a);
        }
        WM_ACTUALIZACION => {
            use actualizar::Estado;
            match *Box::from_raw(l as *mut Estado) {
                Estado::Fallo { causa, nueva } => {
                    let (titulo, boton) = match nueva {
                        Some(_) => (textos::E_ACTUALIZAR, textos::REPETIR_INSTALACION),
                        None => (textos::E_BUSCAR, textos::REPETIR_BUSQUEDA),
                    };
                    // El botón repite el paso que falló
                    ajustes::estado_actualizacion(nueva.map_or(Estado::Reposo, Estado::Hay));
                    aviso::mostrar(hwnd, Aviso::nuevo(titulo.t(), causa, boton, M_ACTUALIZAR));
                }
                Estado::Reiniciar => {
                    ajustes::estado_actualizacion(Estado::Reiniciar);
                    reabrir(hwnd);
                }
                e => ajustes::estado_actualizacion(e),
            }
        }
        WM_DESTROY => {
            Shell_NotifyIconW(NIM_DELETE, &datos_bandeja(hwnd));
            PostQuitMessage(0);
        }
        // Windows se apaga y cierra el proceso al volver de aquí: terminar antes de guardar
        WM_ENDSESSION if w != 0 => esperar_guardado(),
        // El Explorador se reinició: hay que volver a poner el icono
        _ if msg == BARRA_CREADA.get() => poner_icono(hwnd),
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        dibujo::menus_del_tema();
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
        BARRA_CREADA.set(RegisterWindowMessageW(ancho("TaskbarCreated").as_ptr()));
        poner_icono(hwnd);
        aplicar_config(hwnd, true);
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
        esperar_guardado();
    }
}
