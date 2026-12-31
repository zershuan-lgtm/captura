//! Ventana a pantalla completa donde se dibuja el rectángulo.
//! Arrastrar = región. Clic = ventana bajo el cursor. Esc o clic derecho = cancelar.

use crate::config::Config;
use crate::pantalla::{ventanas, Lienzo};
use crate::{ancho, instancia};
use std::ptr::{null, null_mut};
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASE: &str = "CapturaSeleccion";
const COLOR: COLORREF = 0x00FF_A030; // 0x00BBGGRR
const UMBRAL_CLIC: i32 = 4;
const LUPA_PIXELES: i32 = 15;
const LUPA_ZOOM: i32 = 10;

struct Estado<'a> {
    original: &'a Lienzo,
    oscuro: Lienzo,
    buffer: Lienzo,
    ventanas: Vec<RECT>,
    cursor: POINT,
    inicio: Option<POINT>,
    resultado: Option<RECT>,
    fin: bool,
    lupa: bool,
    t0: Instant,
    pintado: bool,
    /// Escala de Windows: 1 = 100 %, 2 = 200 %...
    escala: i32,
    fuente: HFONT,
}

impl Estado<'_> {
    fn region(&self) -> Option<RECT> {
        let c = self.cursor;
        if let Some(i) = self.inicio {
            if (i.x - c.x).abs() >= UMBRAL_CLIC || (i.y - c.y).abs() >= UMBRAL_CLIC {
                return Some(RECT {
                    left: i.x.min(c.x),
                    top: i.y.min(c.y),
                    right: i.x.max(c.x) + 1,
                    bottom: i.y.max(c.y) + 1,
                });
            }
        }
        let dentro = |r: &&RECT| c.x >= r.left && c.x < r.right && c.y >= r.top && c.y < r.bottom;
        self.ventanas.iter().find(dentro).copied()
    }

    fn mover(&mut self, l: LPARAM) {
        let x = (l & 0xFFFF) as i16 as i32;
        let y = ((l >> 16) & 0xFFFF) as i16 as i32;
        self.cursor = POINT { x: x.clamp(0, self.original.w - 1), y: y.clamp(0, self.original.h - 1) };
    }

    /// Dónde va la lupa: junto al cursor, sin salirse de la pantalla.
    fn marco_lupa(&self) -> RECT {
        let (lado, sep, c) = (LUPA_PIXELES * LUPA_ZOOM * self.escala, 20 * self.escala, self.cursor);
        let x = if c.x + sep + lado < self.original.w { c.x + sep } else { c.x - sep - lado };
        let y = if c.y + sep + lado < self.original.h { c.y + sep } else { c.y - sep - lado };
        RECT { left: x, top: y, right: x + lado, bottom: y + lado }
    }

    /// Zonas de la pantalla que ocupa el estado actual, para repintar solo eso.
    fn zonas(&self) -> [Option<RECT>; 2] {
        let e = self.escala;
        let region = self.region().map(|r| RECT {
            left: r.left - e,
            top: r.top - 22 * e, // etiqueta
            right: r.right.max(r.left + 120 * e) + e,
            bottom: r.bottom.max(r.top + 22 * e) + e,
        });
        [region, self.lupa.then(|| crecer(self.marco_lupa(), e))]
    }

    unsafe fn dibujar(&self, zona: &RECT) {
        let (dc, e) = (self.buffer.dc, self.escala);
        let recorte = CreateRectRgnIndirect(zona);
        SelectClipRgn(dc, recorte);
        DeleteObject(recorte);
        copiar_zona(dc, self.oscuro.dc, zona);
        let pincel = CreateSolidBrush(COLOR);
        if let Some(r) = self.region() {
            FillRect(dc, &crecer(r, e), pincel);
            copiar_zona(dc, self.original.dc, &r);
            let previa = SelectObject(dc, self.fuente);
            SetTextColor(dc, 0x00FF_FFFF);
            SetBkColor(dc, 0x0020_2020);
            let t: Vec<u16> = format!(" {} x {} ", r.right - r.left, r.bottom - r.top).encode_utf16().collect();
            let y = if r.top >= 22 * e { r.top - 20 * e } else { r.top + 2 * e };
            TextOutW(dc, r.left, y, t.as_ptr(), t.len() as i32);
            SelectObject(dc, previa);
        }
        if self.lupa {
            let (r, c, m, z) = (self.marco_lupa(), self.cursor, LUPA_PIXELES / 2, LUPA_ZOOM * e);
            let lado = LUPA_PIXELES * z;
            FillRect(dc, &crecer(r, e), pincel);
            FillRect(dc, &r, GetStockObject(BLACK_BRUSH) as HBRUSH);
            StretchBlt(dc, r.left, r.top, lado, lado, self.original.dc, c.x - m, c.y - m, LUPA_PIXELES, LUPA_PIXELES, SRCCOPY);
            let (x, y) = (r.left + m * z, r.top + m * z);
            FrameRect(dc, &RECT { left: x, top: y, right: x + z, bottom: y + z }, pincel);
        }
        DeleteObject(pincel);
    }
}

