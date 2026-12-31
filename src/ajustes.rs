//! Ventana de ajustes. Se dibuja entera en un `Lienzo`; cada control que se pinta
//! apunta su zona en `zonas`, y con eso se resuelven el ratón y el teclado.
//! Para añadir un ajuste: una variante en `Ctl`, una fila en `pintar` y su caso en `activar`.

use crate::actualizar::{self, Estado, VERSION};
use crate::config::{self, Config};
use crate::dibujo::{monitor, Alineado, Dibujo, Letra, Zona};
use crate::textos::{self, Texto};
use crate::{ancho, instalar, instancia, sonido};
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASE: &str = "CapturaAjustes";
// Medidas a escala 100 %
const ANCHO: f32 = 460.0;
const ALTO: f32 = 746.0;
const MARGEN: f32 = 20.0;
const FILA: f32 = 36.0;
const DERECHA: f32 = ANCHO - MARGEN - 14.0;

const SUBCARPETAS: [(Texto, &str); 3] =
    [(textos::CADA_MES, "%y-%mo"), (textos::CADA_DIA, "%y-%mo\\%d"), (textos::NINGUNA, "")];
/// Todos menos el último empiezan por la fecha: por orden alfabético quedan por orden de captura.
const NOMBRES: [(Texto, &str); 4] = [
    (textos::POR_FECHA, "%y-%mo-%d %h.%mi.%s"),
    (textos::POR_PROGRAMA, "%y-%mo-%d %h.%mi.%s %pn"),
    (textos::POR_NUMERO, "%y-%mo-%d %i{3}"),
    (textos::AL_AZAR, "%ra{10}"),
];
/// En el orden de `sonido::NOMBRES`.
const SONIDOS: [Texto; 5] = [textos::NINGUNO, textos::PIEDRA, textos::CLIC, textos::GOTA, textos::VIDRIO];

thread_local! {
    static VENTANA: Cell<HWND> = const { Cell::new(null_mut()) };
    static ESTADO: RefCell<Estado> = const { RefCell::new(Estado::Reposo) };
}

#[derive(Clone, Copy, PartialEq)]
enum Ctl {
    Tecla,
    Lupa,
    Oscurecer,
    Sonido(usize),
    Volumen,
    Portapapeles,
    Carpeta,
    Subcarpeta(usize),
    Nombre(usize),
    Webp,
    Jxl,
    CalidadWebp,
    CalidadJxl,
    Idioma(usize),
    Inicio,
    Actualizar,
    Instalar,
}

struct Ajustes {
    hwnd: HWND,
    principal: HWND,
    d: Dibujo,
    cfg: Config,
    ejemplo: String,
    inicio: bool,
    instalada: bool,
    alto: f32,
    zonas: Vec<(Zona, Ctl)>,
    encima: Option<Ctl>,
    arrastre: Option<Ctl>,
    foco: Option<Ctl>,
    esperando_tecla: bool,
    tecla_ocupada: bool,
}

impl Ajustes {
    // ---------- Dibujo ----------

    fn zona(&mut self, z: Zona, c: Ctl) {
        if self.foco == Some(c) {
            let g = Zona { x: z.x - 3.0, y: z.y - 3.0, w: z.w + 6.0, h: z.h + 6.0 };
            self.d.caja(g, 9.0, self.d.tema.acento);
            let g = Zona { x: z.x - 1.5, y: z.y - 1.5, w: z.w + 3.0, h: z.h + 3.0 };
            self.d.caja(g, 7.5, self.d.tema.tarjeta);
        }
        self.zonas.push((z, c));
    }

    fn boton(&mut self, z: Zona, t: &str, c: Ctl, marcado: bool) {
        self.zona(z, c);
        self.d.boton(z, t, marcado, self.encima == Some(c));
    }

    fn interruptor(&mut self, y: f32, c: Ctl, activo: bool) {
        let z = Zona { x: DERECHA - 40.0, y: y + 7.0, w: 40.0, h: 22.0 };
        self.zona(z, c);
        let t = self.d.tema;
        let fondo = if activo { t.acento } else if self.encima == Some(c) { t.encima } else { t.control };
        self.d.caja(z, 11.0, fondo);
        let x = if activo { z.x + 21.0 } else { z.x + 3.0 };
        let bola = if activo { t.sobre_acento } else { t.tenue };
        self.d.caja(Zona { x, y: z.y + 3.0, w: 16.0, h: 16.0 }, 8.0, bola);
    }

