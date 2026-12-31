//! Avisos de error: qué pasó, por qué y un botón que lo resuelve.
//! Aparecen abajo a la derecha sin quitar el foco, y esperan hasta que se cierran.

use crate::dibujo::{monitor, Alineado, Dibujo, Letra, Zona};
use crate::textos::{self, Texto};
use crate::{ancho, instancia};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASE: &str = "CapturaAviso";
const ANCHO: f32 = 360.0;
const MARGEN: f32 = 16.0;

#[derive(Clone, PartialEq)]
pub struct Aviso {
    pub titulo: String,
    pub causa: String,
    pub boton: &'static str,
    /// Orden (M_*) que recibe la ventana principal al pulsar el botón.
    pub orden: usize,
}

impl Aviso {
    pub fn nuevo(titulo: impl Into<String>, causa: impl Into<String>, boton: Texto, orden: usize) -> Aviso {
        Aviso { titulo: titulo.into(), causa: causa.into(), boton: boton.t(), orden }
    }
}

struct Ventana {
    d: Dibujo,
    aviso: Aviso,
    /// Resolver y cerrar.
    botones: [(Zona, &'static str); 2],
    encima: Option<usize>,
    principal: HWND,
}

thread_local! {
    static COLA: RefCell<VecDeque<Aviso>> = const { RefCell::new(VecDeque::new()) };
    static ABIERTA: Cell<HWND> = const { Cell::new(null_mut()) };
    static ACEPTADO: Cell<bool> = const { Cell::new(false) };
}

/// Muestra el aviso, o lo pone en cola si ya hay otro a la vista.
pub fn mostrar(principal: HWND, a: Aviso) {
    COLA.with_borrow_mut(|c| {
        if !c.contains(&a) {
            c.push_back(a);
        }
    });
    siguiente(principal);
}

/// El primero de la cola es el que está a la vista.
fn siguiente(principal: HWND) {
    if !ABIERTA.get().is_null() || crate::ocupado() {
        return;
    }
    if let Some(a) = COLA.with_borrow(|c| c.front().cloned()) {
        crear(principal, a, textos::CERRAR_AVISO.t());
    }
}

/// Quita los avisos que ya no vienen a cuento, porque el problema se resolvió.
pub fn quitar(orden: usize) {
    let a_la_vista = COLA.with_borrow_mut(|c| {
        let primero = c.front().is_some_and(|a| a.orden == orden);
        c.retain(|a| a.orden != orden);
        primero
    });
    if a_la_vista && !ABIERTA.get().is_null() {
        unsafe { DestroyWindow(ABIERTA.get()) };
    }
}

/// Para que el aviso no salga en la captura.
pub fn ocultar() {
    if !ABIERTA.get().is_null() {
        unsafe {
            ShowWindow(ABIERTA.get(), SW_HIDE);
            DwmFlush(); // esperar a que desaparezca de la pantalla
        }
    }
}

pub fn reanudar(principal: HWND) {
    if ABIERTA.get().is_null() {
        siguiente(principal);
    } else {
        unsafe { ShowWindow(ABIERTA.get(), SW_SHOWNOACTIVATE) };
    }
}

/// Pregunta en el centro de la pantalla y espera la respuesta.
pub fn preguntar(a: Aviso, no: Texto) -> bool {
    ACEPTADO.set(false);
    crear(null_mut(), a, no.t());
    unsafe {
        let mut m: MSG = std::mem::zeroed();
        while !ABIERTA.get().is_null() && GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&m);
        }
    }
    ACEPTADO.get()
}

