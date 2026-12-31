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
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, InvalidateRect};
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASE: &str = "CapturaAjustes";
// Medidas a escala 100 %
const ANCHO: f32 = 540.0;
const MARGEN: f32 = 24.0;
const DERECHA: f32 = ANCHO - MARGEN;
// La grilla: categoría en MARGEN, nombre del ajuste en EJE y su control de CONTROL a DERECHA.
// Todos los controles ocupan la columna entera, para que empiecen y acaben en la misma línea.
const EJE: f32 = 164.0;
const CONTROL: f32 = 328.0;
const FILA: f32 = 32.0;
/// Entre categorías, con una línea en medio.
const HUECO: f32 = 24.0;
const ALTO: f32 = 708.0;

const SUBCARPETAS: [(Texto, &str); 3] =
    [(textos::CADA_MES, "%y-%mo"), (textos::CADA_DIA, "%y-%mo\\%d"), (textos::NINGUNA, "")];
/// Todos menos el último empiezan por la fecha: por orden alfabético quedan por orden de captura.
const NOMBRES: [(Texto, &str); 4] = [
    (textos::POR_FECHA, "%y-%mo-%d %h.%mi.%s"),
    (textos::POR_PROGRAMA, "%y-%mo-%d %h.%mi.%s %pn"),
    (textos::POR_NUMERO, "%y-%mo-%d %i{3}"),
    (textos::AL_AZAR, "%ra{10}"),
];
/// Con (WebP, JPEG XL).
const FORMATOS: [(Texto, (bool, bool)); 3] =
    [(textos::F_WEBP, (true, false)), (textos::F_JXL, (false, true)), (textos::F_AMBOS, (true, true))];
/// Icono de Segoe Fluent Icons.
const FLECHA: &str = "\u{E70D}";
const IDIOMAS: [&str; 2] = ["Español", "English"];
/// Ancho del tirador de los deslizadores.
const TIRADOR: f32 = 4.0;
/// En el orden de `sonido::NOMBRES`.
const SONIDOS: [Texto; 7] = [textos::NINGUNO, textos::OBTURADOR, textos::INTERRUPTOR, textos::MADERA, textos::PIEDRA, textos::GOTA, textos::VIDRIO];

thread_local! {
    static VENTANA: Cell<HWND> = const { Cell::new(null_mut()) };
    static ESTADO: RefCell<Estado> = const { RefCell::new(Estado::Reposo) };
}

#[derive(Clone, Copy, PartialEq)]
enum Ctl {
    Tecla,
    Lupa,
    Oscurecer,
    Sonido,
    Volumen,
    Portapapeles,
    Carpeta,
    Subcarpeta,
    Nombre,
    Formato,
    CalidadWebp,
    CalidadJxl,
    Idioma,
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

    /// Apunta dónde está un control y, si tiene el foco del teclado, lo rodea.
    fn zona(&mut self, z: Zona, c: Ctl) {
        if self.foco == Some(c) {
            let g = Zona { x: z.x - 4.0, y: z.y - 4.0, w: z.w + 8.0, h: z.h + 8.0 };
            self.d.caja(g, 6.0, self.d.tema.texto);
            let g = Zona { x: z.x - 2.0, y: z.y - 2.0, w: z.w + 4.0, h: z.h + 4.0 };
            self.d.caja(g, 5.0, self.d.tema.fondo);
        }
        self.zonas.push((z, c));
    }

    fn columna(y: f32) -> Zona {
        Zona { x: CONTROL, y: y + 2.0, w: DERECHA - CONTROL, h: FILA - 4.0 }
    }

    fn boton(&mut self, y: f32, t: &str, c: Ctl, destacado: bool) {
        let z = Self::columna(y);
        self.zona(z, c);
        self.d.boton(z, t, destacado, self.encima == Some(c));
    }