    fn deslizador(&mut self, y: f32, c: Ctl, activo: bool) {
        let (v, max) = self.valor(c);
        let t = self.d.tema;
        let z = Zona { x: DERECHA - 220.0, y: y + 6.0, w: 180.0, h: 24.0 };
        if activo {
            self.zona(z, c);
        }
        let color = if activo { t.acento } else { t.encima };
        let p = v as f32 / max as f32 * (z.w - 16.0);
        self.d.caja(Zona { x: z.x, y: y + 16.0, w: z.w, h: 4.0 }, 2.0, t.control);
        self.d.caja(Zona { x: z.x, y: y + 16.0, w: p + 8.0, h: 4.0 }, 2.0, color);
        self.d.caja(Zona { x: z.x + p, y: y + 10.0, w: 16.0, h: 16.0 }, 8.0, color);
        let n = Zona { x: DERECHA - 36.0, y, w: 36.0, h: FILA };
        self.d.texto(n, &v.to_string(), Letra::Normal, if activo { t.texto } else { t.tenue }, Alineado::Derecha);
    }

    /// Varias opciones excluyentes en una fila.
    fn opciones(&mut self, y: f32, w: f32, nombres: &[&str], c: fn(usize) -> Ctl, elegida: Option<usize>) {
        let x = DERECHA - w * nombres.len() as f32 - 4.0 * (nombres.len() - 1) as f32;
        for (i, n) in nombres.iter().enumerate() {
            let z = Zona { x: x + i as f32 * (w + 4.0), y: y + 4.0, w, h: 28.0 };
            self.boton(z, n, c(i), elegida == Some(i));
        }
    }

    fn seccion(&mut self, y: &mut f32, titulo: Texto, filas: &[&str]) -> f32 {
        let (x, w, t) = (MARGEN, ANCHO - 2.0 * MARGEN, self.d.tema);
        self.d.texto(Zona { x: x + 2.0, y: *y, w, h: 26.0 }, titulo.t(), Letra::Pequena, t.tenue, Alineado::Izquierda);
        let ini = *y + 28.0;
        self.d.caja(Zona { x, y: ini, w, h: FILA * filas.len() as f32 }, 10.0, t.tarjeta);
        for (i, f) in filas.iter().enumerate() {
            let fy = ini + FILA * i as f32;
            self.d.texto(Zona { x: x + 14.0, y: fy, w: 340.0, h: FILA }, f, Letra::Normal, t.texto, Alineado::Izquierda);
            if i > 0 {
                self.d.caja(Zona { x: x + 14.0, y: fy, w: w - 28.0, h: 1.0 }, 0.0, t.fondo);
            }
        }
        *y = ini + FILA * filas.len() as f32 + 10.0;
        ini
    }

    /// Botón de ancho `w` a la derecha de la fila que empieza en `y`.
    fn boton_fila(&mut self, y: f32, w: f32, t: &str, c: Ctl, marcado: bool) {
        self.boton(Zona { x: DERECHA - w, y: y + 4.0, w, h: 28.0 }, t, c, marcado);
    }

