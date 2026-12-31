//! Configuración: un `config.txt` de líneas `clave = valor` junto al .exe.

use crate::aviso::Aviso;
use crate::textos;
use std::path::PathBuf;
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

const POR_DEFECTO: &str = include_str!("config_por_defecto.txt");
/// Los mismos valores, con los comentarios en inglés.
const POR_DEFECTO_EN: &str = include_str!("config_por_defecto_en.txt");

fn por_defecto() -> &'static str {
    if textos::ingles() { POR_DEFECTO_EN } else { POR_DEFECTO }
}

#[derive(Clone)]
pub struct Config {
    /// `None`: el idioma de Windows.
    pub ingles: Option<bool>,
    pub mods: u32,
    pub tecla: u32,
    pub carpeta: String,
    pub subcarpeta: String,
    pub nombre: String,
    pub webp: bool,
    pub jxl: bool,
    pub webp_calidad: f32,
    pub webp_esfuerzo: i32,
    pub jxl_calidad: f32,
    pub jxl_esfuerzo: i32,
    pub portapapeles: bool,
    pub lupa: bool,
    pub oscurecer: u32,
    pub sonido: String,
    pub volumen: u32,
}

pub fn ruta() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    exe.with_file_name("config.txt")
}

/// Lee la configuración. Si hay errores devuelve igualmente una configuración
/// utilizable, junto con los avisos de lo que está mal.
pub fn cargar() -> (Config, Vec<Aviso>) {
    let mut avisos = Vec::new();
    let mut errores = Vec::new();
    let mut c = Config {
        ingles: None, mods: 0, tecla: 0, carpeta: String::new(), subcarpeta: String::new(), nombre: String::new(),
        webp: true, jxl: false, webp_calidad: 75.0, webp_esfuerzo: 4, jxl_calidad: 90.0,
        jxl_esfuerzo: 4, portapapeles: true, lupa: true, oscurecer: 20,
        sonido: String::new(), volumen: 50,
    };
    aplicar(&mut c, POR_DEFECTO, &mut errores);
    match std::fs::read_to_string(ruta()) {
        Ok(t) => aplicar(&mut c, &t, &mut errores),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if let Err(e) = std::fs::write(ruta(), por_defecto()) {
                avisos.push(Aviso::nuevo(textos::E_AJUSTE.t(), textos::causa(&e), textos::RECARGAR_AJUSTES, crate::M_RECARGAR));
            }
        }
        Err(e) => avisos.push(Aviso::nuevo(textos::E_LEER.t(), textos::causa(&e), textos::RECARGAR_AJUSTES, crate::M_RECARGAR)),
    }
    textos::fijar(c.ingles);
    if let Some(linea) = errores.first() {
        avisos.push(Aviso::nuevo(textos::E_CONFIG.t(), textos::C_LINEA.con(linea), textos::EDITAR_CONFIG, crate::M_CONFIG));
    }
    (c, avisos)
}

/// No valen en nombres de archivo. Con ":" Windows guardaría la imagen en un flujo oculto.
const PROHIBIDOS: [char; 7] = ['<', '>', ':', '"', '|', '?', '*'];

fn aplicar(c: &mut Config, texto: &str, errores: &mut Vec<String>) {
    for linea in texto.trim_start_matches('\u{feff}').lines() {
        let linea = linea.trim();
        if linea.is_empty() || linea.starts_with('#') {
            continue;
        }
        let ok = linea.split_once('=').and_then(|(k, v)| poner(c, k.trim(), v.trim()));
        if ok.is_none() {
            errores.push(linea.to_string());
        }
    }
}