fn crear(principal: HWND, aviso: Aviso, cerrar: &'static str) {
    let (area, dpi) = monitor();
    let escala = dpi as f32 / 96.0;
    let w = ANCHO - 2.0 * MARGEN;
    // El alto depende del texto, y para medirlo hace falta un lienzo
    let Some(alto_causa) = Dibujo::nuevo(1.0, 1.0, escala).map(|d| d.medir(&aviso.causa, Letra::Normal, Some(w)).min(90.0)) else { return };
    let alto = MARGEN + 20.0 + 6.0 + alto_causa + 14.0 + 30.0 + MARGEN;
    let Some(d) = Dibujo::nuevo(ANCHO, alto, escala) else { return };
    let y = alto - MARGEN - 30.0;
    let (w1, w2) = (d.medir(aviso.boton, Letra::Normal, None) + 28.0, d.medir(cerrar, Letra::Normal, None) + 28.0);
    let x1 = ANCHO - MARGEN - w1;
    let botones = [
        (Zona { x: x1, y, w: w1, h: 30.0 }, aviso.boton),
        (Zona { x: x1 - 8.0 - w2, y, w: w2, h: 30.0 }, cerrar),
    ];
    let (pw, ph) = (d.lienzo.w, d.lienzo.h);
    let modal = principal.is_null();
    let sep = (12.0 * escala) as i32;
    let (x, y) = if modal {
        ((area.left + area.right - pw) / 2, (area.top + area.bottom - ph) / 2)
    } else {
        (area.right - pw - sep, area.bottom - ph - sep)
    };
    unsafe {
        let clase = ancho(CLASE);
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = instancia();
        wc.lpszClassName = clase.as_ptr();
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hIcon = crate::icono(GetSystemMetrics(SM_CXICON));
        RegisterClassW(&wc); // si ya existe, falla sin consecuencias
        let ex = WS_EX_TOPMOST | if modal { 0 } else { WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW };
        // El título no se ve, pero lo leen los lectores de pantalla
        let hwnd = CreateWindowExW(ex, clase.as_ptr(), ancho(&format!("{}. {}", aviso.titulo, aviso.causa)).as_ptr(), WS_POPUP,
            x, y, pw, ph, null_mut(), null_mut(), instancia(), null());
        if hwnd.is_null() {
            return;
        }
        d.marco(hwnd);
        let v = Box::new(Ventana { d, aviso, botones, encima: None, principal });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(v) as isize);
        ABIERTA.set(hwnd);
        ShowWindow(hwnd, if modal { SW_SHOW } else { SW_SHOWNOACTIVATE });
        if modal {
            SetForegroundWindow(hwnd);
        }
    }
}

impl Ventana {
    fn pintar(&mut self) {
        let (tema, h) = (self.d.tema, self.d.lienzo.h as f32 / self.d.escala);
        self.d.caja(Zona { x: -1.0, y: -1.0, w: ANCHO + 2.0, h: h + 2.0 }, 0.0, tema.tarjeta);
        let w = ANCHO - 2.0 * MARGEN;
        self.d.texto(Zona { x: MARGEN, y: MARGEN, w, h: 20.0 }, &self.aviso.titulo, Letra::Titulo, tema.texto, Alineado::Izquierda);
        let y = MARGEN + 26.0;
        self.d.parrafo(Zona { x: MARGEN, y, w, h: self.botones[0].0.y - 8.0 - y }, &self.aviso.causa, tema.tenue);
        for (i, (z, t)) in self.botones.into_iter().enumerate() {
            self.d.boton(z, t, i == 0, self.encima == Some(i));
        }
    }

    fn debajo(&self, l: LPARAM) -> Option<usize> {
        let (x, y) = self.d.punto(l);
        self.botones.iter().position(|b| b.0.contiene(x, y))
    }
}

/// Cierra el aviso y avisa a la ventana principal de lo elegido.
unsafe fn responder(hwnd: HWND, p: *mut Ventana, si: bool) {
    let (principal, orden) = ((*p).principal, (*p).aviso.orden);
    ACEPTADO.set(si);
    if !principal.is_null() {
        COLA.with_borrow_mut(|c| c.pop_front());
        let (w, l) = if si { (orden, 0) } else { (crate::M_DESCARTAR, orden) };
        PostMessageW(principal, WM_COMMAND, w, l as LPARAM);
    }
    DestroyWindow(hwnd);
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ventana;
    if p.is_null() {
        return DefWindowProcW(hwnd, msg, w, l);
    }
    match msg {
        WM_ERASEBKGND => return 1,
        WM_MOUSEACTIVATE if !(*p).principal.is_null() => return MA_NOACTIVATE as LRESULT,
        WM_PAINT => {
            (*p).pintar();
            (*p).d.volcar(hwnd);
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            let c = if msg == WM_MOUSEMOVE { (*p).debajo(l) } else { None };
            if c != (*p).encima {
                (*p).encima = c;
                InvalidateRect(hwnd, null(), 0);
            }
            if msg == WM_MOUSEMOVE {
                let mut t: TRACKMOUSEEVENT = std::mem::zeroed();
                t.cbSize = size_of::<TRACKMOUSEEVENT>() as u32;
                t.dwFlags = TME_LEAVE;
                t.hwndTrack = hwnd;
                TrackMouseEvent(&mut t);
            }
        }
        WM_LBUTTONUP => {
            if let Some(i) = (*p).debajo(l) {
                responder(hwnd, p, i == 0);
            }
        }
        WM_KEYDOWN if w == VK_RETURN as usize => responder(hwnd, p, true),
        WM_KEYDOWN if w == VK_ESCAPE as usize => responder(hwnd, p, false),
        WM_CLOSE => responder(hwnd, p, false),
        WM_DESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            ABIERTA.set(null_mut());
            let v = Box::from_raw(p);
            if !v.principal.is_null() {
                siguiente(v.principal);
            }
        }
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}