    /// Muestra el valor elegido; al pulsarlo se abre un menú o un diálogo de Windows.
    fn campo(&mut self, y: f32, t: &str, icono: &str, c: Ctl) {
        let (tema, z) = (self.d.tema, Self::columna(y));
        self.zona(z, c);
        self.d.control(z, 4.0, if self.encima == Some(c) { tema.encima } else { tema.control }, tema.borde);
        self.d.texto(Zona { x: z.x + 11.0, w: z.w - 40.0, ..z }, t, Letra::Normal, tema.texto, Alineado::Izquierda);
        self.d.texto(Zona { x: z.x + z.w - 27.0, w: 16.0, ..z }, icono, Letra::Icono, tema.tenue, Alineado::Centro);
    }

    fn interruptor(&mut self, y: f32, c: Ctl, si: bool) {
        let (tema, z) = (self.d.tema, Self::columna(y));
        self.zona(z, c);
        let p = Zona { x: CONTROL, y: y + (FILA - 20.0) / 2.0, w: 40.0, h: 20.0 };
        let (color, x) = if si {
            self.d.caja(p, 10.0, tema.acento);
            (tema.sobre_acento, p.x + 24.0)
        } else {
            self.d.control(p, 10.0, if self.encima == Some(c) { tema.encima } else { tema.control }, tema.linea);
            (tema.tenue, p.x + 4.0)
        };
        self.d.caja(Zona { x, y: p.y + 4.0, w: 12.0, h: 12.0 }, 6.0, color);
        let t = if si { textos::SI } else { textos::NO };
        self.d.texto(Zona { x: CONTROL + 50.0, w: 60.0, ..z }, t.t(), Letra::Normal, tema.texto, Alineado::Izquierda);
    }

    fn deslizador(&mut self, y: f32, c: Ctl, activo: bool) {
        let ((v, max), t) = (self.valor(c), self.d.tema);
        let z = Zona { w: DERECHA - CONTROL - 36.0, ..Self::columna(y) };
        if activo {
            self.zona(z, c);
        }
        let (x, medio, p) = (z.x, y + FILA / 2.0, v as f32 / max as f32 * (z.w - TIRADOR));
        self.d.caja(Zona { x, y: medio - 1.0, w: z.w, h: 2.0 }, 1.0, if activo { t.linea } else { t.borde });
        if activo {
            self.d.caja(Zona { x, y: medio - 1.0, w: p, h: 2.0 }, 1.0, t.acento);
        }
        let tirador = Zona { x: x + p, y: medio - 8.0, w: TIRADOR, h: 16.0 };
        // Un hueco a los lados lo separa de la línea
        self.d.caja(Zona { x: tirador.x - 2.0, w: TIRADOR + 4.0, ..tirador }, 0.0, t.fondo);
        self.d.caja(tirador, 2.0, if activo { t.acento } else { t.borde });
        let n = Zona { x: DERECHA - 32.0, y, w: 32.0, h: FILA };
        self.d.texto(n, &v.to_string(), Letra::Normal, if activo { t.texto } else { t.linea }, Alineado::Derecha);
    }

    /// Línea y nombre de la categoría, a la altura de su primera fila. Avanza `y` hasta esa fila.
    fn categoria(&mut self, y: &mut f32, t: Texto) {
        let tema = self.d.tema;
        let g = 1.0f32.max(self.d.escala.round()) / self.d.escala;
        self.d.caja(Zona { x: MARGEN, y: *y + HUECO / 2.0, w: DERECHA - MARGEN, h: g }, 0.0, tema.separador);
        *y += HUECO;
        self.d.texto(Zona { x: MARGEN, y: *y, w: EJE - MARGEN - 12.0, h: FILA }, t.t(), Letra::Titulo, tema.texto, Alineado::Izquierda);
    }

    fn nombre(&self, y: f32, t: &str, activo: bool) {
        let c = if activo { self.d.tema.texto } else { self.d.tema.linea };
        self.d.texto(Zona { x: EJE, y, w: CONTROL - EJE - 4.0, h: FILA }, t, Letra::Normal, c, Alineado::Izquierda);
    }