fn poner(c: &mut Config, clave: &str, v: &str) -> Option<()> {
    fn num<T: std::str::FromStr + PartialOrd>(v: &str, min: T, max: T) -> Option<T> {
        v.parse().ok().filter(|n| *n >= min && *n <= max)
    }
    fn si_no(v: &str) -> Option<bool> {
        match v.to_lowercase().as_str() {
            "si" | "sí" => Some(true),
            "no" => Some(false),
            _ => None,
        }
    }
    fn texto(v: &str) -> Option<String> {
        (!v.is_empty()).then(|| v.to_string())
    }
    match clave {
        "idioma" => {
            c.ingles = match v {
                "auto" => None,
                "es" => Some(false),
                "en" => Some(true),
                _ => return None,
            }
        }
        "tecla" => (c.mods, c.tecla) = leer_tecla(v)?,
        // Una ruta relativa dependería de desde dónde se abra el programa
        "carpeta" => c.carpeta = Some(expandir_entorno(v)).filter(|r| std::path::Path::new(r).is_absolute())?,
        "subcarpeta" => c.subcarpeta = Some(v).filter(|v| !v.contains(PROHIBIDOS) && !v.starts_with(['\\', '/']))?.to_string(),
        "nombre" => c.nombre = texto(v).filter(|v| !v.contains(PROHIBIDOS) && !v.contains(['\\', '/']))?,
        "formatos" => {
            let (mut webp, mut jxl) = (false, false);
            for f in v.split(',') {
                match f.trim().to_lowercase().as_str() {
                    "webp" => webp = true,
                    "jxl" => jxl = true,
                    _ => return None,
                }
            }
            (c.webp, c.jxl) = (webp, jxl);
        }
        "webp_calidad" => c.webp_calidad = num(v, 0.0, 100.0)?,
        "webp_esfuerzo" => c.webp_esfuerzo = num(v, 0, 6)?,
        "jxl_calidad" => c.jxl_calidad = num(v, 0.0, 100.0)?,
        "jxl_esfuerzo" => c.jxl_esfuerzo = num(v, 1, 9)?,
        "portapapeles" => c.portapapeles = si_no(v)?,
        "lupa" => c.lupa = si_no(v)?,
        "oscurecer" => c.oscurecer = num(v, 0, 90)?,
        "sonido" => c.sonido = crate::sonido::nombre(v)?.to_string(),
        "volumen" => c.volumen = num(v, 0, 100)?,
        _ => return None,
    }
    Some(())
}

/// "Ctrl+Shift+S", "ImprPant", "F9"... -> (modificadores, código de tecla)
fn leer_tecla(v: &str) -> Option<(u32, u32)> {
    let (mut mods, mut tecla) = (0, None);
    for p in v.split('+') {
        let p = p.trim().to_uppercase();
        match p.as_str() {
            "CTRL" => mods |= MOD_CONTROL,
            "ALT" => mods |= MOD_ALT,
            "SHIFT" | "MAYUS" => mods |= MOD_SHIFT,
            "WIN" => mods |= MOD_WIN,
            _ if tecla.is_some() => return None,
            "IMPRPANT" | "PRINTSCREEN" => tecla = Some(VK_SNAPSHOT as u32),
            _ if p.len() == 1 && p.as_bytes()[0].is_ascii_alphanumeric() => {
                tecla = Some(p.as_bytes()[0] as u32)
            }
            _ => {
                let n: u32 = p.strip_prefix('F')?.parse().ok()?;
                tecla = (1..=24).contains(&n).then(|| VK_F1 as u32 + n - 1);
                tecla?;
            }
        }
    }
    Some((mods, tecla?))
}

/// Lo contrario de `leer_tecla`. `None` si no sirve como tecla de captura:
/// una letra sola dejaría de poder escribirse en los demás programas.
pub fn texto_tecla(mods: u32, vk: u32) -> Option<String> {
    let tecla = match vk {
        v if v == VK_SNAPSHOT as u32 => "ImprPant".to_string(),
        v if (VK_F1 as u32..=VK_F24 as u32).contains(&v) => format!("F{}", v - VK_F1 as u32 + 1),
        v if v < 128 && (v as u8 as char).is_ascii_alphanumeric() && !(v as u8 as char).is_ascii_lowercase()
            && mods & !MOD_SHIFT != 0 => (v as u8 as char).to_string(),
        _ => return None,
    };
    let mut s = String::new();
    for (m, t) in [(MOD_CONTROL, "Ctrl+"), (MOD_ALT, "Alt+"), (MOD_SHIFT, "Shift+"), (MOD_WIN, "Win+")] {
        if mods & m != 0 {
            s += t;
        }
    }
    Some(s + &tecla)
}

