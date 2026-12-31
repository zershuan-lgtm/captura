//! Lo que comparten las ventanas propias: colores, cajas suavizadas, texto y botones.

use crate::ancho;
use crate::pantalla::Lienzo;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// Colores 0xRRGGBB. Grises neutros, como los de Windows; el acento es el que eligió el usuario.
#[derive(Clone, Copy)]
pub struct Tema {
    pub oscuro: bool,
    pub fondo: u32,
    pub control: u32,
    pub encima: u32,
    pub borde: u32,
    pub linea: u32,
    pub separador: u32,
    pub texto: u32,
    pub tenue: u32,
    pub acento: u32,
    pub sobre_acento: u32,
}

impl Tema {
    fn actual() -> Tema {
        let oscuro = tema_oscuro();
        let acento = acento(oscuro);
        let luz = [(16, 0.299), (8, 0.587), (0, 0.114)].iter().map(|(d, p)| (acento >> d & 0xFF) as f32 * p).sum::<f32>();
        let sobre_acento = if luz > 140.0 { 0x000000 } else { 0xFFFFFF };
        if oscuro {
            Tema { oscuro, fondo: 0x202020, control: 0x2D2D2D, encima: 0x353535, borde: 0x434343, linea: 0x5A5A5A, separador: 0x363636,
                texto: 0xFFFFFF, tenue: 0xB0B0B0, acento, sobre_acento }
        } else {
            Tema { oscuro, fondo: 0xF9F9F9, control: 0xFFFFFF, encima: 0xF0F0F0, borde: 0xCFCFCF, linea: 0x9A9A9A, separador: 0xE2E2E2,
                texto: 0x1A1A1A, tenue: 0x5C5C5C, acento, sobre_acento }
        }
    }
}

/// La variante del color de Windows pensada para cada fondo: más clara sobre oscuro y al revés.
pub fn acento(oscuro: bool) -> u32 {
    let mut p = [0u8; 32];
    let mut n = p.len() as u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, ancho("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent").as_ptr(),
            ancho("AccentPalette").as_ptr(), RRF_RT_REG_BINARY, null_mut(), p.as_mut_ptr() as _, &mut n)
    };
    if r != ERROR_SUCCESS || n != 32 {
        return if oscuro { 0x60CDFF } else { 0x005FB8 };
    }
    let i = if oscuro { 1 } else { 4 } * 4;
    (p[i] as u32) << 16 | (p[i + 1] as u32) << 8 | p[i + 2] as u32
}