    fn etiqueta(&self, y: f32, t: Texto) {
        let z = Zona { x: MARGEN, y, w: EJE - MARGEN - 16.0, h: FILA };
        self.d.texto(z, t.t(), Letra::Normal, self.d.tema.tenue, Alineado::Derecha);
    }

    /// La tecla de captura, en el mismo marco con el que se selecciona en la pantalla.
    fn pintar_tecla(&mut self) {
        let (t, c) = (self.d.tema, Ctl::Tecla);
        let z = Zona { x: MARGEN, y: 16.0, w: ANCHO - 2.0 * MARGEN, h: 92.0 };
        self.zona(z, c);
        if self.encima == Some(c) || self.esperando_tecla {
            self.d.caja(z, 0.0, t.control);
        }
        let (g, largo) = (3.0, 18.0);
        for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            self.d.caja(Zona { x: z.x + dx * (z.w - largo), y: z.y + dy * (z.h - g), w: largo, h: g }, 0.0, t.acento);
            self.d.caja(Zona { x: z.x + dx * (z.w - g), y: z.y + dy * (z.h - largo), w: g, h: largo }, 0.0, t.acento);
        }
        let (grande, nota) = if self.esperando_tecla {
            (textos::PULSAR_TECLA.t().to_string(), textos::ESC_TECLA)
        } else if self.tecla_ocupada {
            (textos::ELEGIR_OTRA_TECLA.t().to_string(), textos::TECLA_OCUPADA)
        } else {
            (config::tecla_visible(self.cfg.mods, self.cfg.tecla), textos::CLIC_TECLA)
        };
        self.etiqueta(z.y + 19.0, textos::TECLA);
        let ancho = DERECHA - EJE - 12.0;
        let letra = if self.d.medir(&grande, Letra::Grande, None) > ancho { Letra::Titulo } else { Letra::Grande };
        self.d.texto(Zona { x: EJE, y: z.y + 14.0, w: ancho, h: 40.0 }, &grande, letra, t.texto, Alineado::Izquierda);
        self.d.texto(Zona { x: EJE, y: z.y + 56.0, w: ancho, h: 20.0 }, nota.t(), Letra::Pequena, t.tenue, Alineado::Izquierda);
    }

    fn pintar(&mut self) {
        self.zonas.clear();
        let t = self.d.tema;
        self.d.caja(Zona { x: -1.0, y: -1.0, w: ANCHO + 2.0, h: self.alto + 2.0 }, 0.0, t.fondo);
        self.pintar_tecla();
        let mut y = 108.0;

        self.categoria(&mut y, textos::SELECCION);
        self.nombre(y, textos::LUPA.t(), true);
        self.interruptor(y, Ctl::Lupa, self.cfg.lupa);
        y += FILA;
        self.nombre(y, textos::OSCURECER.t(), true);
        self.deslizador(y, Ctl::Oscurecer, true);
        y += FILA;

        self.categoria(&mut y, textos::SONIDO);
        let i = sonido::NOMBRES.iter().position(|n| *n == self.cfg.sonido).unwrap_or(0);
        self.nombre(y, textos::AL_CAPTURAR.t(), true);
        self.campo(y, SONIDOS[i].t(), FLECHA, Ctl::Sonido);
        y += FILA;
        self.nombre(y, textos::VOLUMEN.t(), i > 0);
        self.deslizador(y, Ctl::Volumen, i > 0);
        y += FILA;

        self.categoria(&mut y, textos::DESTINO);
        self.nombre(y, textos::COPIAR.t(), true);
        self.interruptor(y, Ctl::Portapapeles, self.cfg.portapapeles);
        y += FILA;
        self.nombre(y, textos::CARPETA.t(), true);
        // Si la ruta no cabe, se recorta por el principio: el final es lo que se reconoce
        let mut ruta = config::abreviar(&self.cfg.carpeta).replace("%USERPROFILE%\\", "");
        while self.d.medir(&ruta, Letra::Normal, None) > DERECHA - CONTROL - 42.0 {
            let Some((_, resto)) = ruta.trim_start_matches("…\\").split_once('\\') else { break };
            ruta = format!("…\\{resto}");
        }
        self.campo(y, &ruta, "\u{E838}", Ctl::Carpeta);
        y += FILA;
        self.nombre(y, textos::SUBCARPETAS.t(), true);
        let v = SUBCARPETAS.iter().find(|s| s.1 == self.cfg.subcarpeta).map_or(textos::A_MEDIDA, |s| s.0);
        self.campo(y, v.t(), FLECHA, Ctl::Subcarpeta);
        y += FILA;
        self.nombre(y, textos::NOMBRE.t(), true);
        let v = NOMBRES.iter().find(|n| n.1 == self.cfg.nombre).map_or(textos::A_MEDIDA, |s| s.0);
        self.campo(y, v.t(), FLECHA, Ctl::Nombre);
        y += FILA;
        self.d.texto(Zona { x: CONTROL, y, w: DERECHA - CONTROL + 8.0, h: 20.0 }, &self.ejemplo, Letra::Pequena, t.tenue, Alineado::Izquierda);
        y += 20.0;

        self.categoria(&mut y, textos::FORMATO);
        self.nombre(y, textos::GUARDAR_COMO.t(), true);
        let v = FORMATOS.iter().find(|f| f.1 == (self.cfg.webp, self.cfg.jxl)).map_or(textos::A_MEDIDA, |f| f.0);
        self.campo(y, v.t(), FLECHA, Ctl::Formato);
        y += FILA;
        self.nombre(y, textos::CALIDAD_WEBP.t(), self.cfg.webp);
        self.deslizador(y, Ctl::CalidadWebp, self.cfg.webp);
        y += FILA;
        self.nombre(y, textos::CALIDAD_JXL.t(), self.cfg.jxl);
        self.deslizador(y, Ctl::CalidadJxl, self.cfg.jxl);
        y += FILA;

        self.categoria(&mut y, textos::GENERAL);
        self.nombre(y, textos::IDIOMA.t(), true);
        self.campo(y, IDIOMAS[textos::ingles() as usize], FLECHA, Ctl::Idioma);
        y += FILA;
        self.nombre(y, textos::ABRIR_INICIO.t(), true);
        self.interruptor(y, Ctl::Inicio, self.inicio);
        y += FILA;
        // Este nombre cuenta también cómo va la actualización
        let (version, boton, destacar) = match ESTADO.with_borrow(|e| e.clone()) {
            Estado::Buscando => (textos::VERSION.con(VERSION), textos::BUSCANDO.t().to_string(), false),
            Estado::AlDia => (textos::AL_DIA.con(VERSION), textos::BUSCAR_ACTUALIZACIONES.t().into(), false),
            Estado::Hay(n) => (textos::DISPONIBLE.con(&n.version), textos::INSTALAR_VERSION.con(&n.version), true),
            Estado::Instalando | Estado::Reiniciar => (textos::VERSION.con(VERSION), textos::INSTALANDO.t().into(), false),
            Estado::Actualizado => (textos::INSTALADA.con(VERSION), textos::BUSCAR_ACTUALIZACIONES.t().into(), false),
            Estado::Reposo | Estado::Fallo { .. } => (textos::VERSION.con(VERSION), textos::BUSCAR_ACTUALIZACIONES.t().into(), false),
        };
        self.nombre(y, &version, true);
        self.boton(y, &boton, Ctl::Actualizar, destacar);
        y += FILA;
        if !self.instalada {
            self.nombre(y, textos::MENU_INICIO.t(), true);
            self.boton(y, textos::INSTALAR_CAPTURA.t(), Ctl::Instalar, false);
            y += FILA;
        }
        debug_assert_eq!(y + 16.0, self.alto);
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
            let p = ((x - z.x - TIRADOR / 2.0) / (z.w - TIRADOR)).clamp(0.0, 1.0);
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

    /// Opciones de una lista y la que está elegida.
    fn opciones(&self, c: Ctl) -> (Vec<String>, Option<usize>) {
        let textos = |t: &[(Texto, &str)]| t.iter().map(|x| x.0.t().to_string()).collect();
        match c {
            Ctl::Sonido => (SONIDOS.iter().map(|s| s.t().into()).collect(), sonido::NOMBRES.iter().position(|n| *n == self.cfg.sonido)),
            Ctl::Subcarpeta => (textos(&SUBCARPETAS), SUBCARPETAS.iter().position(|s| s.1 == self.cfg.subcarpeta)),
            Ctl::Nombre => (textos(&NOMBRES), NOMBRES.iter().position(|n| n.1 == self.cfg.nombre)),
            Ctl::Formato => (
                FORMATOS.iter().map(|f| f.0.t().into()).collect(),
                FORMATOS.iter().position(|f| f.1 == (self.cfg.webp, self.cfg.jxl)),
            ),
            Ctl::Idioma => (IDIOMAS.map(String::from).to_vec(), Some(textos::ingles() as usize)),
            _ => (Vec::new(), None),
        }
    }

    fn elegir(&mut self, c: Ctl, i: usize) {
        match c {
            Ctl::Sonido => {
                self.fijar("sonido", sonido::NOMBRES[i]);
                sonido::tocar(&self.cfg.sonido, self.cfg.volumen);
            }
            Ctl::Subcarpeta => self.fijar("subcarpeta", SUBCARPETAS[i].1),
            Ctl::Nombre => self.fijar("nombre", NOMBRES[i].1),
            Ctl::Formato => self.fijar("formatos", ["webp", "jxl", "webp, jxl"][i]),
            Ctl::Idioma => {
                self.fijar("idioma", ["es", "en"][i]);
                unsafe { SetWindowTextW(self.hwnd, ancho(textos::TITULO_AJUSTES.t()).as_ptr()) };
            }
            _ => {}
        }
        self.repintar();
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
            Ctl::Inicio => {
                crate::alternar_inicio(self.principal);
                self.inicio = crate::inicia_con_windows();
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

/// Abre un menú debajo de `z` y devuelve la opción elegida.
unsafe fn desplegar(hwnd: HWND, z: Zona, escala: f32, opciones: &[String], elegida: Option<usize>) -> Option<usize> {
    let m = CreatePopupMenu();
    for (i, o) in opciones.iter().enumerate() {
        AppendMenuW(m, if elegida == Some(i) { MF_CHECKED } else { MF_STRING }, i + 1, ancho(o).as_ptr());
    }
    let mut p = POINT { x: (z.x * escala) as i32, y: ((z.y + z.h + 2.0) * escala) as i32 };
    ClientToScreen(hwnd, &mut p);
    let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, 0, hwnd, null());
    DestroyMenu(m);
    (r as usize).checked_sub(1)
}

/// Activa un control. Los menús y el diálogo de carpeta procesan mensajes mientras están abiertos,
/// así que no puede haber ninguna referencia viva a `Ajustes` durante su llamada.
unsafe fn activar(p: *mut Ajustes, c: Ctl) {
    if c == Ctl::Carpeta {
        crate::cambiar_carpeta((*p).principal, (*p).hwnd);
    } else if matches!(c, Ctl::Sonido | Ctl::Subcarpeta | Ctl::Nombre | Ctl::Formato | Ctl::Idioma) {
        let (hwnd, escala, (opciones, elegida)) = ((*p).hwnd, (*p).d.escala, (*p).opciones(c));
        let Some(z) = (*p).zonas.iter().find(|z| z.1 == c).map(|z| z.0) else { return };
        let i = desplegar(hwnd, z, escala, &opciones, elegida);
        // La ventana pudo cerrarse mientras tanto
        if let (Some(i), true) = (i, VENTANA.get() == hwnd) {
            (*p).elegir(c, i);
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