    fn pintar(&mut self) {
        self.zonas.clear();
        let tenue = self.d.tema.tenue;
        let todo = Zona { x: -1.0, y: -1.0, w: ANCHO + 2.0, h: self.alto + 2.0 };
        self.d.caja(todo, 0.0, self.d.tema.fondo);
        let mut y = 6.0;

        let titulo = if self.tecla_ocupada { textos::TECLA_OCUPADA } else { textos::TECLA };
        let f = self.seccion(&mut y, textos::S_SELECCION, &[titulo.t(), textos::LUPA.t(), textos::OSCURECER.t()]);
        let tecla = if self.esperando_tecla {
            textos::PULSAR_TECLA.t().to_string()
        } else if self.tecla_ocupada {
            textos::ELEGIR_OTRA_TECLA.t().to_string()
        } else {
            config::texto_tecla(self.cfg.mods, self.cfg.tecla).unwrap_or_else(|| "?".into())
        };
        self.boton_fila(f, 170.0, &tecla, Ctl::Tecla, self.esperando_tecla);
        self.interruptor(f + FILA, Ctl::Lupa, self.cfg.lupa);
        self.deslizador(f + 2.0 * FILA, Ctl::Oscurecer, true);

        let f = self.seccion(&mut y, textos::S_SONIDO, &[textos::SONIDO.t(), textos::VOLUMEN.t()]);
        let i = sonido::NOMBRES.iter().position(|n| *n == self.cfg.sonido);
        self.opciones(f, 58.0, &SONIDOS.map(|s| s.t()), Ctl::Sonido, i);
        self.deslizador(f + FILA, Ctl::Volumen, self.cfg.sonido != "ninguno");

        let filas = [textos::PORTAPAPELES, textos::CARPETA, textos::SUBCARPETAS, textos::NOMBRE, textos::EJEMPLO,
            textos::FORMATO, textos::CALIDAD_WEBP, textos::CALIDAD_JXL].map(|f| f.t());
        let f = self.seccion(&mut y, textos::S_DESPUES, &filas);
        self.interruptor(f, Ctl::Portapapeles, self.cfg.portapapeles);
        let f = f + FILA;
        let ruta = config::abreviar(&self.cfg.carpeta).replace("%USERPROFILE%\\", "");
        let z = Zona { x: 110.0, y: f, w: DERECHA - 110.0 - 130.0, h: FILA };
        self.d.texto(z, &ruta, Letra::Normal, tenue, Alineado::Derecha);
        self.boton_fila(f, 118.0, textos::CAMBIAR_CARPETA.t(), Ctl::Carpeta, false);
        let i = SUBCARPETAS.iter().position(|s| s.1 == self.cfg.subcarpeta);
        self.opciones(f + FILA, 76.0, &SUBCARPETAS.map(|s| s.0.t()), Ctl::Subcarpeta, i);
        let i = NOMBRES.iter().position(|n| n.1 == self.cfg.nombre);
        self.opciones(f + 2.0 * FILA, 76.0, &NOMBRES.map(|n| n.0.t()), Ctl::Nombre, i);
        let z = Zona { x: 150.0, y: f + 3.0 * FILA, w: DERECHA - 150.0, h: FILA };
        self.d.texto(z, &self.ejemplo, Letra::Normal, tenue, Alineado::Derecha);
        let y2 = f + 4.0 * FILA + 4.0;
        self.boton(Zona { x: DERECHA - 156.0, y: y2, w: 76.0, h: 28.0 }, "WebP", Ctl::Webp, self.cfg.webp);
        self.boton(Zona { x: DERECHA - 76.0, y: y2, w: 76.0, h: 28.0 }, "JPEG XL", Ctl::Jxl, self.cfg.jxl);
        self.deslizador(f + 5.0 * FILA, Ctl::CalidadWebp, self.cfg.webp);
        self.deslizador(f + 6.0 * FILA, Ctl::CalidadJxl, self.cfg.jxl);

        // La fila de la versión cuenta también cómo va la actualización
        let (fila, boton, destacar) = match ESTADO.with_borrow(|e| e.clone()) {
            Estado::Buscando => (textos::VERSION.con(VERSION), textos::BUSCANDO.t().to_string(), false),
            Estado::AlDia => (textos::AL_DIA.t().into(), textos::BUSCAR_ACTUALIZACIONES.t().into(), false),
            Estado::Hay(n) => (textos::DISPONIBLE.con(&n.version), textos::INSTALAR_VERSION.con(&n.version), true),
            Estado::Instalando | Estado::Reiniciar => (textos::VERSION.con(VERSION), textos::INSTALANDO.t().into(), false),
            Estado::Actualizado => (textos::INSTALADA.con(VERSION), textos::BUSCAR_ACTUALIZACIONES.t().into(), false),
            Estado::Reposo | Estado::Fallo { .. } => (textos::VERSION.con(VERSION), textos::BUSCAR_ACTUALIZACIONES.t().into(), false),
        };
        let general = [textos::IDIOMA.t(), textos::INICIO.t(), &fila, textos::INSTALAR.t()];
        let f = self.seccion(&mut y, textos::S_GENERAL, &general[..if self.instalada { 3 } else { 4 }]);
        self.opciones(f, 76.0, &["Español", "English"], Ctl::Idioma, Some(textos::ingles() as usize));
        self.interruptor(f + FILA, Ctl::Inicio, self.inicio);
        self.boton_fila(f + 2.0 * FILA, 170.0, &boton, Ctl::Actualizar, destacar);
        if !self.instalada {
            self.boton_fila(f + 3.0 * FILA, 130.0, textos::INSTALAR_CAPTURA.t(), Ctl::Instalar, false);
        }
    }