/// Los menús de Windows salen claros aunque el sistema esté en oscuro, salvo que se pida así.
/// Sin documentar, pero estable desde Windows 10 1903; si faltara, quedan claros.
pub fn menus_del_tema() {
    unsafe {
        let m = LoadLibraryExW(ancho("uxtheme.dll").as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if !m.is_null() {
            if let Some(f) = GetProcAddress(m, 135 as _) {
                std::mem::transmute::<_, unsafe extern "system" fn(i32) -> i32>(f)(1); // SetPreferredAppMode(AllowDark)
            }
        }
    }
}

/// Medidas a escala 100 %.
#[derive(Clone, Copy)]
pub struct Zona {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Zona {
    pub fn contiene(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

pub enum Alineado {
    Izquierda,
    Centro,
    Derecha,
}

#[derive(Clone, Copy)]
pub enum Letra {
    Normal,
    Pequena,
    Titulo,
    Grande,
    Icono,
}

pub struct Dibujo {
    pub lienzo: Lienzo,
    pub escala: f32,
    pub tema: Tema,
    fuentes: [HFONT; 5],
}

impl Dibujo {
    pub fn nuevo(w: f32, h: f32, escala: f32) -> Option<Dibujo> {
        let lienzo = Lienzo::nuevo((w * escala) as i32, (h * escala) as i32)?;
        // La primera familia que exista: las nuevas son de Windows 11
        let letra = |tam: f32, peso: u32, familias: [&str; 2]| unsafe {
            let crear = |f: &str| CreateFontW(-(tam * escala).round() as i32, 0, 0, 0, peso as i32, 0, 0, 0, DEFAULT_CHARSET as u32,
                0, 0, CLEARTYPE_QUALITY as u32, 0, ancho(f).as_ptr());
            let f = crear(familias[0]);
            let previa = SelectObject(lienzo.dc, f);
            let mut real = [0u16; 64];
            let n = GetTextFaceW(lienzo.dc, 64, real.as_mut_ptr());
            SelectObject(lienzo.dc, previa);
            if String::from_utf16_lossy(&real[..(n.max(1) - 1) as usize]).starts_with(familias[0]) {
                return f;
            }
            DeleteObject(f);
            crear(familias[1])
        };
        let (texto, titular) = (["Segoe UI Variable Text", "Segoe UI"], ["Segoe UI Variable Display", "Segoe UI"]);
        let fuentes = [
            letra(14.0, FW_NORMAL, texto),
            letra(12.0, FW_NORMAL, ["Segoe UI Variable Small", "Segoe UI"]),
            letra(14.0, FW_SEMIBOLD, texto),
            letra(28.0, FW_SEMIBOLD, titular),
            letra(12.0, FW_NORMAL, ["Segoe Fluent Icons", "Segoe MDL2 Assets"]),
        ];
        Some(Dibujo { lienzo, escala, tema: Tema::actual(), fuentes })
    }

    /// Rectángulo de esquinas redondeadas con bordes suavizados.
    pub fn caja(&mut self, z: Zona, radio: f32, color: u32) {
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

    fn escribir(&self, z: Zona, t: &str, letra: Letra, color: u32, formato: u32) -> RECT {
        let e = self.escala;
        let mut r = RECT {
            left: (z.x * e) as i32, top: (z.y * e) as i32,
            right: ((z.x + z.w) * e) as i32, bottom: ((z.y + z.h) * e) as i32,
        };
        if t.is_empty() {
            return RECT { right: r.left, bottom: r.top, ..r }; // DrawTextW falla con un texto vacío y DT_END_ELLIPSIS
        }
        let t: Vec<u16> = t.encode_utf16().collect();
        unsafe {
            let dc = self.lienzo.dc;
            let previa = SelectObject(dc, self.fuentes[letra as usize]);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, bgr(color));
            DrawTextW(dc, t.as_ptr(), t.len() as i32, &mut r, formato | DT_NOPREFIX);
            SelectObject(dc, previa);
        }
        r
    }

    /// Una línea, centrada en vertical y recortada con puntos suspensivos si no cabe.
    pub fn texto(&self, z: Zona, t: &str, letra: Letra, color: u32, al: Alineado) {
        let al = match al {
            Alineado::Izquierda => DT_LEFT,
            Alineado::Centro => DT_CENTER,
            Alineado::Derecha => DT_RIGHT,
        };
        self.escribir(z, t, letra, color, al | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }

    /// Varias líneas.
    pub fn parrafo(&self, z: Zona, t: &str, color: u32) {
        self.escribir(z, t, Letra::Normal, color, DT_WORDBREAK | DT_END_ELLIPSIS);
    }

    /// Ancho de una línea, o alto de un párrafo de ancho `w`.
    pub fn medir(&self, t: &str, letra: Letra, w: Option<f32>) -> f32 {
        let z = Zona { x: 0.0, y: 0.0, w: w.unwrap_or(0.0), h: 0.0 };
        let r = self.escribir(z, t, letra, 0, DT_CALCRECT | if w.is_some() { DT_WORDBREAK } else { DT_SINGLELINE });
        (if w.is_some() { r.bottom } else { r.right }) as f32 / self.escala
    }

    /// Caja con borde de un píxel.
    pub fn control(&mut self, z: Zona, radio: f32, fondo: u32, borde: u32) {
        let g = 1.0f32.max(self.escala.round()) / self.escala;
        self.caja(z, radio, borde);
        self.caja(Zona { x: z.x + g, y: z.y + g, w: z.w - 2.0 * g, h: z.h - 2.0 * g }, radio - g, fondo);
    }

    pub fn boton(&mut self, z: Zona, t: &str, destacado: bool, encima: bool) {
        let c = self.tema;
        if destacado {
            self.caja(z, 4.0, c.acento);
        } else {
            self.control(z, 4.0, if encima { c.encima } else { c.control }, c.borde);
        }
        let color = if destacado { c.sobre_acento } else { c.texto };
        self.texto(z, t, Letra::Normal, color, Alineado::Centro);
    }

    /// Pasa lo dibujado a la ventana, dentro de WM_PAINT.
    pub unsafe fn volcar(&self, hwnd: HWND) {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(hwnd, &mut ps);
        BitBlt(dc, 0, 0, self.lienzo.w, self.lienzo.h, self.lienzo.dc, 0, 0, SRCCOPY);
        EndPaint(hwnd, &ps);
    }

    /// Posición del ratón de un mensaje, a escala 100 %.
    pub fn punto(&self, l: LPARAM) -> (f32, f32) {
        ((l & 0xFFFF) as i16 as f32 / self.escala, ((l >> 16) & 0xFFFF) as i16 as f32 / self.escala)
    }

    /// Barra de título y borde del color de la app.
    pub fn marco(&self, hwnd: HWND) {
        let (o, c, redondo) = (self.tema.oscuro as BOOL, bgr(self.tema.fondo), 2);
        unsafe {
            DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, &o as *const _ as _, 4);
            DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR as u32, &c as *const _ as _, 4);
            DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &redondo as *const i32 as _, 4);
        }
    }
}

impl Drop for Dibujo {
    fn drop(&mut self) {
        for f in self.fuentes {
            unsafe { DeleteObject(f) };
        }
    }
}

pub fn bgr(c: u32) -> COLORREF {
    (c & 0xFF) << 16 | c & 0xFF00 | c >> 16
}

/// Zona útil del monitor donde está el cursor y sus puntos por pulgada.
pub fn monitor() -> (RECT, u32) {
    unsafe {
        let mut c: POINT = std::mem::zeroed();
        GetCursorPos(&mut c);
        let m = MonitorFromPoint(c, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(m, &mut mi);
        let (mut dpi, mut dpi_y) = (96, 96);
        GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        (mi.rcWork, dpi)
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
