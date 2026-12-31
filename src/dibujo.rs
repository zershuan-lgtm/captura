//! Lo que comparten las ventanas propias: colores, cajas suavizadas, texto y botones.

use crate::ancho;
use crate::pantalla::Lienzo;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// Colores 0xRRGGBB
pub struct Tema {
    pub fondo: u32,
    pub tarjeta: u32,
    pub control: u32,
    pub encima: u32,
    pub texto: u32,
    pub tenue: u32,
    pub acento: u32,
    pub sobre_acento: u32,
}

const OSCURO: Tema = Tema {
    fondo: 0x18181B, tarjeta: 0x222226, control: 0x34343A, encima: 0x404048,
    texto: 0xF2F2F4, tenue: 0x9C9CA6, acento: 0x4DA8FF, sobre_acento: 0x0B1B2B,
};
const CLARO: Tema = Tema {
    fondo: 0xF4F4F6, tarjeta: 0xFFFFFF, control: 0xE6E6EA, encima: 0xDADAE0,
    texto: 0x1C1C20, tenue: 0x62626C, acento: 0x0A6FD6, sobre_acento: 0xFFFFFF,
};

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
}

pub struct Dibujo {
    pub lienzo: Lienzo,
    pub escala: f32,
    pub tema: &'static Tema,
    fuentes: [HFONT; 3],
}

impl Dibujo {
    pub fn nuevo(w: f32, h: f32, escala: f32) -> Option<Dibujo> {
        let lienzo = Lienzo::nuevo((w * escala) as i32, (h * escala) as i32)?;
        let letra = |tam: f32, peso: u32| unsafe {
            CreateFontW(-(tam * escala).round() as i32, 0, 0, 0, peso as i32, 0, 0, 0, DEFAULT_CHARSET as u32,
                0, 0, CLEARTYPE_QUALITY as u32, 0, ancho("Segoe UI").as_ptr())
        };
        let fuentes = [letra(13.0, FW_NORMAL), letra(12.0, FW_SEMIBOLD), letra(14.0, FW_SEMIBOLD)];
        Some(Dibujo { lienzo, escala, tema: if tema_oscuro() { &OSCURO } else { &CLARO }, fuentes })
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

    pub fn boton(&mut self, z: Zona, t: &str, destacado: bool, encima: bool) {
        let tema = self.tema;
        let (fondo, color) = match (destacado, encima) {
            (true, _) => (tema.acento, tema.sobre_acento),
            (false, true) => (tema.encima, tema.texto),
            _ => (tema.control, tema.texto),
        };
        self.caja(z, 6.0, fondo);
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
        let (o, c, redondo) = (std::ptr::eq(self.tema, &OSCURO) as BOOL, bgr(self.tema.fondo), 2);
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

fn bgr(c: u32) -> COLORREF {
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
