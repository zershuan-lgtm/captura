//! Todos los textos que ve el usuario, en español e inglés.
//!
//! Reglas (las comprueba el test del final): los botones son verbo y objeto, tres palabras como
//! máximo; los títulos de aviso, seis; siempre "captura", nunca "imagen" ni "pantallazo";
//! sin exclamaciones, disculpas ni adjetivos de venta.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

static INGLES: AtomicBool = AtomicBool::new(false);

pub fn ingles() -> bool {
    INGLES.load(Relaxed)
}

/// `None`: el idioma de Windows. Todo lo que no sea español se muestra en inglés.
pub fn fijar(ingles: Option<bool>) {
    let espanol = || unsafe { GetUserDefaultUILanguage() } & 0x3FF == 0x0A;
    INGLES.store(ingles.unwrap_or_else(|| !espanol()), Relaxed);
}

#[derive(Clone, Copy)]
pub struct Texto(&'static str, &'static str);

impl Texto {
    pub fn t(&self) -> &'static str {
        if ingles() { self.1 } else { self.0 }
    }

    /// Con `{}` sustituido por `valor`.
    pub fn con(&self, valor: impl std::fmt::Display) -> String {
        self.t().replacen("{}", &valor.to_string(), 1)
    }
}

macro_rules! textos {
    ($($grupo:ident { $($n:ident: $es:literal, $en:literal;)* })*) => {
        $($(pub const $n: Texto = Texto($es, $en);)*)*
        #[cfg(test)]
        const TODOS: &[(&str, &str, &str)] = &[$($((stringify!($grupo), $es, $en),)*)*];
    };
}

