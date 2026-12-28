# Snipshot

Herramienta ligera, rápida y nativa de capturas de pantalla para **Windows**, escrita **100 % en Rust**. Permite capturar cualquier región de la pantalla, anotar sobre la imagen en tiempo real, extraer texto mediante OCR nativo de Windows, copiar colores en formato HEX y buscar en Google Lens con un solo clic.

## Capturas de pantalla

<!-- Crea una carpeta `docs/screenshots/` en la raíz del proyecto y guarda allí tus imágenes -->

| Overlay de recorte y lupa HEX | Editor de anotaciones y OCR |
| :---: | :---: |
| ![Overlay de recorte](docs/screenshots/overlay.png) | ![Vista previa y OCR](docs/screenshots/preview-ocr.png) |

| Configuración (Español / English) | Ventana «Acerca de» |
| :---: | :---: |
| ![Configuración](docs/screenshots/settings.png) | ![Acerca de](docs/screenshots/about.png) |

| Google Lens — Desde la vista previa | Google Lens — Búsqueda automática en el navegador |
| :---: | :---: |
| <img src="docs/screenshots/GoogleLents1.png" width="420" alt="Google Lens en Snipshot" /> | <img src="docs/screenshots/GoogleLents2.png" width="420" alt="Google Lens en el navegador" /> |

## Características

- **Captura rápida y bandeja del sistema**
  - Clic izquierdo en el icono de la bandeja para capturar al instante.
  - Clic derecho para abrir el menú contextual (*Tome una captura de pantalla*, *Opciones*, *Acerca de*, *Salir*).
  - **Atajo global configurable** (por defecto `Ctrl + Shift + S`), con opción de elegir atajos predefinidos o grabar cualquier combinación de teclas.
  - Soporte para **múltiples monitores**.
- **Lupa de color HEX integrada**
  - Durante la selección del área, muestra una lupa píxel a píxel con coordenadas y código hexadecimal (`#RRGGBB`).
  - Pulsa `H` para copiar el color bajo el cursor al portapapeles.
- **Editor de anotaciones en tiempo real**
  - Herramientas vectoriales: **Seleccionar / mover texto**, **Lápiz**, **Línea**, **Flecha**, **Rectángulo**, **Círculo / elipse**, **Marcador semitransparente**, **Difuminado (Blur)** y **Texto multilínea** (con negrita y tamaño ajustable).
  - Paleta de colores, grosor/tamaño dinámico con `Ctrl + Rueda del ratón` y soporte completo de **Deshacer / Rehacer**.
- **Pestañas múltiples**
  - Realiza varias capturas seguidas sin perder tus anotaciones ni el texto OCR de las anteriores.
- **OCR nativo de Windows**
  - Extrae texto de la imagen en memoria usando `Windows.Media.Ocr` (sin depender de APIs externas ni enviar datos a la nube).
  - Selector de idioma OCR (por ejemplo, `es-ES`, `en-US`, según los paquetes instalados en Windows).
  - Resaltado verde sobre las palabras detectadas y panel inferior editable con botón para copiar todo el texto.
- **Búsqueda en Google Lens (`Ctrl + G`)**
  - Copia la imagen al portapapeles, abre Google Lens en el navegador y pega la imagen automáticamente.
- **Bilingüe: Español / English**
  - **Español** por defecto.
  - Opción en **Opciones → Idioma** para cambiar **toda la interfaz** (menú de bandeja, overlay, lupa HEX, vista previa, tooltips, notificaciones, cuadros de diálogo y ventana *Acerca de*) entre **Español** e **English** al instante.
- **Inicio automático con Windows**
  - Activable o desactivable desde *Opciones*, guardado de forma persistente en `%APPDATA%\snipshot\config.cfg`.

## Atajos de teclado

### En el overlay de captura
| Atajo | Acción |
| :--- | :--- |
| `Arrastrar clic izq.` | Seleccionar región de captura |
| `H` | Copiar color HEX bajo el cursor |
| `Esc` | Cancelar captura |