/// La tecla como se la llama en el teclado, no como se escribe en config.txt.
pub fn tecla_visible(mods: u32, vk: u32) -> String {
    texto_tecla(mods, vk).unwrap_or_default().replace("ImprPant", textos::IMPR_PANT.t()).replace('+', " + ")
}

/// Cambia una clave en config.txt sin tocar comentarios ni el resto de líneas.
pub fn guardar_clave(clave: &str, valor: &str) -> std::io::Result<()> {
    let texto = match std::fs::read_to_string(ruta()) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => por_defecto().to_string(),
        Err(e) => return Err(e),
    };
    // Escribir aparte y renombrar: un corte a medias no deja el archivo vacío
    let tmp = ruta().with_extension("tmp");
    std::fs::write(&tmp, cambiar_clave(&texto, clave, valor))?;
    std::fs::rename(&tmp, ruta())
}

fn cambiar_clave(texto: &str, clave: &str, valor: &str) -> String {
    let nueva = format!("{clave} = {valor}");
    let mut hecha = false;
    let mut lineas: Vec<&str> = Vec::new();
    for l in texto.lines() {
        if !l.trim_start().starts_with('#') && l.split_once('=').is_some_and(|(k, _)| k.trim() == clave) {
            if !hecha {
                lineas.push(&nueva);
            }
            hecha = true;
        } else {
            lineas.push(l);
        }
    }
    if !hecha {
        lineas.push(&nueva);
    }
    lineas.join("\n") + "\n"
}

/// C:\Users\Ana\Pictures -> %USERPROFILE%\Pictures
pub fn abreviar(ruta: &str) -> String {
    match std::env::var("USERPROFILE").ok().and_then(|p| ruta.strip_prefix(&p).map(String::from)) {
        Some(r) if r.is_empty() || r.starts_with('\\') => format!("%USERPROFILE%{r}"),
        _ => ruta.to_string(),
    }
}

fn expandir_entorno(v: &str) -> String {
    // Lo que queda entre dos % es una variable si existe; si no, se deja como está
    let mut s = String::new();
    let mut resto = v;
    while let Some((antes, r)) = resto.split_once('%') {
        s += antes;
        match r.split_once('%').and_then(|(k, r)| Some((std::env::var(k).ok().filter(|_| !k.is_empty())?, r))) {
            Some((x, r)) => {
                s += &x;
                resto = r;
            }
            None => {
                s.push('%');
                resto = r;
            }
        }
    }
    s + resto
}

/// Sustituye %y %mo %d %h %mi %s, %ra{n} y %pn (programa), con la misma sintaxis que ShareX.
/// El contador %i se queda como está: depende de lo que haya en la carpeta.
pub fn expandir_patron(p: &str, programa: &str) -> String {
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    let mut s = p.to_string();
    while let Some(i) = s.find("%ra{") {
        let Some(f) = s[i..].find('}') else { break };
        let n = s[i + 4..i + f].parse().unwrap_or(10usize).min(64);
        s.replace_range(i..=i + f, &aleatorio(n));
    }
    // %mo y %mi antes que nada que empiece igual
    s.replace("%y", &format!("{:04}", t.wYear))
        .replace("%mo", &format!("{:02}", t.wMonth))
        .replace("%mi", &format!("{:02}", t.wMinute))
        .replace("%d", &format!("{:02}", t.wDay))
        .replace("%h", &format!("{:02}", t.wHour))
        .replace("%s", &format!("{:02}", t.wSecond))
        .replace("%pn", programa)
}

/// Parte un nombre por su contador: "a %i{3}b" -> ("a ", 3 cifras, "b").
pub fn contador(p: &str) -> Option<(&str, usize, &str)> {
    let (antes, resto) = p.split_once("%i")?;
    let cifras = resto.strip_prefix('{').and_then(|r| r.split_once('}')).and_then(|(n, r)| Some((n.parse().ok()?, r)));
    let (n, despues) = cifras.unwrap_or((1usize, resto));
    Some((antes, n.min(9), despues))
}