    fn repintar(&self) {
        unsafe { InvalidateRect(self.hwnd, null(), 0) };
    }

    // ---------- Valores ----------

    /// Valor actual y máximo de un deslizador.
    fn valor(&self, c: Ctl) -> (u32, u32) {
        match c {
            Ctl::Oscurecer => (self.cfg.oscurecer, 90),
            Ctl::Volumen => (self.cfg.volumen, 100),
            Ctl::CalidadWebp => (self.cfg.webp_calidad.round() as u32, 100),
            Ctl::CalidadJxl => (self.cfg.jxl_calidad.round() as u32, 100),
            _ => (0, 1),
        }
    }

    fn poner_valor(&mut self, c: Ctl, v: u32) {
        match c {
            Ctl::Oscurecer => self.cfg.oscurecer = v,
            Ctl::Volumen => self.cfg.volumen = v,
            Ctl::CalidadWebp => self.cfg.webp_calidad = v as f32,
            Ctl::CalidadJxl => self.cfg.jxl_calidad = v as f32,
            _ => {}
        }
    }

    fn guardar_valor(&mut self, c: Ctl) {
        let clave = match c {
            Ctl::Oscurecer => "oscurecer",
            Ctl::Volumen => "volumen",
            Ctl::CalidadWebp => "webp_calidad",
            Ctl::CalidadJxl => "jxl_calidad",
            _ => return,
        };
        self.fijar(clave, &self.valor(c).0.to_string());
        if c == Ctl::Volumen {
            sonido::tocar(&self.cfg.sonido, self.cfg.volumen);
        }
    }

    fn arrastrar(&mut self, c: Ctl, x: f32) {
        if let Some((z, _)) = self.zonas.iter().find(|z| z.1 == c) {
            let p = ((x - z.x - 8.0) / (z.w - 16.0)).clamp(0.0, 1.0);
            let max = self.valor(c).1;
            self.poner_valor(c, (p * max as f32).round() as u32);
            self.repintar();
        }
    }

    /// Escribe en config.txt y lo aplica al momento.
    fn fijar(&mut self, clave: &str, valor: &str) {
        crate::fijar(self.principal, clave, valor);
        self.cfg = crate::config();
        self.ejemplo = ejemplo(&self.cfg);
    }

    fn formatos(&mut self, webp: bool, jxl: bool) {
        let v = match (webp, jxl) {
            (true, true) => "webp, jxl",
            (true, false) => "webp",
            (false, true) => "jxl",
            _ => return, // siempre queda al menos uno
        };
        self.fijar("formatos", v);
    }

    fn activar(&mut self, c: Ctl) {
        self.tecla_ocupada = false;
        match c {
            Ctl::Tecla if self.esperando_tecla => self.cancelar_tecla(),
            Ctl::Tecla => {
                self.esperando_tecla = true;
                crate::soltar_tecla(self.principal);
            }
            Ctl::Lupa => self.fijar("lupa", if self.cfg.lupa { "no" } else { "si" }),
            Ctl::Portapapeles => self.fijar("portapapeles", if self.cfg.portapapeles { "no" } else { "si" }),
            Ctl::Sonido(i) => {
                self.fijar("sonido", sonido::NOMBRES[i]);
                sonido::tocar(&self.cfg.sonido, self.cfg.volumen);
            }
            Ctl::Subcarpeta(i) => self.fijar("subcarpeta", SUBCARPETAS[i].1),
            Ctl::Nombre(i) => self.fijar("nombre", NOMBRES[i].1),
            Ctl::Webp => self.formatos(!self.cfg.webp, self.cfg.jxl),
            Ctl::Jxl => self.formatos(self.cfg.webp, !self.cfg.jxl),
            Ctl::Inicio => {
                crate::alternar_inicio(self.principal);
                self.inicio = crate::inicia_con_windows();
            }
            Ctl::Idioma(i) => {
                self.fijar("idioma", ["es", "en"][i]);
                unsafe { SetWindowTextW(self.hwnd, ancho(textos::TITULO_AJUSTES.t()).as_ptr()) };
            }
            Ctl::Instalar => crate::instalar_aqui(self.principal),
            Ctl::Actualizar => actualizar(self.principal),
            _ => {}
        }
        self.repintar();
    }

    // ---------- Teclado ----------