### En la vista previa / editor
| Atajo | Acción |
| :--- | :--- |
| `Ctrl + C` | Copiar imagen al portapapeles y cerrar |
| `Ctrl + S` | Guardar captura como PNG |
| `Ctrl + G` | Buscar imagen en Google Lens |
| `Ctrl + Z` | Deshacer última anotación |
| `Ctrl + Y` / `Ctrl + Shift + Z` | Rehacer anotación |
| `Ctrl + Rueda del ratón` | Ajustar grosor, bloque de difuminado o tamaño de fuente |
| `Ctrl + Enter` | Fijar el texto en edición |
| `Esc` | Cancelar texto en edición o cerrar ventana |

## Requisitos

- **Sistema operativo:** Windows 10 / 11
- **Rust:** toolchain estable (`cargo` y `rustc`)
- **OCR:** al menos un paquete de idioma instalado en Windows para que `Windows.Media.Ocr` detecte texto en ese idioma.

## Compilar y ejecutar

```bash
# Modo desarrollo (con salida de consola)
cargo run

# Ejecutable final optimizado (sin ventana de consola)
cargo build --release
```

El ejecutable final se genera en:

```text
target/release/snipshot.exe
```

## Configuración

Los ajustes se guardan automáticamente en:

```text
%APPDATA%\snipshot\config.cfg
```

Ejemplo de archivo de configuración:

```ini
hotkey=Ctrl+Shift+S
launch_on_startup=false
language=es
```

## Tecnologías utilizadas

- **[Rust](https://www.rust-lang.org/)** — Lenguaje principal
- **[winit](https://github.com/rust-windowing/winit)** — Gestión de ventanas y eventos
- **[egui](https://github.com/emilk/egui)** — Interfaz gráfica
- **[tray-icon](https://github.com/tauri-apps/tray-icon)** — Icono y menú en la bandeja del sistema
- **[global-hotkey](https://github.com/tauri-apps/global-hotkey)** — Atajos globales
- **[image](https://github.com/image-rs/image)** — Procesamiento y recorte de imágenes
- **`Windows.Media.Ocr`** — Reconocimiento óptico de caracteres nativo de Windows
- **[arboard](https://github.com/1Password/arboard)**, **[rfd](https://github.com/PolyMeilex/rfd)** y **[notify-rust](https://github.com/hoodie/notify-rust)** — Portapapeles, diálogos nativos y notificaciones


## Descarga

Elige la opción que prefieras para Windows:

[![Descargar Instalador](https://img.shields.io/badge/Instalador-Snipshot_Setup_v0.1.0-6366F1?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/luisprado89/snipshot/releases/latest/download/Snipshot-Setup-v0.1.0.exe)
[![Descargar Portable](https://img.shields.io/badge/Portable-snipshot.exe-475569?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/luisprado89/snipshot/releases/latest/download/snipshot.exe)

| Versión | Archivo | ¿Cuál elegir? |
| :--- | :--- | :--- |
| **Instalador (Recomendado)** | `Snipshot-Setup-v0.1.0.exe` | Ideal para el día a día. Instala el programa en una carpeta segura del sistema (sin pedir permisos de administrador) para evitar que lo borres por accidente o olvides dónde lo guardaste. Incluye acceso directo en el Menú Inicio, opción de arranque con Windows y desinstalador limpio. |
| **Portable (Sin instalación)** | `snipshot.exe` | Perfecto si solo quieres probarlo rápido o llevarlo en un USB. Descárgalo, ejecútalo y listo: no instala nada ni toca el registro. *(Solo procura no borrar el archivo si lo usas con frecuencia).* |

> **Nota:** Tras abrir o instalar Snipshot, **no se abrirá ninguna ventana principal**; el programa queda minimizado en la bandeja del sistema (junto al reloj de Windows). Pulsa **`Ctrl + Shift + S`** para realizar tu primera captura.  
> También puedes ver todas las versiones en la [página de Releases](https://github.com/luisprado89/snipshot/releases).
> 
> ## Autor

© 2026 Luis Darwin Prado Cisneros — Proyecto personal desarrollado en Rust.