fn aleatorio(n: usize) -> String {
    use std::hash::{BuildHasher, Hasher};
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    (0..n)
        .map(|_| {
            // RandomState se siembra con el generador del sistema
            let r = std::collections::hash_map::RandomState::new().build_hasher().finish();
            ABC[(r % ABC.len() as u64) as usize] as char
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn por_defecto_es_valido() {
        let (c, e) = {
            let mut e = Vec::new();
            let (mut c, _) = cargar();
            aplicar(&mut c, POR_DEFECTO, &mut e);
            (c, e)
        };
        assert!(e.is_empty(), "{e:?}");
        assert_eq!((c.mods, c.tecla), (0, VK_SNAPSHOT as u32));
        assert!(c.webp && !c.jxl);
        assert!(!c.carpeta.contains('%'));
    }

    #[test]
    fn plantillas_iguales() {
        let valores = |t: &'static str| t.lines().filter(|l| !l.starts_with('#')).collect::<Vec<_>>();
        assert_eq!(valores(POR_DEFECTO), valores(POR_DEFECTO_EN));
    }

    #[test]
    fn teclas() {
        assert_eq!(leer_tecla("Ctrl+Shift+S"), Some((MOD_CONTROL | MOD_SHIFT, b'S' as u32)));
        assert_eq!(leer_tecla("F9"), Some((0, VK_F9 as u32)));
        for mala in ["Ctrl", "F25", "A+B", "", "ñ"] {
            assert_eq!(leer_tecla(mala), None, "{mala}");
        }
    }

    #[test]
    fn tecla_ida_y_vuelta() {
        for t in ["ImprPant", "F9", "Ctrl+Shift+S", "Alt+ImprPant", "Win+F24"] {
            let (m, v) = leer_tecla(t).unwrap();
            assert_eq!(texto_tecla(m, v).as_deref(), Some(t));
        }
        assert_eq!(texto_tecla(0, b'A' as u32), None);
        assert_eq!(texto_tecla(MOD_SHIFT, b'A' as u32), None);
        assert_eq!(texto_tecla(MOD_CONTROL, VK_NUMPAD1 as u32), None);
    }

    #[test]
    fn cambiar_clave_respeta_lo_demas() {
        let t = "# lupa = x\nlupa = si\nnombre = a\n";
        assert_eq!(cambiar_clave(t, "lupa", "no"), "# lupa = x\nlupa = no\nnombre = a\n");
        assert_eq!(cambiar_clave(t, "volumen", "3"), format!("{t}volumen = 3\n"));
    }

    #[test]
    fn patrones() {
        let s = expandir_patron("%y-%mo %pn", "a%d");
        assert_eq!((s.len(), s.as_bytes()[4], &s[7..]), (11, b'-', " a%d"));
        let r = expandir_patron("%ra{10}", "");
        assert!(r.len() == 10 && r.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_ne!(r, expandir_patron("%ra{10}", ""));
        assert_eq!(contador("a %i{3}b"), Some(("a ", 3, "b")));
        assert_eq!(contador("%i"), Some(("", 1, "")));
        assert_eq!(contador("%mi"), None);
    }

    #[test]
    fn rutas() {
        let casa = std::env::var("USERPROFILE").unwrap();
        assert_eq!(expandir_entorno("%userprofile%\\x"), format!("{casa}\\x"));
        for igual in ["C:\\100%", "C:\\a%no_existe_%b", "C:\\%%", ""] {
            assert_eq!(expandir_entorno(igual), igual);
        }
        let (mut c, _) = cargar();
        for (k, v, ok) in [
            ("carpeta", "capturas", false), ("carpeta", "%NO_EXISTE_%\\x", false), ("carpeta", "D:\\", true),
            ("nombre", "%h:%mi", false), ("nombre", "a/b", false), ("nombre", "%y-%mo %i{3}", true),
            ("subcarpeta", "\\x", false), ("subcarpeta", "%y\\%mo", true), ("subcarpeta", "", true),
        ] {
            assert_eq!(poner(&mut c, k, v).is_some(), ok, "{k} = {v}");
        }
    }

    #[test]
    fn valores_malos_se_avisan() {
        let (mut c, _) = cargar();
        let mut e = Vec::new();
        aplicar(&mut c, "webp_calidad = 200\nformatos = png\nxxx = 1\nlupa = no", &mut e);
        assert_eq!(e.len(), 3);
        assert!(!c.lupa);
    }
}
