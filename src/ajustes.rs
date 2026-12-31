//! Ventana de ajustes. Se dibuja entera en un `Lienzo`; cada control que se pinta
//! apunta su zona en `zonas`, y con eso se resuelven el ratón y el teclado.
//! Para añadir un ajuste: una variante en `Ctl`, una fila en `pintar` y su caso en `activar`.

use crate::actualizar::{self, Estado, VERSION};
use crate::config::{self, Config};
use crate::pantalla::Lienzo;
use crate::{ancho, avisar, instalar, instancia, sonido};
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASE: &str = "CapturaAjustes";
// Medidas a escala 100 %
const ANCHO: f32 = 460.0;
const ALTO: f32 = 730.0;
const MARGEN: f32 = 20.0;
const FILA: f32 = 40.0;
const DERECHA: f32 = ANCHO - MARGEN - 14.0;

const SUBCARPETAS: [(&str, &str); 3] = [("Por mes", "%y-%mo"), ("Por día", "%y-%mo\\%d"), ("Ninguna", "")];
/// Todos menos el último empiezan por la fecha: por orden alfabético quedan por orden de captura.
const NOMBRES: [(&str, &str); 4] = [
    ("Fecha", "%y-%mo-%d %h.%mi.%s"),
    ("Programa", "%y-%mo-%d %h.%mi.%s %pn"),
    ("Número", "%y-%mo-%d %i{3}"),
    ("Azar", "%ra{10}"),
];
const SONIDOS: [&str; 5] = ["Ninguno", "Piedra", "Clic", "Gota", "Vidrio"];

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
    Carpeta,
    Subcarpeta(usize),
    Nombre(usize),
    Webp,
    Jxl,
    CalidadWebp,
    CalidadJxl,
    Inicio,
    Actualizar,
    Instalar,
}

/// Colores 0xRRGGBB
struct Tema {
    fondo: u32,
    tarjeta: u32,
    control: u32,
    encima: u32,
    texto: u32,
    tenue: u32,
    acento: u32,
    sobre_acento: u32,
}

const OSCURO: Tema = Tema {
    fondo: 0x18181B, tarjeta: 0x222226, control: 0x34343A, encima: 0x404048,
    texto: 0xF2F2F4, tenue: 0x9C9CA6, acento: 0x4DA8FF, sobre_acento: 0x0B1B2B,
};
const CLARO: Tema = Tema {
    fondo: 0xF4F4F6, tarjeta: 0xFFFFFF, control: 0xE6E6EA, encima: 0xDADAE0,
    texto: 0x1C1C20, tenue: 0x62626C, acento: 0x0A6FD6, sobre_acento: 0xFFFFFF,
};

