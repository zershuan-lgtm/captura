//! Captura de la pantalla y lista de ventanas visibles.

use std::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Imagen de 32 bits, de arriba abajo, con bytes B, G, R, X.
pub struct Imagen {
    pub w: i32,
    pub h: i32,
    pub bgrx: Vec<u8>,
}

/// Mapa de bits de GDI con acceso directo a sus píxeles.
pub struct Lienzo {
    pub dc: HDC,
    bmp: HBITMAP,
    previo: HGDIOBJ,
    bits: *mut u8,
    pub w: i32,
    pub h: i32,
}

impl Lienzo {
    pub fn nuevo(w: i32, h: i32) -> Option<Lienzo> {
        if w <= 0 || h <= 0 {
            return None;
        }
        unsafe {
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w;
            bi.bmiHeader.biHeight = -h;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            let dc = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() {
                DeleteDC(dc);
                return None;
            }
            let previo = SelectObject(dc, bmp);
            Some(Lienzo { dc, bmp, previo, bits: bits as *mut u8, w, h })
        }
    }

    pub fn pixeles(&mut self) -> &mut [u8] {
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, self.w as usize * self.h as usize * 4)
        }
    }

    pub fn recortar(&mut self, r: RECT) -> Imagen {
        let ancho = self.w as usize * 4;
        let (x, w) = (r.left as usize * 4, (r.right - r.left) as usize * 4);
        let px = self.pixeles();
        let mut bgrx = Vec::with_capacity(w * (r.bottom - r.top) as usize);
        for y in r.top as usize..r.bottom as usize {
            bgrx.extend_from_slice(&px[y * ancho + x..y * ancho + x + w]);
        }
        Imagen { w: r.right - r.left, h: r.bottom - r.top, bgrx }
    }
}

impl Drop for Lienzo {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previo);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

/// Copia todos los monitores. Devuelve la esquina del escritorio virtual y la copia.
pub fn capturar() -> Option<(i32, i32, Lienzo)> {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let l = Lienzo::nuevo(GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN))?;
        let pantalla = GetDC(null_mut());
        let ok = BitBlt(l.dc, 0, 0, l.w, l.h, pantalla, x, y, SRCCOPY);
        ReleaseDC(null_mut(), pantalla);
        (ok != 0).then_some((x, y, l))
    }
}

/// Rectángulos de las ventanas visibles, de la más cercana a la más lejana,
/// en coordenadas de la captura.
pub fn ventanas(vx: i32, vy: i32, w: i32, h: i32) -> Vec<RECT> {
    unsafe extern "system" fn cada(hwnd: HWND, l: LPARAM) -> BOOL {
        let lista = &mut *(l as *mut Vec<RECT>);
        if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return 1;
        }
        let mut oculta = 0u32;
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut oculta as *mut _ as _, 4);
        // Las ventanas que dejan pasar el ratón son capas invisibles de otros programas
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if oculta != 0 || ex & WS_EX_TRANSPARENT != 0 {
            return 1;
        }
        let mut r: RECT = std::mem::zeroed();
        let tam = size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut r as *mut _ as _, tam) != 0 {
            GetWindowRect(hwnd, &mut r);
        }
        lista.push(r);
        1
    }
    let mut lista: Vec<RECT> = Vec::new();
    unsafe { EnumWindows(Some(cada), &mut lista as *mut _ as LPARAM) };
    for r in &mut lista {
        r.left = (r.left - vx).max(0);
        r.top = (r.top - vy).max(0);
        r.right = (r.right - vx).min(w);
        r.bottom = (r.bottom - vy).min(h);
    }
    lista.retain(|r| r.right - r.left > 1 && r.bottom - r.top > 1);
    lista
}