    fn cancelar_tecla(&mut self) {
        if self.esperando_tecla {
            self.esperando_tecla = false;
            crate::aplicar_config(self.principal, false);
            self.repintar();
        }
    }

    fn tecla_elegida(&mut self, vk: u32) {
        let pulsada = |k: u16| unsafe { GetKeyState(k as i32) } < 0;
        let mut mods = 0;
        for (k, m) in [(VK_CONTROL, MOD_CONTROL), (VK_MENU, MOD_ALT), (VK_SHIFT, MOD_SHIFT), (VK_LWIN, MOD_WIN), (VK_RWIN, MOD_WIN)] {
            if pulsada(k) {
                mods |= m;
            }
        }
        if vk == VK_ESCAPE as u32 {
            return self.cancelar_tecla();
        }
        let Some(t) = config::texto_tecla(mods, vk) else { return };
        // Comprobar que está libre antes de guardarla
        const PRUEBA: i32 = 99;
        unsafe {
            if RegisterHotKey(self.principal, PRUEBA, mods | MOD_NOREPEAT, vk) == 0 {
                self.cancelar_tecla();
                self.tecla_ocupada = true;
                return self.repintar();
            }
            UnregisterHotKey(self.principal, PRUEBA);
        }
        self.esperando_tecla = false;
        self.fijar("tecla", &t);
        self.repintar();
    }

    /// Tab recorre los controles; las flechas mueven los deslizadores.
    /// Devuelve el control que hay que activar, si lo hay.
    fn navegar(&mut self, vk: u16) -> Option<Ctl> {
        let i = self.zonas.iter().position(|z| Some(z.1) == self.foco);
        let n = self.zonas.len();
        if n == 0 {
            return None; // aún no se ha pintado
        }
        match vk {
            VK_TAB => {
                let atras = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
                let s = match i {
                    Some(i) => (i + if atras { n - 1 } else { 1 }) % n,
                    None => if atras { n - 1 } else { 0 },
                };
                self.foco = Some(self.zonas[s].1);
                self.repintar();
            }
            VK_SPACE | VK_RETURN => return self.foco,
            VK_LEFT | VK_RIGHT => {
                let c = self.foco?;
                let (v, max) = self.valor(c);
                if max > 1 {
                    self.poner_valor(c, if vk == VK_LEFT { v.saturating_sub(5) } else { (v + 5).min(max) });
                    self.guardar_valor(c);
                    self.repintar();
                }
            }
            VK_ESCAPE => unsafe {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            },
            _ => {}
        }
        None
    }

    fn debajo(&self, x: f32, y: f32) -> Option<Ctl> {
        self.zonas.iter().find(|z| z.0.contiene(x, y)).map(|z| z.1)
    }
}

/// Cómo se llamaría una captura hecha ahora.
fn ejemplo(cfg: &Config) -> String {
    let n = config::expandir_patron(&cfg.nombre, "chrome");
    let n = match config::contador(&n) {
        Some((antes, cifras, despues)) => format!("{antes}{:0cifras$}{despues}", 1),
        None => n,
    };
    n + if cfg.webp { ".webp" } else { ".jxl" }
}

/// Avanza la actualización: busca, o instala la que ya se encontró.
pub fn actualizar(principal: HWND) {
    let nuevo = match ESTADO.with_borrow(|e| e.clone()) {
        Estado::Buscando | Estado::Instalando | Estado::Reiniciar => return,
        Estado::Hay(n) => {
            actualizar::instalar(principal, n);
            Estado::Instalando
        }
        _ => {
            actualizar::buscar(principal);
            Estado::Buscando
        }
    };
    estado_actualizacion(nuevo);
}

/// Datos de la ventana abierta, si la hay.
fn abierta() -> Option<*mut Ajustes> {
    let v = VENTANA.get();
    let p = if v.is_null() { null_mut() } else { unsafe { GetWindowLongPtrW(v, GWLP_USERDATA) as *mut Ajustes } };
    (!p.is_null()).then_some(p)
}

/// Vuelve a leer los ajustes tras un cambio hecho fuera de la ventana.
pub fn refrescar() {
    if let Some(p) = abierta() {
        unsafe {
            (*p).cfg = crate::config();
            (*p).ejemplo = ejemplo(&(*p).cfg);
            (*p).inicio = crate::inicia_con_windows();
            SetWindowTextW((*p).hwnd, ancho(textos::TITULO_AJUSTES.t()).as_ptr());
            (*p).repintar();
        }
    }
}

