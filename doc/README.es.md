<p align="center">
  <img src="../assets/icon/capin_icon_1024.png" alt="Capin logo" width="160" />
</p>

# Capin

Capin es una herramienta de captura de pantalla, anotación, fijación, OCR, captura larga y grabación de pantalla para Windows 10+ y macOS 13+. Un solo atajo captura una región, una ventana o un elemento; anota en el sitio, fija el resultado, copia el texto reconocido, une páginas largas o graba un MP4: simple, rápido y nativo.

Las capturas de ventana conservan la sombra y el margen del sistema. Las capturas de región pueden definir su propio radio de esquina y sombra. La aplicación de bandeja consume unos 5 MB en reposo en Windows 11 (versión release); la memoria sube durante una captura y se estabiliza después. Todo se procesa localmente: sin subidas ni telemetría.

[English](../README.md) | [中文](README.zh-CN.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | Español | [Português](README.pt.md) | [Русский](README.ru.md)

## Instalación

**Windows** — Descarga `Capin_Windows_<arch>_v<version>_setup.exe` desde la [página de Releases](https://github.com/fynhq/capin/releases) y ejecútalo. El instalador instala por usuario y no requiere permisos de administrador; el paquete portable `..._<arch>_...zip` se extrae en una carpeta y se ejecuta `Capin.exe` desde dentro. La compilación no está firmada: si aparece SmartScreen, elige **Más información → Ejecutar de todas formas**.

**macOS** — Descarga el dmg, arrastra `Capin.app` a `/Applications` (o `~/Applications`) y abre la app, no los binarios dentro de `Contents/MacOS`. La compilación no está firmada ni notarizada; si macOS la bloquea, elimina la marca de cuarentena:

```sh
xattr -d -r com.apple.quarantine /Applications/Capin.app
```

La detección de elementos requiere el permiso de Accesibilidad en **Ajustes del Sistema → Privacidad y seguridad**. Tras instalar cada versión nueva, borra los permisos antiguos en Terminal y vuelve a autorizar en Capin, en Ajustes → General → Permisos (reinicia Capin después de conceder la grabación de pantalla):

```sh
tccutil reset Accessibility io.github.fynhq.capin
tccutil reset ScreenCapture io.github.fynhq.capin
```

**Actualización y desinstalación** — Los ajustes se guardan en el directorio de datos del usuario; las capturas y grabaciones van a las carpetas Imágenes y Vídeos hasta que se eliminen manualmente. No hay actualización automática: en Windows ejecuta el nuevo setup sobre la instalación existente (o sustituye la carpeta portable); en macOS sustituye la app, elimina de nuevo la cuarentena y vuelve a autorizar. Para desinstalar, usa Configuración → Aplicaciones en Windows (o elimina la carpeta portable) y borra la app en macOS. Cada versión incluye `SHA256SUMS`; verifícalo con `sha256sum -c SHA256SUMS` (en macOS, `shasum -a 256 -c SHA256SUMS`).

## Uso

- **Iniciar una captura** — haz clic en el icono de la bandeja, usa el menú o pulsa el atajo global. Pasa el cursor para elegir una ventana o elemento, usa la rueda para cambiar de nivel, arrastra una región o haz clic en el escritorio vacío para toda la pantalla. Mantén Ctrl para el modo ventana y haz clic para anotar; Esc, Cmd/Ctrl+W/Q o el atajo de captura otra vez cancelan; el clic derecho confirma una anotación sin salir.
- **Selección y anotación** — pulsa `R` para alternar libre / 1:1 / 4:3 / 16:9; la lupa muestra el color y el tamaño en píxeles (`Shift` cambia hex/RGB, `C` copia el valor). Anota en la capa con rectángulo/elipse, flechas, rotulador, texto, desenfoque, insignias numeradas o foco; las capturas de región pueden redimensionar el marco de exportación después y mantienen ocultos los objetos externos hasta agrandarlo. Enter copia; Espacio oculta la barra de herramientas, F1 muestra los atajos, F5 actualiza solo la imagen base.
- **Editor** — `Ctrl/Cmd+C/S` copia/guarda; los objetos se mueven, redimensionan, copian/pegan, eliminan y cambian de estilo; clic derecho o Esc sale de la herramienta actual. Las fijaciones admiten recorte/rotación/volteo; las capturas largas admiten recorte y `Ctrl/Cmd+rueda` para zoom, `Espacio+arrastrar` para desplazar, `Ctrl/Cmd+0/1` ajustar/100%.
- **Fijaciones** — siempre encima, opacidad, zoom suave, rotación, varias fijaciones, clic pasante, restauración al reiniciar, anotación y OCR automático; arrastra desde zonas vacías o bordes, Alt+arrastrar en cualquier punto; Esc cierra; `Ctrl/Cmd+C/V/S` copia, pega una nueva fijación y guarda la fijación completa cuando no hay texto seleccionado; F1 muestra los atajos; el menú contextual ofrece rotar, editar, clic pasante, ajustes y cerrar; al pasar sobre un código QR o de barras reconocido se puede abrir o copiar; el atajo de fijar recorre una sola línea de tiempo con las capturas e imágenes copiadas de los últimos 7 días (o hace parpadear la fijación actual).
- **Grabación** — selecciona una región o pasa el cursor por una ventana y pulsa grabar; cuenta atrás de 3 segundos, F9 pausa/reanuda, F10 detiene; MP4 con el codificador del sistema (H.265/HEVC preferido, H.264 como alternativa) a 30 fps, sin audio ni cámara; el cursor siempre se graba y el resaltado de demostración es configurable; al detener se guarda un MP4 y se puede abrir su carpeta.
- **Ajustes** — carpetas de guardado, plantilla de nombre de archivo, atajos, inicio al iniciar sesión, idioma, color uniforme de anotaciones, OCR de fijaciones y cursor/resaltado de demostración de la grabación están en Ajustes; los colores y anchos de anotación se eligen en la barra de herramientas del editor. Todos los datos permanecen locales; sin telemetría, servicio en la nube ni cuenta.

## Compilar desde el código fuente

Requiere una toolchain estable de Rust (1.99+; la CI fija 1.100.0). `cargo build` y `cargo test` cubren el núcleo multiplataforma:

```sh
cargo build --release
cargo test
```

Las capas de plataforma de Windows/macOS y los paquetes oficiales los compila la CI en el sistema correspondiente.

## Licencia

Publicado bajo la licencia MIT. Consulta [LICENSE](../LICENSE).