#[derive(Clone, Copy)]
struct Zona {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Zona {
    fn contiene(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

struct Ajustes {
    hwnd: HWND,
    principal: HWND,
    lienzo: Lienzo,
    escala: f32,
    tema: &'static Tema,
    fuentes: [HFONT; 2], // normal, pequeña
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

enum Alineado {
    Izquierda,
    Centro,
    Derecha,
}

impl Ajustes {
    // ---------- Dibujo ----------

    /// Rectángulo de esquinas redondeadas con bordes suavizados.
    fn caja(&mut self, z: Zona, radio: f32, color: u32) {
        let e = self.escala;
        let (x0, y0, x1, y1) = (z.x * e, z.y * e, (z.x + z.w) * e, (z.y + z.h) * e);
        let (cx, cy, mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0, (y1 - y0) / 2.0);
        let r = (radio * e).min(mx).min(my);
        let c = [color as u8, (color >> 8) as u8, (color >> 16) as u8];
        let (w, h) = (self.lienzo.w, self.lienzo.h);
        let px = self.lienzo.pixeles();
        for y in (y0.floor() as i32).max(0)..(y1.ceil() as i32).min(h) {
            for x in (x0.floor() as i32).max(0)..(x1.ceil() as i32).min(w) {
                let dx = (x as f32 + 0.5 - cx).abs() - (mx - r);
                let dy = (y as f32 + 0.5 - cy).abs() - (my - r);
                let d = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
                let a = (0.5 - d).clamp(0.0, 1.0);
                let i = (y * w + x) as usize * 4;
                for k in 0..3 {
                    px[i + k] = (px[i + k] as f32 + (c[k] as f32 - px[i + k] as f32) * a + 0.5) as u8;
                }
            }
        }
    }

    fn texto(&self, z: Zona, t: &str, pequena: bool, color: u32, al: Alineado) {
        let e = self.escala;
        let mut r = RECT {
            left: (z.x * e) as i32, top: (z.y * e) as i32,
            right: ((z.x + z.w) * e) as i32, bottom: ((z.y + z.h) * e) as i32,
        };
        let f = match al {
            Alineado::Izquierda => DT_LEFT,
            Alineado::Centro => DT_CENTER,
            Alineado::Derecha => DT_RIGHT,
        } | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
        if t.is_empty() {
            return; // DrawTextW falla con un texto vacío y DT_END_ELLIPSIS
        }
        let t: Vec<u16> = t.encode_utf16().collect();
        unsafe {
            let dc = self.lienzo.dc;
            let previa = SelectObject(dc, self.fuentes[pequena as usize]);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, bgr(color));
            DrawTextW(dc, t.as_ptr(), t.len() as i32, &mut r, f);
            SelectObject(dc, previa);
        }
    }

    fn zona(&mut self, z: Zona, c: Ctl) {
        if self.foco == Some(c) {
            let g = Zona { x: z.x - 3.0, y: z.y - 3.0, w: z.w + 6.0, h: z.h + 6.0 };
            self.caja(g, 9.0, self.tema.acento);
            let g = Zona { x: z.x - 1.5, y: z.y - 1.5, w: z.w + 3.0, h: z.h + 3.0 };
            self.caja(g, 7.5, self.tema.tarjeta);
        }
        self.zonas.push((z, c));
    }

    fn boton(&mut self, z: Zona, t: &str, c: Ctl, marcado: bool) {
        self.zona(z, c);
        let tema = self.tema;
        let (fondo, color) = match (marcado, self.encima == Some(c)) {
            (true, _) => (tema.acento, tema.sobre_acento),
            (false, true) => (tema.encima, tema.texto),
            _ => (tema.control, tema.texto),
        };
        self.caja(z, 6.0, fondo);
        self.texto(z, t, false, color, Alineado::Centro);
    }

    fn interruptor(&mut self, y: f32, c: Ctl, activo: bool) {
        let z = Zona { x: DERECHA - 40.0, y: y + 9.0, w: 40.0, h: 22.0 };
        self.zona(z, c);
        let t = self.tema;
        let fondo = if activo { t.acento } else if self.encima == Some(c) { t.encima } else { t.control };
        self.caja(z, 11.0, fondo);
        let x = if activo { z.x + 21.0 } else { z.x + 3.0 };
        let bola = if activo { t.sobre_acento } else { t.tenue };
        self.caja(Zona { x, y: z.y + 3.0, w: 16.0, h: 16.0 }, 8.0, bola);
    }

    fn deslizador(&mut self, y: f32, c: Ctl, activo: bool) {
        let (v, max) = self.valor(c);
        let t = self.tema;
        let z = Zona { x: DERECHA - 220.0, y: y + 8.0, w: 180.0, h: 24.0 };
        if activo {
            self.zona(z, c);
        }
        let color = if activo { t.acento } else { t.encima };
        let p = v as f32 / max as f32 * (z.w - 16.0);
        self.caja(Zona { x: z.x, y: y + 18.0, w: z.w, h: 4.0 }, 2.0, t.control);
        self.caja(Zona { x: z.x, y: y + 18.0, w: p + 8.0, h: 4.0 }, 2.0, color);
        self.caja(Zona { x: z.x + p, y: y + 12.0, w: 16.0, h: 16.0 }, 8.0, color);
        let n = Zona { x: DERECHA - 36.0, y, w: 36.0, h: FILA };
        self.texto(n, &v.to_string(), false, if activo { t.texto } else { t.tenue }, Alineado::Derecha);
    }

    /// Varias opciones excluyentes en una fila.
    fn opciones(&mut self, y: f32, w: f32, nombres: &[&str], c: fn(usize) -> Ctl, elegida: Option<usize>) {
        let x = DERECHA - w * nombres.len() as f32 - 4.0 * (nombres.len() - 1) as f32;
        for (i, n) in nombres.iter().enumerate() {
            let z = Zona { x: x + i as f32 * (w + 4.0), y: y + 6.0, w, h: 28.0 };
            self.boton(z, n, c(i), elegida == Some(i));
        }
    }

    fn seccion(&mut self, y: &mut f32, titulo: &str, filas: &[&str]) -> f32 {
        let (x, w) = (MARGEN, ANCHO - 2.0 * MARGEN);
        self.texto(Zona { x: x + 2.0, y: *y, w, h: 26.0 }, titulo, true, self.tema.tenue, Alineado::Izquierda);
        let ini = *y + 28.0;
        self.caja(Zona { x, y: ini, w, h: FILA * filas.len() as f32 }, 10.0, self.tema.tarjeta);
        for (i, f) in filas.iter().enumerate() {
            let fy = ini + FILA * i as f32;
            self.texto(Zona { x: x + 14.0, y: fy, w: 170.0, h: FILA }, f, false, self.tema.texto, Alineado::Izquierda);
            if i > 0 {
                self.caja(Zona { x: x + 14.0, y: fy, w: w - 28.0, h: 1.0 }, 0.0, self.tema.fondo);
            }
        }
        *y = ini + FILA * filas.len() as f32 + 10.0;
        ini
    }

    fn pintar(&mut self) {
        self.zonas.clear();
        let todo = Zona { x: -1.0, y: -1.0, w: ANCHO + 2.0, h: self.alto + 2.0 };
        self.caja(todo, 0.0, self.tema.fondo);
        let mut y = 8.0;

        let f = self.seccion(&mut y, "Selección", &["Tecla", "Lupa", "Oscurecer la pantalla"]);
        let tecla = if self.esperando_tecla {
            "Pulsa la combinación…".to_string()
        } else if self.tecla_ocupada {
            "Esa ya está en uso".to_string()
        } else {
            config::texto_tecla(self.cfg.mods, self.cfg.tecla).unwrap_or_else(|| "Personalizada".into())
        };
        let z = Zona { x: DERECHA - 170.0, y: f + 6.0, w: 170.0, h: 28.0 };
        self.boton(z, &tecla, Ctl::Tecla, self.esperando_tecla);
        self.interruptor(f + FILA, Ctl::Lupa, self.cfg.lupa);
        self.deslizador(f + 2.0 * FILA, Ctl::Oscurecer, true);

        let f = self.seccion(&mut y, "Sonido", &["Al capturar", "Volumen"]);
        let i = sonido::NOMBRES.iter().position(|n| *n == self.cfg.sonido);
        self.opciones(f, 58.0, &SONIDOS, Ctl::Sonido, i);
        self.deslizador(f + FILA, Ctl::Volumen, self.cfg.sonido != "ninguno");

        let filas = ["Carpeta", "Subcarpetas", "Nombre", "Ejemplo", "Formatos", "Calidad WebP", "Calidad JPEG XL"];
        let f = self.seccion(&mut y, "Archivos", &filas);
        let ruta = config::abreviar(&self.cfg.carpeta).replace("%USERPROFILE%\\", "");
        let z = Zona { x: 104.0, y: f, w: DERECHA - 104.0 - 90.0, h: FILA };
        self.texto(z, &ruta, false, self.tema.tenue, Alineado::Derecha);
        self.boton(Zona { x: DERECHA - 78.0, y: f + 6.0, w: 78.0, h: 28.0 }, "Cambiar", Ctl::Carpeta, false);
        let i = SUBCARPETAS.iter().position(|s| s.1 == self.cfg.subcarpeta);
        self.opciones(f + FILA, 76.0, &SUBCARPETAS.map(|s| s.0), Ctl::Subcarpeta, i);
        let i = NOMBRES.iter().position(|n| n.1 == self.cfg.nombre);
        self.opciones(f + 2.0 * FILA, 76.0, &NOMBRES.map(|n| n.0), Ctl::Nombre, i);
        let z = Zona { x: 104.0, y: f + 3.0 * FILA, w: DERECHA - 104.0, h: FILA };
        self.texto(z, &self.ejemplo, false, self.tema.tenue, Alineado::Derecha);
        let y2 = f + 4.0 * FILA + 6.0;
        self.boton(Zona { x: DERECHA - 156.0, y: y2, w: 76.0, h: 28.0 }, "WebP", Ctl::Webp, self.cfg.webp);
        self.boton(Zona { x: DERECHA - 76.0, y: y2, w: 76.0, h: 28.0 }, "JPEG XL", Ctl::Jxl, self.cfg.jxl);
        self.deslizador(f + 5.0 * FILA, Ctl::CalidadWebp, self.cfg.webp);
        self.deslizador(f + 6.0 * FILA, Ctl::CalidadJxl, self.cfg.jxl);

        let version = format!("Versión {VERSION}");
        let general = ["Iniciar con Windows", &version, "Instalar en este PC"];
        let f = self.seccion(&mut y, "General", &general[..if self.instalada { 2 } else { 3 }]);
        self.interruptor(f, Ctl::Inicio, self.inicio);
        let (nota, boton, destacar) = match ESTADO.with_borrow(|e| e.clone()) {
            Estado::Reposo => (String::new(), "Buscar actualizaciones".to_string(), false),
            Estado::Buscando => (String::new(), "Buscando…".into(), false),
            Estado::AlDia => ("Estás al día".into(), "Buscar de nuevo".into(), false),
            Estado::Hay(n) => ("Hay una nueva".into(), format!("Instalar {}", n.version), true),
            Estado::Instalando | Estado::Reiniciar => (String::new(), "Instalando…".into(), false),
            Estado::Actualizado => ("Actualizada".into(), "Buscar de nuevo".into(), false),
            Estado::Error(e) => (e, "Reintentar".into(), false),
        };
        let w = if nota.is_empty() { 170.0 } else { 120.0 };
        let y2 = f + FILA;
        self.boton(Zona { x: DERECHA - w, y: y2 + 6.0, w, h: 28.0 }, &boton, Ctl::Actualizar, destacar);
        let z = Zona { x: 134.0, y: y2, w: DERECHA - 134.0 - w - 10.0, h: FILA };
        self.texto(z, &nota, true, self.tema.tenue, Alineado::Derecha);
        if !self.instalada {
            let z = Zona { x: DERECHA - 120.0, y: y2 + FILA + 6.0, w: 120.0, h: 28.0 };
            self.boton(z, "Instalar", Ctl::Instalar, false);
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
        if let Err(e) = config::guardar_clave(clave, valor) {
            avisar(self.principal, &format!("No se pudo guardar config.txt: {e}"));
        }
        crate::aplicar_config(self.principal);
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
            Ctl::Instalar => match instalar::instalar() {
                // La copia instalada ya está arrancando: esta se cierra
                Ok(()) => unsafe {
                    PostMessageW(self.principal, WM_COMMAND, crate::M_SALIR, 0);
                },
                Err(e) => avisar(self.principal, &format!("No se pudo instalar: {e}")),
            },
            Ctl::Actualizar => {
                let nuevo = match ESTADO.with_borrow(|e| e.clone()) {
                    Estado::Buscando | Estado::Instalando | Estado::Reiniciar => return,
                    Estado::Hay(n) => {
                        actualizar::instalar(self.principal, n);
                        Estado::Instalando
                    }
                    _ => {
                        actualizar::buscar(self.principal);
                        Estado::Buscando
                    }
                };
                ESTADO.set(nuevo);
            }
            _ => {}
        }
        self.repintar();
    }

    // ---------- Teclado ----------

    fn cancelar_tecla(&mut self) {
        if self.esperando_tecla {
            self.esperando_tecla = false;
            crate::aplicar_config(self.principal);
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

    fn punto(&self, l: LPARAM) -> (f32, f32) {
        ((l & 0xFFFF) as i16 as f32 / self.escala, ((l >> 16) & 0xFFFF) as i16 as f32 / self.escala)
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

fn bgr(c: u32) -> COLORREF {
    (c & 0xFF) << 16 | c & 0xFF00 | c >> 16
}

/// Activa un control. El diálogo de carpeta procesa mensajes mientras está abierto,
/// así que no puede haber ninguna referencia viva a `Ajustes` durante su llamada.
unsafe fn activar(p: *mut Ajustes, c: Ctl) {
    if c == Ctl::Carpeta {
        let hwnd = (*p).hwnd;
        let elegida = elegir_carpeta(hwnd);
        // La ventana pudo cerrarse mientras tanto
        if let (Some(r), true) = (elegida, VENTANA.get() == hwnd) {
            (*p).fijar("carpeta", &config::abreviar(&r));
            (*p).repintar();
        }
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
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            let li = &(*p).lienzo;
            BitBlt(dc, 0, 0, li.w, li.h, li.dc, 0, 0, SRCCOPY);
            EndPaint(hwnd, &ps);
        }
        WM_MOUSEMOVE => {
            let (x, y) = (*p).punto(l);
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
            let (x, y) = (*p).punto(l);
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
        WM_LBUTTONUP => {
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
            let a = Box::from_raw(p);
            for f in a.fuentes {
                DeleteObject(f);
            }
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

fn tema_oscuro() -> bool {
    // Para ver el otro tema sin cambiar Windows
    if let Ok(t) = std::env::var("CAPTURA_TEMA") {
        return t != "claro";
    }
    let (mut v, mut t) = (1u32, 4u32);
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER,
            ancho("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize").as_ptr(),
            ancho("AppsUseLightTheme").as_ptr(), RRF_RT_REG_DWORD, null_mut(), &mut v as *mut _ as _, &mut t);
    }
    v == 0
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
        let mut c: POINT = std::mem::zeroed();
        GetCursorPos(&mut c);
        let monitor = MonitorFromPoint(c, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(monitor, &mut mi);
        let (mut dpi, mut dpi_y) = (96, 96);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        let area = mi.rcWork;
        let estilo = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut borde: RECT = std::mem::zeroed();
        AdjustWindowRectExForDpi(&mut borde, estilo, 0, 0, dpi);
        let (bw, bh) = (borde.right - borde.left, borde.bottom - borde.top);
        let instalada = instalar::instalada();
        let alto = if instalada { ALTO } else { ALTO + FILA };
        let escala = (dpi as f32 / 96.0).min((area.bottom - area.top - bh) as f32 / alto);
        let (w, h) = ((ANCHO * escala) as i32, (alto * escala) as i32);
        let Some(lienzo) = Lienzo::nuevo(w, h) else { return };
        let x = area.left + (area.right - area.left - w - bw) / 2;
        let y = area.top + (area.bottom - area.top - h - bh) / 2;
        let hwnd = CreateWindowExW(0, clase.as_ptr(), ancho("Captura").as_ptr(), estilo, x, y, w + bw, h + bh,
            null_mut(), null_mut(), instancia(), null());
        if hwnd.is_null() {
            return;
        }
        let oscuro = tema_oscuro();
        let tema = if oscuro { &OSCURO } else { &CLARO };
        let (o, c) = (oscuro as BOOL, bgr(tema.fondo));
        DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, &o as *const _ as _, 4);
        DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR as u32, &c as *const _ as _, 4);
        let letra = |tam: f32, peso: u32| {
            CreateFontW(-(tam * escala).round() as i32, 0, 0, 0, peso as i32, 0, 0, 0, DEFAULT_CHARSET as u32,
                0, 0, CLEARTYPE_QUALITY as u32, 0, ancho("Segoe UI").as_ptr())
        };
        let a = Box::new(Ajustes {
            hwnd, principal, lienzo, escala, tema,
            fuentes: [letra(13.0, FW_NORMAL), letra(12.0, FW_SEMIBOLD)],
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

fn elegir_carpeta(hwnd: HWND) -> Option<String> {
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