/// Abre los ajustes esperando ya la tecla nueva.
pub fn pedir_tecla(principal: HWND) {
    abrir(principal);
    if let Some(p) = abierta() {
        unsafe {
            if !(*p).esperando_tecla {
                (*p).activar(Ctl::Tecla);
            }
        }
    }
}

/// Activa un control. El diálogo de carpeta procesa mensajes mientras está abierto,
/// así que no puede haber ninguna referencia viva a `Ajustes` durante su llamada.
unsafe fn activar(p: *mut Ajustes, c: Ctl) {
    if c == Ctl::Carpeta {
        crate::cambiar_carpeta((*p).principal, (*p).hwnd);
    } else {
        (*p).activar(c);
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ajustes;
    if p.is_null() {
        return DefWindowProcW(hwnd, msg, w, l);
    }
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            (*p).pintar();
            (*p).d.volcar(hwnd);
        }
        WM_MOUSEMOVE => {
            let (x, y) = (*p).d.punto(l);
            if let Some(c) = (*p).arrastre {
                (*p).arrastrar(c, x);
            } else {
                let c = (*p).debajo(x, y);
                if c != (*p).encima {
                    (*p).encima = c;
                    (*p).repintar();
                }
                let mut t: TRACKMOUSEEVENT = std::mem::zeroed();
                t.cbSize = size_of::<TRACKMOUSEEVENT>() as u32;
                t.dwFlags = TME_LEAVE;
                t.hwndTrack = hwnd;
                TrackMouseEvent(&mut t);
            }
        }
        WM_MOUSELEAVE => {
            (*p).encima = None;
            (*p).repintar();
        }
        WM_LBUTTONDOWN => {
            let (x, y) = (*p).d.punto(l);
            (*p).foco = None;
            let c = (*p).debajo(x, y);
            if c != Some(Ctl::Tecla) {
                (*p).cancelar_tecla();
            }
            match c {
                Some(c) if (*p).valor(c).1 > 1 => {
                    (*p).arrastre = Some(c);
                    SetCapture(hwnd);
                    (*p).arrastrar(c, x);
                }
                Some(c) => activar(p, c),
                None => (*p).repintar(),
            }
        }
        // También si otra ventana se queda el ratón a mitad de arrastre
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            if let Some(c) = (*p).arrastre.take() {
                ReleaseCapture();
                (*p).guardar_valor(c);
                (*p).repintar();
            }
        }
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
            let baja = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            if (*p).esperando_tecla {
                // Impr Pant solo avisa al soltarla
                if baja || w == VK_SNAPSHOT as usize {
                    (*p).tecla_elegida(w as u32);
                }
                return 0;
            }
            if msg == WM_KEYDOWN {
                if let Some(c) = (*p).navegar(w as u16) {
                    activar(p, c);
                }
                return 0;
            }
            return DefWindowProcW(hwnd, msg, w, l);
        }
        WM_KILLFOCUS => (*p).cancelar_tecla(),
        WM_DESTROY => {
            (*p).cancelar_tecla();
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            VENTANA.set(null_mut());
            drop(Box::from_raw(p));
        }
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}

/// Entrega las teclas sin pasar por TranslateMessage, que haría sonar el aviso de Windows.
pub fn tecla(m: &MSG) -> bool {
    let v = VENTANA.get();
    if v.is_null() || m.hwnd != v || !(WM_KEYFIRST..=WM_KEYLAST).contains(&m.message) {
        return false;
    }
    unsafe { DispatchMessageW(m) };
    true
}

pub fn estado_actualizacion(e: Estado) {
    ESTADO.set(e);
    if !VENTANA.get().is_null() {
        unsafe { InvalidateRect(VENTANA.get(), null(), 0) };
    }
}

