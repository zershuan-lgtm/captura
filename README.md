# Captura

Capturador de región mínimo para Windows. Pulsa `ImprPant`, arrastra un rectángulo y suelta:
la imagen queda en el portapapeles y guardada en `Imágenes\Screenshots\AAAA-MM\`.

Un ejecutable de 1,3 MB, sin dependencias y con unos pocos MB de memoria en reposo.

## Instalar

1. Descarga `captura-windows.zip` de la [última versión](../../releases/latest) y descomprímelo donde quieras.
2. Abre `captura.exe`. Windows puede avisar de que el editor es desconocido, porque no está firmado.
3. Opcional: en los ajustes pulsa **Instalar**. Queda en el menú Inicio y en la búsqueda, y se quita desde
   Configuración > Aplicaciones. También vale `captura.exe --instalar`.

## Usar

- **Arrastrar**: captura la región. **Clic**: captura la ventana bajo el cursor. **Esc o clic derecho**: cancela.
- **Icono de la bandeja**: clic izquierdo captura; clic derecho abre el menú con los ajustes.
- La copia al portapapeles se puede desactivar en los ajustes; el archivo se guarda siempre.
- Formatos: WebP y JPEG XL. Este último necesita `cjxl.exe` junto a `captura.exe` (viene en el zip).
- **Nombre de los archivos**, a elegir en los ajustes. Los tres primeros se ordenan solos por fecha:
  - Fecha: `2026-12-30 15.42.07.webp`
  - Programa: `2026-12-30 15.42.07 chrome.webp`, para buscar por programa
  - Número: `2026-12-30 001.webp`, empieza de nuevo cada día
  - Azar: `k3VbT9xQ2m.webp`, no revela cuándo se hizo
- **Idioma**: español o inglés, en los ajustes. Al principio usa el de Windows.
- Las opciones avanzadas (patrón del nombre a medida, esfuerzo de compresión) están en `config.txt`.

Solo se conecta a internet cuando pulsas "Buscar actualizaciones".

## Código

| Archivo | Qué hace |
|---|---|
| `src/main.rs` | Tecla, bandeja y flujo completo (`capturar_region`: aquí se añaden pasos) |
| `src/pantalla.rs` | Copia de la pantalla y detección de ventanas |
| `src/seleccion.rs` | Selector, lupa y etiqueta de tamaño |
| `src/salida.rs` | Portapapeles, WebP y JPEG XL |
| `src/ajustes.rs` | Ventana de ajustes |
| `src/aviso.rs` | Avisos de error, con el botón que los resuelve |
| `src/dibujo.rs` | Colores, texto y botones que comparten las ventanas |
| `src/textos.rs` | Todos los textos, en español e inglés |
| `src/sonido.rs` | Sonido de captura |
| `src/actualizar.rs` | Actualizaciones desde GitHub |
| `src/instalar.rs` | Instalación y desinstalación |
| `src/config.rs` | Lectura y escritura de `config.txt` |

Compilar: hacen falta Rust (`stable-x86_64-pc-windows-gnu`) y MinGW-w64. `compilar.ps1` los busca en
`~\.cargo` y `~\.winlibs`. Con `CAPTURA_TIEMPOS=1` escribe en stderr lo que tarda cada paso.

**Publicar una versión**: sube el número en `Cargo.toml`, compila para actualizar `Cargo.lock`, haz commit y luego
`git tag v0.3.0` y `git push origin main v0.3.0`. GitHub Actions compila y publica.

## Créditos

Los sonidos son grabaciones reales de [BigSoundBank](https://bigsoundbank.com) (Joseph Sardin, CC0), montadas con `herramientas/sonidos.py`: dos o tres tomas de cada objeto, guardadas sin pérdida (8-17 KB cada una). Usa [libwebp](https://chromium.googlesource.com/webm/libwebp) y el `cjxl` de
[libjxl](https://github.com/libjxl/libjxl).
