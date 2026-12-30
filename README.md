# Captura

Capturador de región mínimo para Windows. Pulsa `ImprPant`, arrastra un rectángulo y suelta:
la imagen queda en el portapapeles y guardada en `Imágenes\Screenshots\AAAA-MM\`.

Un ejecutable de 1,3 MB, sin instalador y con unos pocos MB de memoria en reposo.

## Instalar

1. Descarga `captura-windows.zip` de la [última versión](../../releases/latest) y descomprímelo donde quieras.
2. Abre `captura.exe`. Windows puede avisar de que el editor es desconocido, porque no está firmado.

## Usar

- **Arrastrar**: captura la región. **Clic**: captura la ventana bajo el cursor. **Esc o clic derecho**: cancela.
- **Icono de la bandeja**: clic izquierdo captura; clic derecho abre el menú con los ajustes.
- Formatos: WebP y JPEG XL. Este último necesita `cjxl.exe` junto a `captura.exe` (viene en el zip).
- Las opciones avanzadas (patrón del nombre, esfuerzo de compresión) están en `config.txt`.

Solo se conecta a internet cuando pulsas "Buscar actualizaciones".

## Código

| Archivo | Qué hace |
|---|---|
| `src/main.rs` | Tecla, bandeja y flujo completo (`capturar_region`: aquí se añaden pasos) |
| `src/pantalla.rs` | Copia de la pantalla y detección de ventanas |
| `src/seleccion.rs` | Selector, lupa y etiqueta de tamaño |
| `src/salida.rs` | Portapapeles, WebP y JPEG XL |
| `src/ajustes.rs` | Ventana de ajustes |
| `src/sonido.rs` | Sonido de captura |
| `src/actualizar.rs` | Actualizaciones desde GitHub |
| `src/config.rs` | Lectura y escritura de `config.txt` |

Compilar: hacen falta Rust (`stable-x86_64-pc-windows-gnu`) y MinGW-w64. `compilar.ps1` los busca en
`~\.cargo` y `~\.winlibs`. Con `CAPTURA_TIEMPOS=1` escribe en stderr lo que tarda cada paso.

**Publicar una versión**: sube el número en `Cargo.toml`, compila para actualizar `Cargo.lock`, haz commit y luego
`git tag v0.3.0` y `git push origin main v0.3.0`. GitHub Actions compila y publica.

## Créditos

Sonidos hechos con muestras de [VCSL](https://github.com/sgossner/VCSL) (CC0), reducidas a unos 13 KB cada una con
`herramientas/sonidos.py`. Usa [libwebp](https://chromium.googlesource.com/webm/libwebp) y el `cjxl` de
[libjxl](https://github.com/libjxl/libjxl).