pub fn abrir(principal: HWND) {
    unsafe {
        if !VENTANA.get().is_null() {
            ShowWindow(VENTANA.get(), SW_RESTORE);
            SetForegroundWindow(VENTANA.get());
            return;
        }
        let clase = ancho(CLASE);
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = instancia();
        wc.lpszClassName = clase.as_ptr();
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hIcon = crate::icono(GetSystemMetrics(SM_CXICON));
        RegisterClassW(&wc); // si ya existe, falla sin consecuencias

        // En el monitor donde está el cursor, encogida si no cabe
        let (area, dpi) = monitor();
        let estilo = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut borde: RECT = std::mem::zeroed();
        AdjustWindowRectExForDpi(&mut borde, estilo, 0, 0, dpi);
        let (bw, bh) = (borde.right - borde.left, borde.bottom - borde.top);
        let instalada = instalar::instalada();
        let alto = if instalada { ALTO } else { ALTO + FILA };
        let escala = (dpi as f32 / 96.0).min((area.bottom - area.top - bh) as f32 / alto);
        let Some(d) = Dibujo::nuevo(ANCHO, alto, escala) else { return };
        let (w, h) = (d.lienzo.w, d.lienzo.h);
        let x = area.left + (area.right - area.left - w - bw) / 2;
        let y = area.top + (area.bottom - area.top - h - bh) / 2;
        let hwnd = CreateWindowExW(0, clase.as_ptr(), ancho(textos::TITULO_AJUSTES.t()).as_ptr(), estilo, x, y, w + bw, h + bh,
            null_mut(), null_mut(), instancia(), null());
        if hwnd.is_null() {
            return;
        }
        d.marco(hwnd);
        let a = Box::new(Ajustes {
            hwnd, principal, d,
            cfg: crate::config(),
            ejemplo: ejemplo(&crate::config()),
            inicio: crate::inicia_con_windows(),
            instalada, alto,
            zonas: Vec::new(),
            encima: None, arrastre: None, foco: None,
            esperando_tecla: false, tecla_ocupada: false,
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(a) as isize);
        VENTANA.set(hwnd);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
    }
}

// ---------- Diálogo de carpeta (IFileOpenDialog) ----------

pub type Obj = *mut core::ffi::c_void;

/// Método `n` de la tabla virtual de un objeto COM.
pub unsafe fn metodo(o: Obj, n: usize) -> *const core::ffi::c_void {
    *(*(o as *const *const *const core::ffi::c_void)).add(n)
}

pub fn elegir_carpeta(hwnd: HWND) -> Option<String> {
    const CLSID: GUID = GUID::from_u128(0xDC1C5A9C_E88A_4DDE_A5A1_60F82A20AEF7);
    const IID: GUID = GUID::from_u128(0xD57C7288_D4AD_4768_BE02_9D969532D960);
    const SOLO_CARPETAS: u32 = 0x20 | 0x40; // FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM
    const RUTA_DE_DISCO: u32 = 0x8005_8000; // SIGDN_FILESYSPATH
    use std::mem::transmute as como;
    type Soltar = unsafe extern "system" fn(Obj) -> u32;
    unsafe {
        let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let mut d: Obj = null_mut();
        let mut ruta = None;
        if CoCreateInstance(&CLSID, null_mut(), CLSCTX_INPROC_SERVER, &IID, &mut d) >= 0 {
            como::<_, unsafe extern "system" fn(Obj, u32) -> i32>(metodo(d, 9))(d, SOLO_CARPETAS);
            type Texto = unsafe extern "system" fn(Obj, *const u16) -> i32;
            como::<_, Texto>(metodo(d, 17))(d, ancho(textos::DIALOGO_CARPETA.t()).as_ptr()); // SetTitle
            como::<_, Texto>(metodo(d, 18))(d, ancho(textos::ELEGIR_CARPETA.t()).as_ptr()); // SetOkButtonLabel
            let mut item: Obj = null_mut();
            if como::<_, unsafe extern "system" fn(Obj, HWND) -> i32>(metodo(d, 3))(d, hwnd) >= 0
                && como::<_, unsafe extern "system" fn(Obj, *mut Obj) -> i32>(metodo(d, 20))(d, &mut item) >= 0
            {
                let mut t: *mut u16 = null_mut();
                if como::<_, unsafe extern "system" fn(Obj, u32, *mut *mut u16) -> i32>(metodo(item, 5))(item, RUTA_DE_DISCO, &mut t) >= 0 {
                    let n = (0..).take_while(|i| *t.add(*i) != 0).count();
                    ruta = Some(String::from_utf16_lossy(std::slice::from_raw_parts(t, n)));
                    CoTaskMemFree(t as _);
                }
                como::<_, Soltar>(metodo(item, 2))(item);
            }
            como::<_, Soltar>(metodo(d, 2))(d);
        }
        if com {
            CoUninitialize();
        }
        ruta
    }
}