fn crecer(r: RECT, n: i32) -> RECT {
    RECT { left: r.left - n, top: r.top - n, right: r.right + n, bottom: r.bottom + n }
}

unsafe fn copiar_zona(destino: HDC, origen: HDC, r: &RECT) {
    BitBlt(destino, r.left, r.top, r.right - r.left, r.bottom - r.top, origen, r.left, r.top, SRCCOPY);
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Estado;
    if p.is_null() {
        return DefWindowProcW(hwnd, msg, w, l);
    }
    let e = &mut *p;
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let t = Instant::now();
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            e.dibujar(&ps.rcPaint);
            copiar_zona(dc, e.buffer.dc, &ps.rcPaint);
            EndPaint(hwnd, &ps);
            crate::tiempo("pintar", t);
            if !e.pintado {
                e.pintado = true;
                crate::tiempo("tecla -> selector visible", e.t0);
            }
        }
        WM_MOUSEMOVE => {
            let antes = e.zonas();
            e.mover(l);
            for z in antes.iter().chain(&e.zonas()).flatten() {
                InvalidateRect(hwnd, z, 0);
            }
        }
        WM_LBUTTONDOWN => {
            e.mover(l);
            e.inicio = Some(e.cursor);
            SetCapture(hwnd);
        }
        WM_LBUTTONUP if e.inicio.is_some() => {
            e.mover(l);
            e.resultado = e.region();
            e.fin = true;
            ReleaseCapture();
        }
        WM_RBUTTONUP => e.fin = true,
        WM_KEYDOWN if w == VK_ESCAPE as usize => e.fin = true,
        WM_CLOSE => e.fin = true,
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}

/// Muestra el selector y espera. `None` si se cancela.
pub fn elegir(vx: i32, vy: i32, original: &mut Lienzo, cfg: &Config, t0: Instant) -> Option<RECT> {
    let (w, h) = (original.w, original.h);
    let mut oscuro = Lienzo::nuevo(w, h)?;
    let factor = 256 * (100 - cfg.oscurecer) / 100;
    for (d, o) in oscuro.pixeles().iter_mut().zip(original.pixeles().iter()) {
        *d = ((*o as u32 * factor) >> 8) as u8;
    }
    unsafe {
        let mut c: POINT = std::mem::zeroed();
        GetCursorPos(&mut c);
        let mut e = Estado {
            original,
            oscuro,
            buffer: Lienzo::nuevo(w, h)?,
            ventanas: ventanas(vx, vy, w, h).into_iter().map(|v| v.1).collect(),
            cursor: POINT { x: (c.x - vx).clamp(0, w - 1), y: (c.y - vy).clamp(0, h - 1) },
            inicio: None,
            resultado: None,
            fin: false,
            lupa: cfg.lupa,
            t0,
            pintado: false,
            escala: 1,
            fuente: null_mut(),
        };
        let clase = ancho(CLASE);
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = instancia();
        wc.lpszClassName = clase.as_ptr();
        wc.hCursor = LoadCursorW(null_mut(), IDC_CROSS);
        RegisterClassW(&wc); // si ya existe, falla sin consecuencias
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW, clase.as_ptr(), clase.as_ptr(), WS_POPUP,
            vx, vy, w, h, null_mut(), null_mut(), instancia(), null(),
        );
        if hwnd.is_null() {
            return None;
        }
        e.escala = ((GetDpiForWindow(hwnd) as i32 + 48) / 96).max(1);
        let letra = ancho("Segoe UI");
        e.fuente = CreateFontW(-13 * e.escala, 0, 0, 0, FW_NORMAL as i32, 0, 0, 0, DEFAULT_CHARSET as u32,
            0, 0, CLEARTYPE_QUALITY as u32, 0, letra.as_ptr());
        let p = &mut e as *mut Estado;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, p as isize);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        UpdateWindow(hwnd);
        let mut m: MSG = std::mem::zeroed();
        while !(*p).fin {
            if GetMessageW(&mut m, null_mut(), 0, 0) <= 0 {
                PostQuitMessage(0); // se cierra la aplicación: que lo vea el bucle principal
                break;
            }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        DestroyWindow(hwnd);
        DeleteObject((*p).fuente);
        (*p).resultado
    }
}