textos! {
    boton {
        // Menú del icono
        CAPTURAR_REGION: "Capturar región", "Capture region";
        ABRIR_CARPETA: "Abrir carpeta", "Open folder";
        ABRIR_AJUSTES: "Abrir ajustes", "Open settings";
        EDITAR_CONFIG: "Editar config.txt", "Edit config.txt";
        RECARGAR_AJUSTES: "Recargar ajustes", "Reload settings";
        CERRAR_CAPTURA: "Cerrar Captura", "Close Captura";
        // Ajustes
        PULSAR_TECLA: "Pulsa una tecla", "Press a key";
        ELEGIR_OTRA_TECLA: "Elegir otra tecla", "Choose another key";
        CAMBIAR_CARPETA: "Cambiar carpeta", "Change folder";
        BUSCAR_ACTUALIZACIONES: "Buscar actualizaciones", "Check for updates";
        BUSCANDO: "Buscando…", "Checking…";
        INSTALAR_VERSION: "Instalar versión {}", "Install version {}";
        INSTALANDO: "Instalando…", "Installing…";
        INSTALAR_CAPTURA: "Instalar Captura", "Install Captura";
        // Avisos
        CERRAR_AVISO: "Cerrar aviso", "Close notice";
        CAMBIAR_TECLA: "Cambiar tecla", "Change key";
        CAMBIAR_FORMATO: "Cambiar formato", "Change format";
        ELEGIR_CARPETA: "Elegir carpeta", "Choose folder";
        COPIAR_CAPTURA: "Copiar captura", "Copy capture";
        REPETIR_CAPTURA: "Repetir captura", "Repeat capture";
        REPETIR_CAMBIO: "Repetir cambio", "Repeat change";
        REPETIR_BUSQUEDA: "Repetir búsqueda", "Repeat check";
        REPETIR_INSTALACION: "Repetir instalación", "Repeat installation";
        ABRIR_DESCARGAS: "Abrir descargas", "Open downloads";
        ABRIR_CAPTURA: "Abrir Captura", "Open Captura";
        DESINSTALAR_CAPTURA: "Desinstalar Captura", "Uninstall Captura";
        CONSERVAR_CAPTURA: "Conservar Captura", "Keep Captura";
        REPETIR_DESINSTALACION: "Repetir desinstalación", "Repeat uninstall";
    }
    ajuste {
        TITULO_AJUSTES: "Ajustes de Captura", "Captura settings";
        TECLA: "Capturar con", "Capture with";
        CLIC_TECLA: "Haz clic para cambiar la tecla", "Click to change the key";
        ESC_TECLA: "Esc para dejar la anterior", "Esc to keep the current one";
        TECLA_OCUPADA: "Otro programa usa esa tecla", "Another program uses that key";
        IMPR_PANT: "Impr Pant", "Print Screen";
        // Categorías
        SELECCION: "Al seleccionar", "While selecting";
        SONIDO: "Sonido", "Sound";
        DESTINO: "Destino", "Destination";
        FORMATO: "Formato", "Format";
        GENERAL: "General", "General";
        // Ajustes de cada una
        LUPA: "Lupa junto al cursor", "Magnifier by cursor";
        OSCURECER: "Oscurecer la pantalla", "Dim the screen";
        AL_CAPTURAR: "Al capturar", "On capture";
        VOLUMEN: "Volumen", "Volume";
        COPIAR: "Copiar al portapapeles", "Copy to clipboard";
        CARPETA: "Carpeta", "Folder";
        SUBCARPETAS: "Subcarpetas", "Subfolders";
        NOMBRE: "Nombre del archivo", "File name";
        GUARDAR_COMO: "Guardar como", "Save as";
        CALIDAD_WEBP: "Calidad WebP", "WebP quality";
        CALIDAD_JXL: "Calidad JPEG XL", "JPEG XL quality";
        IDIOMA: "Idioma", "Language";
        ABRIR_INICIO: "Iniciar con Windows", "Start with Windows";
        VERSION: "Versión {}", "Version {}";
        MENU_INICIO: "Menú Inicio", "Start menu";
    }
    opcion {
        SI: "Sí", "On";
        NO: "No", "Off";
        F_WEBP: "WebP", "WebP";
        F_JXL: "JPEG XL", "JPEG XL";
        F_AMBOS: "WebP y JPEG XL", "WebP and JPEG XL";
        NINGUNO: "Ninguno", "None";
        OBTURADOR: "Obturador", "Shutter";
        INTERRUPTOR: "Interruptor", "Switch";
        MADERA: "Madera", "Wood";
        PIEDRA: "Piedra", "Stone";
        GOTA: "Gota", "Drop";
        VIDRIO: "Vidrio", "Glass";
        CADA_MES: "Una por mes", "One per month";
        CADA_DIA: "Una por día", "One per day";
        NINGUNA: "Ninguna", "None";
        A_MEDIDA: "A medida", "Custom";
        POR_FECHA: "Fecha", "Date";
        POR_PROGRAMA: "Fecha y programa", "Date and program";
        POR_NUMERO: "Fecha y número", "Date and number";
        AL_AZAR: "Al azar", "Random";
        // Nombre de archivo cuando no hay ningún programa debajo
        PANTALLA: "pantalla", "screen";
    }
    notificacion {
        ICONO: "Captura: clic para capturar", "Captura: click to capture";
        AL_DIA: "{}, la última", "{}, the latest";
        DISPONIBLE: "{} disponible", "{} available";
        INSTALADA: "{} recién instalada", "{} just installed";
    }
    titulo {
        E_TECLA: "No se puede usar {}", "{} can't be used";
        E_CONFIG: "config.txt tiene un error", "config.txt has an error";
        E_LEER: "No se leyeron los ajustes", "Settings weren't read";
        E_AJUSTE: "El ajuste no se guardó", "The setting wasn't saved";
        E_PANTALLA: "La captura no se hizo", "The capture wasn't taken";
        E_COPIAR: "La captura no se copió", "The capture wasn't copied";
        E_GUARDAR: "La captura no se guardó", "The capture wasn't saved";
        E_FORMATO: "No se guardó en {}", "It wasn't saved as {}";
        E_CARPETA: "La carpeta no se abrió", "The folder didn't open";
        E_EDITAR: "config.txt no se abrió", "config.txt didn't open";
        E_INICIO: "El inicio con Windows no cambió", "Startup with Windows didn't change";
        E_BUSCAR: "No se buscaron actualizaciones", "Updates weren't checked";
        E_ACTUALIZAR: "La actualización no se instaló", "The update wasn't installed";
        E_REABRIR: "La versión nueva no se abrió", "The new version didn't open";
        E_INSTALAR: "Captura no se instaló", "Captura wasn't installed";
        E_DESINSTALAR: "Captura no se desinstaló", "Captura wasn't uninstalled";
        P_DESINSTALAR: "¿Desinstalar Captura?", "Uninstall Captura?";
    }
    causa {
        C_TECLA: "Otro programa ya usa esa tecla. Elige otra o cierra ese programa.", "Another program already uses that key. Choose another one or close that program.";
        C_LINEA: "Se ignoró esta línea: {}", "This line was ignored: {}";
        C_PANTALLA: "Windows no dio acceso a la pantalla.", "Windows didn't give access to the screen.";
        C_PORTAPAPELES: "Otro programa está usando el portapapeles.", "Another program is using the clipboard.";
        C_MEMORIA: "No queda memoria suficiente.", "There isn't enough memory left.";
        C_FALTA_CARPETA: "La carpeta o el disco no existe.", "The folder or drive doesn't exist.";
        C_FALTA_CARPETA_ELEGIR: "Elige una carpeta para no perderla.", "Choose a folder so you don't lose it.";
        C_PERMISO: "Windows no permite escribir en esa carpeta.", "Windows doesn't allow writing to that folder.";
        C_DISCO_LLENO: "El disco está lleno.", "The disk is full.";
        C_EN_USO: "Otro programa está usando el archivo.", "Another program is using the file.";
        C_WINDOWS: "Windows devolvió el error {}.", "Windows returned error {}.";
        C_CJXL_FALTA: "Falta cjxl.exe en la carpeta de Captura. Viene en captura-windows.zip.", "cjxl.exe is missing from the Captura folder. It comes in captura-windows.zip.";
        C_CJXL: "cjxl.exe terminó con un error.", "cjxl.exe ended with an error.";
        C_WEBP_TAMANO: "WebP admite 16383 píxeles por lado como máximo.", "WebP allows up to 16383 pixels per side.";
        C_WEBP: "WebP devolvió el error {}.", "WebP returned error {}.";
        C_OTRO_FORMATO: "La captura sí se guardó en {}.", "The capture was saved as {}.";
        C_CONEXION: "No hay conexión con GitHub. Revisa tu red.", "There's no connection to GitHub. Check your network.";
        C_GITHUB: "GitHub respondió con el código {}.", "GitHub responded with code {}.";
        C_RESPUESTA: "La respuesta de GitHub no es válida.", "The response from GitHub isn't valid.";
        C_CORTE: "La descarga se interrumpió.", "The download was interrupted.";
        C_HUELLA: "El archivo descargado no coincide con el publicado.", "The downloaded file doesn't match the published one.";
        C_ABIERTA: "Captura sigue abierta. Ciérrala antes de continuar.", "Captura is still open. Close it before you continue.";
        C_ACCESO: "Windows no creó el acceso del menú Inicio (error {}).", "Windows didn't create the Start menu shortcut (error {}).";
        C_REGISTRO: "Windows rechazó el cambio en el registro (error {}).", "Windows rejected the registry change (error {}).";
        C_DESINSTALAR: "Se borran el programa y sus ajustes. Tus capturas se conservan.", "The program and its settings are deleted. Your captures are kept.";
        DESCRIPCION: "Captura una región de la pantalla", "Capture a region of the screen";
        DIALOGO_CARPETA: "Elige dónde guardar las capturas", "Choose where to save captures";
    }
}

