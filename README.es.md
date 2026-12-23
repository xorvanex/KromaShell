<div align="center">

<img src="assets/brand/kromashell-readme.png" alt="Logo de KromaShell" width="128">

### KromaShell — una shell de escritorio Material You y cristal líquido para Windows

  Un marco alrededor de la pantalla, una barra vertical y paneles que salen de
  sus bordes, coloreados con Material You a partir de tu fondo de pantalla.

  [English](README.md) · [Español](README.es.md)

</div>

![KromaShell en Windows: la barra a la izquierda y, en su propio escritorio, un reloj, la letra en vivo y un widget de música](assets/screenshots/kromashell-desktop.jpg)

KromaShell lleva el aspecto y el comportamiento de
[Caelestia](https://github.com/caelestia-dots/shell), la shell de Quickshell
para Hyprland, a Windows 10 y 11. Está escrita en Rust sobre
Direct3D, Direct2D y DirectComposition; comparte el diseño de Caelestia, no su
código.

## Funciones

- **Una sola superficie continua.** Un marco fino rodea cada monitor, con la
  barra a la izquierda. Los paneles forman parte de la misma forma: se funden
  hacia fuera del marco con el movimiento expresivo de Material 3 en lugar de
  aparecer como ventanas. Las ventanas maximizadas quedan dentro del marco.
- **Barra.** Logo (abre el lanzador), escritorios virtuales como espacios de
  trabajo con indicador animado y las apps de cada uno, la ventana activa, los
  iconos ocultos de la bandeja, un reloj vertical, estado de red, Bluetooth,
  batería y Bloq Mayús, y botón de apagado. La batería abre un panel con carga,
  estado de carga y ahorro de energía. Desplaza la rueda sobre la barra para
  cambiar de escritorio, el volumen (mitad superior) o el brillo (mitad inferior).
- **Panel** (pasa el puntero por el borde superior): todo en una sola vista —
  tu usuario y tiempo encendido, el tiempo actual (el resumen abre el
  pronóstico completo al hacer clic), un reloj grande, el mes, medidores de
  CPU, memoria y disco, lo que suena con controles y un arco de progreso
  alrededor de la carátula. La vista completa del tiempo muestra condiciones
  animadas, temperatura, sensación térmica, humedad, viento, lluvia,
  amanecer, atardecer, próximas horas y pronóstico de siete días.
- **Lanzador** (toca la tecla Windows o haz clic en el logo): búsqueda difusa
  entre las apps del menú Inicio con sus iconos; escribe `>` para comandos —
  calculadora, selector de fondos, variante del esquema de color,
  claro/oscuro, bloquear, cerrar sesión, suspender, reiniciar, apagar. Las
  cuentas muestran su resultado mientras escribes.
- **Apps fijadas.** Clic derecho en una app de la barra para fijarla; las
  fijadas y las abiertas comparten una tira.
- **Burbuja de apps en segundo plano.** Los iconos ocultos de la bandeja en
  una burbuja pequeña, solo iconos, con menú de clic derecho para abrir la
  app, mostrarla en su carpeta o cerrarla.
- **Centro de control** (tu foto en la barra, al pasar el puntero o con un
  clic): Wi-Fi, lo que suena, brillo y volumen, captura, silenciar, Bluetooth,
  ajustes, un temporizador, y bloquear, suspender, reiniciar, apagar y cerrar
  sesión, navegable con el teclado. En la barra solo queda la batería.
- **Deslizadores de volumen y brillo** en el borde derecho cuando cambia el
  nivel o al pasar el puntero. El brillo funciona en monitores externos por
  DDC/CI.
- **Material You.** Toda la shell toma sus colores del fondo de pantalla (o
  del color de énfasis de Windows, o uno que elijas), en nueve variantes,
  oscura o clara, y se recolorea al cambiar el fondo.
- **App de Configuración** al estilo de Nexus de Caelestia, en **8 idiomas**
  (la UI de la shell incluye **4 idiomas**: inglés, español, francés y
  portugués, con respaldo en inglés), con vista previa en vivo de los colores.
  Los cambios se aplican al momento; `shell.json` también se puede editar a
  mano.
- **Programable:** `kromashell shell drawers toggle launcher`, `kromashell shell
  scheme variant vibrant`, `kromashell shell wallpaper set <archivo>`… (ver
  [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#ipc)).
- Un proceso guardián devuelve la barra de tareas y el área de trabajo si la
  shell se cierra de forma inesperada.

En [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) está cómo funciona y qué
módulos de Caelestia están hechos y cuáles vienen después.

## Su propio escritorio

KromaShell puede reemplazar el escritorio de Windows por el suyo, dibujado en
la GPU justo delante del fondo de pantalla. Actívalo en Configuración →
*Escritorio*.

- **Tus iconos, sincronizados.** Los archivos y accesos directos de la
  carpeta Escritorio con sus iconos reales, partiendo de la disposición que
  ya tenía Windows. Selecciona varios arrastrando o con Ctrl y muévelos
  juntos; las casillas bajo el puntero se iluminan al arrastrar.
- **Menús modernos.** Un menú de clic derecho dibujado por KromaShell que
  conserva los comandos de Windows (Abrir con, Enviar a, Git, Propiedades…),
  para uno o varios elementos.
- **Categorías.** Cajas opcionales que ordenan los iconos por tipo (apps,
  carpetas, documentos, imágenes…) que se mueven y se redimensionan desde su
  esquina; o disposición libre y orden por nombre o tipo. Las cajas grandes
  se cortan en la pantalla y desplazan sus filas con la rueda; el menú de
  cada caja permite bloquearla en su sitio, hacer que se enrolle hasta su
  título hasta que el puntero esté encima o elegir su superficie (cristal,
  líquido, esmerilado, oscuro, sólido, ninguna).
- **Cristal y colores de la pantalla.** Con *Muestrear la pantalla para los
  colores* activado (Configuración → Paneles → Escritorio), el cristal de la
  lente y los colores del tema siguen lo que hay realmente en la pantalla,
  incluido Wallpaper Engine, y el muestreo se pausa con una app a pantalla
  completa delante.
- **Widgets.** Reloj (digital, analógico, apilado), música (cristal, onda,
  vinilo, póster, píldora, con aleatorio, repetir y los colores de la
  carátula), letra, calendario, notas, medidores del sistema y tu uso de
  Claude Code (leído en local desde `~/.claude`, no se envía nada).
- **Letras sincronizadas.** Letras palabra por palabra que se deslizan como en
  Apple Music: cada palabra se llena de luz al cantarla, las líneas de alrededor
  se desenfocan y tres puntos respiran en las pausas. También en la isla, y seis
  estilos más (karaoke, pop, onda, neón, máquina de escribir, líneas).
- **Un editor.** Pulsa *Editar escritorio* y cada widget tiene un inspector:
  estilo, color (los del tema o los tuyos), fondo (vidrio, vidrio líquido,
  sólido o ninguno), inclinación 3D en vivo, fuente (elegida entre todas las
  familias instaladas, con vista previa en Ajustes), partes visibles, tamaño
  original y quitarlo.
- **Legible siempre.** Los widgets sobre el fondo de pantalla eligen texto
  claro u oscuro según lo que tienen detrás.
- **Temas del escritorio.** Siete temas en Configuración (Mínimo, Neón,
  Revista, Zen, Retro, Cyber, Estudio) que colocan y estilizan los widgets en
  un clic. Las carpetas pueden tomar los colores del tema.
- **Configuración.** Una ventana moderna con acciones rápidas y búsqueda con
  Ctrl+K que lleva directo a cualquier opción, controles del marco neón
  (ritmo, ancho, altura, expansión con el ritmo e intensidad) y una página
  propia de Rendimiento.

## Capturas

<table>
<tr>
<td width="50%" valign="top"><img src="assets/screenshots/launcher.jpg" alt="Lanzador: apps fijadas y categorías"><br><sub>Lanzador: apps fijadas y categorías</sub></td>
<td width="50%" valign="top"><img src="assets/screenshots/dashboard.jpg" alt="Panel: reloj, calendario, recursos y la canción"><br><sub>Panel: reloj, calendario, recursos y la canción</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="assets/screenshots/desktop-editor.jpg" alt="Editor del escritorio con el inspector del widget"><br><sub>Editor del escritorio con el inspector del widget</sub></td>
<td width="50%" valign="top"><img src="assets/screenshots/desktop-menu.jpg" alt="Menú del escritorio con los comandos de Windows"><br><sub>Menú del escritorio con los comandos de Windows</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="assets/screenshots/settings-style.png" alt="Configuración: fondo y colores"><br><sub>Configuración: fondo y colores</sub></td>
<td width="50%" valign="top"><img src="assets/screenshots/settings-desktop.png" alt="Configuración: el escritorio"><br><sub>Configuración: el escritorio</sub></td>
</tr>
</table>

## Instalar

**[Descargar KromaShell-Setup.exe](https://github.com/xorvanex/KromaShell/releases/latest/download/KromaShell-Setup.exe)**
(Windows 10 versión 1903 o posterior, o Windows 11; 64 bits). Se instala solo
para tu usuario, sin permisos de administrador. SmartScreen puede no
reconocerlo aún: elige **Más información → Ejecutar de todas formas**.

## Compilar y ejecutar

Requisitos: Rust con la toolchain MSVC y las Build Tools de C++ de Visual
Studio, Node.js y pnpm.

```powershell
cargo run -p kromashell                 # la shell
cargo run -p kromashell -- --restore    # devolver a mano la barra de tareas y el área de trabajo
```

Para probarla sin ocultar tu barra de tareas, usa una configuración de prueba:

```powershell
'{ "general": { "replaceTaskbar": false, "reserveSpace": false } }' > $env:TEMP\shell.json
$env:KROMASHELL_CONFIG = "$env:TEMP\shell.json"; cargo run -p kromashell
```

Configuración:

```powershell
cd apps\settings
pnpm install
pnpm tauri dev
```

### Pruebas y verificaciones

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd apps\settings; pnpm test; pnpm build
```

## Estructura del proyecto

| Ruta | Propósito |
|---|---|
| `apps/shell` | La shell (`kromashell.exe`) |
| `apps/settings` | App de configuración Tauri (`kromashell-settings.exe`) |
| `crates/kromashell-core` | Lógica independiente de plataforma (movimiento, geometría, SDF, búsqueda, letras) |
| `crates/kromashell-theme` | Esquemas de color Material You |
| `crates/kromashell-config` | Esquema y persistencia atómica de `shell.json` |
| `crates/kromashell-shell` | Servicios de Windows y red |
| `assets/fonts` | Rubik, subconjunto de Material Symbols Rounded (`scripts/subset-icons.py`) y Faith Collapsing |
| `assets/models` | Versión ligera de U²-Net para el reloj con profundidad |
| `docs` | [ARCHITECTURE.md](docs/ARCHITECTURE.md), [CONVENTIONS.md](docs/CONVENTIONS.md), [REQUIREMENTS.md](docs/REQUIREMENTS.md), [ROADMAP.md](docs/ROADMAP.md) y `adr/` |

## Privacidad

KromaShell no recoge datos ni tiene telemetría. Solo realiza peticiones de red
en funciones opcionales activadas por el usuario:

- **Buscar actualizaciones:** Configuración consulta GitHub Releases por una
  versión nueva al abrirse (se desactiva en Configuración → General → *Buscar
  actualizaciones*).
- **Letras sincronizadas:** Con la isla de letras activada (apagada por
  defecto; botón de la nota en la tarjeta de música del panel), el título, el
  artista, el álbum y la duración de la canción que suena se envían a
  [lrclib.net](https://lrclib.net), a [Unison](https://betterlyrics.org) y a la
  [API de Better Lyrics](https://github.com/better-lyrics/api) para buscar su
  letra sincronizada, palabra por palabra cuando alguno la tiene.
- **Clima:** Si no configuras una ubicación, consulta la ubicación por IP en
  `ipapi.co` / `ipinfo.io` y pide a Open-Meteo las condiciones y el pronóstico
  de 7 días. Solo ocurre mientras el panel (resumen del tiempo) o el elemento
  del tiempo de la barra (apagado por defecto) están activos.
- **Google Fonts:** Buscar o instalar fuentes en Configuración consulta
  `fonts.googleapis.com` y guarda el catálogo en caché local.
- **Plugins:** Añadir o instalar plugins en Configuración consulta GitHub
  Releases y descarga binarios del repositorio que elijas.

## Créditos

**KromaShell** es un proyecto independiente basado en trabajos previos de código abierto:

- **[Muelle](https://github.com/crafter-station/Muelle)** de Crafter Station
  y colaboradores (MIT): base previa de shell para Windows.
- **[Caelestia](https://github.com/caelestia-dots/shell)** de soramane y
  colaboradores: la inspiración de diseño y UX.

Fuentes: [Rubik](https://fonts.google.com/specimen/Rubik)
(OFL), [Material Symbols](https://fonts.google.com/icons) (Apache 2.0) y
Faith Collapsing de nihilschiz (gratuita, no se vende; sus condiciones están
en `assets/fonts/FaithCollapsing-READ-ME.txt`).
Ciencia del color: [material-colors](https://crates.io/crates/material-colors) (MIT/Apache 2.0).
Reloj con profundidad: [U²-Net](https://github.com/xuebinqin/U-2-Net) (Apache 2.0), ejecutado localmente en el equipo.

## Licencia

[MIT](LICENSE)