/// La causa de un fallo de archivos, sin el texto técnico del sistema.
pub fn causa(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match (e.kind(), e.raw_os_error()) {
        (_, Some(32 | 33)) => C_EN_USO.t().into(),
        (NotFound, _) => C_FALTA_CARPETA.t().into(),
        (PermissionDenied, _) => C_PERMISO.t().into(),
        (StorageFull, _) => C_DISCO_LLENO.t().into(),
        (_, Some(n)) => C_WINDOWS.con(n),
        _ => C_WINDOWS.con(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cumplen_las_reglas() {
        let prohibidas = ["imagen", "pantallazo", "ups", "oh,", "salió mal", "perdón", "lo sentimos", "potente", "intuitiv",
            "fácil", "rápid", "inteligente", "bienvenid", "listo", "genial", "image", "screenshot", "oops", "sorry",
            "went wrong", "powerful", "easy", "easily", "fast", "smart", "welcome", "great"];
        for (grupo, es, en) in TODOS {
            for t in [es, en] {
                let maximo = match *grupo { "boton" => 3, "notificacion" => 6, "titulo" => 6, _ => 99 };
                assert!(t.split_whitespace().count() <= maximo, "{grupo}, demasiado largo: {t}");
                let m = t.to_lowercase();
                assert!(!m.contains(['!', '¡']), "{t}");
                assert!(!prohibidas.iter().any(|p| m.split(|c: char| !c.is_alphanumeric() && c != ',').any(|w| w.starts_with(p)) || (p.contains(' ') && m.contains(p))), "{t}");
            }
            assert_eq!(es.matches("{}").count(), en.matches("{}").count(), "{es}");
        }
    }
}
