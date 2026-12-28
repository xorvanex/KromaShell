# Changelog / Cambios

Each release lists its changes in English and in Spanish. The release workflow
copies the section of the version being published into the GitHub release.

Cada versión lista sus cambios en inglés y en español. El flujo de publicación
copia la sección de la versión que se publica a la release de GitHub.

> **Origin / Origen:** This repository was created starting from **v0.2.3** of
> the official [Norbanner](https://github.com/NobodyNot543/Norbanner) repository.
> Releases `v0.2.4`–`v0.2.9` were integrated into `v1.1.0`, `v0.2.10`–`v0.2.40`
> were integrated into `v1.3.0`, and `v0.2.41` was integrated into `v1.4.0`.
> Older history was omitted here to keep only the versions published in KromaShell.
>
> Este repositorio fue creado a partir de la versión **v0.2.3** del repositorio
> oficial de [Norbanner](https://github.com/NobodyNot543/Norbanner). Los cambios
> de `v0.2.4`–`v0.2.9` se integraron en `v1.1.0`, los de `v0.2.10`–`v0.2.40`
> en `v1.3.0` y los de `v0.2.41` en `v1.4.0`. Se omite el historial anterior
> para conservar únicamente las versiones publicadas en KromaShell.

## [1.4.0]

### English

- **Four new frameless bar styles**: added `islands`, `glass`, `float`, and `dock` bar styles on any edge alongside the existing `frame` style (`Settings → Bar → Bar style`), with `centered` apps mode and live previews.
- **Notification centre (`inbox`)**: added a bell icon on the bar that stores KromaShell's own notices (charger, timer, updates, wallpaper changes, and errors) persistently in `%APPDATA%\KromaShell\notifications.json`, with a button to open Windows' notification centre (`ms-actioncenter:`).
- **Low battery notices**: added automatic low battery notices at 20% and 10% (both popout notice and notification centre entry).
- **Centered app & folder bubbles**: bubbles over hovered bar icons now center cleanly over their app or folder button.
- **Auto-hide bar fix**: hidden bars wake sooner (especially beside another monitor: `14.0` px reach vs `6.0` px), stay open while a bubble is open or held, and wait `350ms` (`BAR_LEFT`) before hiding again.
- **Updated icons & localization**: updated `assets/fonts/MaterialSymbolsRounded.ttf` for the `notifications` and `battery_alert` glyphs, and added native localized keys across all 8 Settings locales and all 4 Shell languages.

### Español

- **Cuatro nuevos estilos de barra sin marco**: se añadieron los estilos `islands`, `glass`, `float` y `dock` en cualquier borde junto al estilo `frame` existente (`Ajustes → Barra → Estilo de barra`), con modo de aplicaciones centradas (`centered`) y vistas previas en vivo.
- **Centro de notificaciones (`inbox`)**: se añadió un icono de campana en la barra que guarda de forma persistente los avisos propios de KromaShell (cargador, temporizador, actualizaciones, cambios de fondo y errores) en `%APPDATA%\KromaShell\notifications.json`, con un botón para abrir el centro de notificaciones de Windows (`ms-actioncenter:`).
- **Avisos de batería baja**: se añadieron avisos automáticos de batería baja al 20% y al 10% (tanto en popout como en el centro de notificaciones).
- **Burbujas centradas en apps y carpetas**: las burbujas que aparecen al pasar el ratón sobre los iconos de la barra ahora se centran sobre su botón de aplicación o carpeta.
- **Corrección de la barra auto-ocultable**: la barra oculta despierta antes (especialmente junto a otro monitor: alcance de `14.0` px frente a `6.0` px), permanece abierta mientras haya una burbuja abierta o sostenida y espera `350ms` (`BAR_LEFT`) antes de volver a ocultarse.
- **Iconos y traducciones actualizadas**: se actualizó `assets/fonts/MaterialSymbolsRounded.ttf` con los glifos `notifications` y `battery_alert`, y se añadieron las claves localizadas en los 8 idiomas de Ajustes y los 4 idiomas del Shell.

## [1.3.0]

### English

- **Full upstream sync (`v0.2.9` → `v0.2.40`)**: integrated all upstream desktop, bar, rendering, windowing, media, and settings improvements while preserving KromaShell's modular architecture and strict lints (excluding `apps/splash/`, Dragon splash hooks, Discord/auto-versioning workflows, and old branding).
- **Portable setups, change history & templates**: export/import full setups, themes, or single-screen templates as `.kromashell` archives (`apps/settings/src-tauri/src/setups/` split into `mod`, `archive`, `depth`, `portable`, `tests`) with path-traversal protection, `<ks:...>` portable path placeholders, GitHub templates listing (`xorvanex/KromaShell`), and up to 20 automatic/manual restore points (`history.rs`).
- **Multi-screen wallpapers, depth & musical wallpaper**: assign an independent wallpaper, GIF, or video to each screen (`app/screen_walls.rs`, `lib/monitors.ts`), place widgets behind wallpaper subjects (`app/depth.rs`, `modules/desktop/depth.rs`), and enable the beat-reactive musical wallpaper and visualizer (`music_wall.rs`, `visualizer.rs`, `mouth/`).
- **Custom colour editor, Claude quota & shell upgrades**: replaced fixed swatch picks with a full HSV/hex `ColourEditor` for primary/secondary/tertiary/surface/text roles, added Claude Code plan usage command helper, bar scaling and monitor picker (`BarMonitors.tsx`), `Win + number` desktop-switch mode, logo fit/rounding options, neon song/custom colour mode, and `volumeIconOpensMixer`.
- **Upgraded About page & localization**: refreshed `AboutSection` with KromaShell description, version, engine/architecture summary (`Rust · Tauri 2`), MIT license notice, and interactive update check without the old upstream source link. Default language stays `system` with full English and Spanish support; all 8 Settings locales are synced at 444 keys each.
- **Cleanup & quality**: removed compatibility shims (`Widget::free_date`, `Subject::find`, `Spectrum::frame`, `Dashboard::sections`, `imagery::wallpaper_behind`), kept 0 production `unwrap`/`expect`/`panic!` calls and 100% `// SAFETY:` coverage across production `unsafe {}` blocks, with 478 Rust tests and 14 Settings JS tests passing.

### Español

- **Sincronización completa upstream (`v0.2.9` → `v0.2.40`)**: se integraron todas las mejoras de escritorio, barra, renderizado, ventanas, multimedia y ajustes manteniendo la arquitectura modular y los lints estrictos de KromaShell (excluyendo `apps/splash/`, hooks de splash, workflows de Discord/versionado automático y marca anterior).
- **Configuraciones portables, historial y plantillas**: exportación e importación de configuraciones completas, temas o plantillas de una pantalla en archivos `.kromashell` (`apps/settings/src-tauri/src/setups/` dividido en `mod`, `archive`, `depth`, `portable`, `tests`) con protección contra *path traversal*, marcadores portables `<ks:...>`, listado de plantillas en GitHub (`xorvanex/KromaShell`) y hasta 20 puntos de restauración automáticos/manuales (`history.rs`).
- **Fondos por pantalla, profundidad y fondo musical**: fondo, GIF o video independiente por monitor (`app/screen_walls.rs`, `lib/monitors.ts`), widgets detrás del sujeto del fondo (`app/depth.rs`, `modules/desktop/depth.rs`) y nuevo fondo musical reactivo al ritmo con visualizador (`music_wall.rs`, `visualizer.rs`, `mouth/`).
- **Editor de color personalizado, cuota de Claude y mejoras de barra**: reemplazo de muestras fijas por un `ColourEditor` HSV/hex completo para primario/secundario/terciario/superficie/texto, asistente para límites de plan de Claude Code, escala y selector de monitores de barra (`BarMonitors.tsx`), modo `Win + número` estilo Linux, ajuste y redondeo del logo, color propio/canción para neón y `volumeIconOpensMixer`.
- **Sección Acerca de mejorada e idiomas**: `AboutSection` renovada con descripción de KromaShell, versión, motor/arquitectura (`Rust · Tauri 2`), aviso de licencia MIT y comprobador de actualizaciones sin el enlace al repositorio anterior. El idioma por defecto sigue siendo `system` con soporte completo en inglés y español; los 8 idiomas de Ajustes están sincronizados con 444 claves cada uno.
- **Limpieza y calidad**: eliminados los *shims* de compatibilidad (`Widget::free_date`, `Subject::find`, `Spectrum::frame`, `Dashboard::sections`, `imagery::wallpaper_behind`), 0 llamadas `unwrap`/`expect`/`panic!` en producción y 100% de cobertura `// SAFETY:` en bloques `unsafe {}` de producción, con 478 tests en Rust y 14 tests JS en Ajustes en verde.

## [1.2.0]

### English

- **Lighter, solid Settings UI**: removed the WebGL2 glass lens overlay (`lens.ts`) so Settings stays crisp, readable, and uses far less memory while preserving CSS `backdrop-filter` liquid glass and accent glow themes.
- **Live wallpaper sleep & cleaner RAM**: animated video wallpapers now close their Media Foundation player (`MFShutdown` RAII) after being covered for 10 seconds while keeping their last frame, resuming where they left off when shown again; idle memory is trimmed above 96 MB (`trim_memory_over`).
- **Smoother pacing & background workers**: `pace` now measures only the drawing thread (`GetThreadTimes`) instead of the entire process, and heavy background workers (`catalogue`, `shelf-thumbs`) run at below-normal thread priority so UI rendering never stutters.
- **Taskbar, Start menu, AppBar, virtual desktops & lyrics fixes**: added empty-region taskbar hiding helpers and instant `EVENT_OBJECT_SHOW` repair, `start_menu::give_back()` crash/exit recovery, exact AppBar work-area equality with stale-registration reset on `force`, virtual desktop `hop` tracking, tray helper process cleanup on quit, and exponential backoff (5s–60s) when offline in lyrics fetching.
- **Readability & engineering quality**: solid clock hours/active window text on the bar, bounded `brightness`/`mixer` worker queues, system directory resolution (`GetSystemDirectoryW`/`GetWindowsDirectoryW`), ESLint 9 enforced as its own strict CI step with stricter TypeScript (`noUncheckedIndexedAccess`, `noFallthroughCasesInSwitch`), CSS RTL logical properties, updated stale i18n keys with regression tests, and modular splits keeping all source files under 860 lines.

### Español

- **Ajustes sólidos y más ligeros**: se eliminó la lente WebGL2 (`lens.ts`) para mantener el panel de Ajustes nítido, legible y con mucho menos consumo de RAM, conservando el cristal líquido CSS (`backdrop-filter`) y el brillo de acento.
- **Suspensión de fondos en video y menor RAM**: los fondos animados de video cierran su reproductor de Media Foundation (`MFShutdown` RAII) tras 10 segundos cubiertos manteniendo su último fotograma y reanudando donde quedaron al mostrarse de nuevo; se libera memoria inactiva por encima de 96 MB (`trim_memory_over`).
- **Mejor fluidez y hilos en segundo plano**: `pace` ahora mide solo el hilo de dibujo (`GetThreadTimes`) en lugar de todo el proceso, y los workers pesados (`catalogue`, `shelf-thumbs`) corren con prioridad inferior a la normal para no frenar la interfaz.
- **Barra de tareas, Inicio, AppBar, escritorios virtuales y letras**: soporte de región vacía y reparación instantánea en `EVENT_OBJECT_SHOW` para la barra de tareas, restauración `start_menu::give_back()` al salir o tras fallo, igualdad exacta de área reservada AppBar con reinicio en `force`, salto rastreado (`hop`) entre escritorios virtuales, cierre de procesos auxiliares de bandeja al salir y retroceso exponencial (5s–60s) en errores de red de letras.
- **Legibilidad y calidad de ingeniería**: texto sólido en reloj y ventana activa de la barra, colas acotadas en `brightness`/`mixer`, rutas seguras del sistema (`GetSystemDirectoryW`/`GetWindowsDirectoryW`), ESLint 9 como paso estricto separado en CI junto con TypeScript más estricto (`noUncheckedIndexedAccess`, `noFallthroughCasesInSwitch`), propiedades lógicas RTL en CSS, claves i18n actualizadas con tests de regresión y división modular que deja todos los archivos por debajo de 860 líneas.

## [1.1.1]

### English

- **Security & memory-safety hardening**: bounded clipboard UTF-16 scan and fixed `HGLOBAL` leak on `SetClipboardData` failure, validated `WM_COPYDATA` tray buffer bounds and shared-memory PID/size, added null/empty guards in shader compilation (`blob.rs`) and drag-and-drop (`dragdrop.rs`), guarded ONNX zero-dimensions in `desktop/subject/net.rs`, sanitized CR/LF control characters in logs, rejected UNC paths in IPC/wallpaper/logo handlers, enforced strict SemVer on `update available`, and tightened `is_release_page`.
- **Plugins & release pipeline**: streamed GitHub plugin downloads directly to disk with incremental SHA-256 verification, rejected bidi/control characters in asset names and URLs, verified folder containment when opening GitHub plugins, removed the hardcoded upstream plugin suggestion, preserved user-installed plugins and fonts on uninstall unless app data deletion is selected, hardened `release.yml` into least-privilege jobs with SHA-pinned actions, required updater signatures for published releases, added `SHA256SUMS.txt`, aligned `apps/shell/build.rs` manifest version, and set `allowDowngrades: false`.
- **Settings reliability fixes**: added atomic `reset_config` with two-step confirmation (clears all fields instead of merging), prevented save-queue snap-backs with revision tracking, rollback on failure, and flush on close, cleaned up WebGL2 resources and context loss in liquid glass (`lens.ts`), fixed async listener/IPC race conditions across `App`, `GoogleFonts`, `PluginsSection`, `WallpaperGallery`, and `StyleSection`, added React `ErrorBoundary`, fixed `.webp` logo preview, synced `<html lang>` / RTL `dir`, fixed duplicate search result keys, and released the Google Fonts catalogue mutex during network fetches.
- **Modular architecture & documentation**: split monolithic modules across `crates/kromashell-core`, `crates/kromashell-config`, `apps/shell`, and `apps/settings`, moved OS/network services (`bluetooth_watch`, `media`, `lyrics`, `weather`) into `crates/kromashell-shell`, and added `ARCHITECTURE.md` diagrams/IPC/recovery runbook, `CONVENTIONS.md` (with SemVer rules), `REQUIREMENTS.md`, `ROADMAP.md`, `CLAUDE.md`, and ADRs.

### Español

- **Seguridad y correcciones de memoria**: lectura acotada del portapapeles UTF-16 y liberación de `HGLOBAL` si falla `SetClipboardData`, validación de `cbData`/PID/tamaño en `WM_COPYDATA` de la bandeja, guards de nulos/vacío en compilación de shaders (`blob.rs`) y arrastrar/soltar (`dragdrop.rs`), protección ante dimensiones cero en `desktop/subject/net.rs`, sanitización CR/LF en logs, bloqueo de rutas UNC en IPC/fondos/logo, SemVer estricto en `update available` y validación endurecida en `is_release_page`.
- **Plugins y pipeline de publicación**: descargas de plugins de GitHub en streaming a disco con SHA-256 incremental, rechazo de caracteres bidi/de control en nombres y URLs, validación de contención al abrir plugins de GitHub, eliminación de la sugerencia hardcodeada del repo anterior, conservación de plugins y fuentes al desinstalar salvo si el usuario borra datos, `release.yml` separado con permisos mínimos y acciones fijadas por SHA, firma obligatoria en releases publicadas, `SHA256SUMS.txt`, versión dinámica en `apps/shell/build.rs` y `allowDowngrades: false`.
- **Fiabilidad de Ajustes**: nuevo comando atómico `reset_config` con confirmación en 2 pasos (restaura todos los campos), cola de guardado con revisión monotónica, rollback y volcado al cerrar, limpieza de recursos WebGL2 y manejo de pérdida de contexto en cristal líquido (`lens.ts`), guards contra condiciones de carrera en `App`, `GoogleFonts`, `PluginsSection`, `WallpaperGallery` y `StyleSection`, `ErrorBoundary`, vista previa de logos `.webp`, sincronización de `lang`/`dir` RTL, corrección de claves React duplicadas en búsqueda y liberación del `Mutex` de Google Fonts durante la consulta HTTPS.
- **Arquitectura modular y documentación**: división de módulos monolíticos en `crates/kromashell-core`, `crates/kromashell-config`, `apps/shell` y `apps/settings`, traslado de servicios SO/red (`bluetooth_watch`, `media`, `lyrics`, `weather`) a `crates/kromashell-shell`, y nueva documentación (`ARCHITECTURE.md` con diagramas/IPC/recuperación, `CONVENTIONS.md` con SemVer, `REQUIREMENTS.md`, `ROADMAP.md`, `CLAUDE.md` y ADRs).

## [1.1.0]

### English

- **Realistic drip music widget**: dark liquid glass card with the song cover inside, reflective drips, glowing progress bar, play ring of light, and shuffle/repeat controls.
- **One sheet of glass & live glass**: bar and frame match the open panel's color, glass panels/menus/previews/folders stay live over moving wallpapers and videos, widgets stay live over Wallpaper Engine, and rounded corners clip maximized windows cleanly without black corners.
- **Liquid glass clock & cleaner bar**: new see-through glass clock style, cleaner bar without border capsules under liquid glass, and true transparent glass desktop folders.
- **Desktop & UX fixes**: drop files into desktop folders (with undo), non-blocking Win+1…9 switching, top-right corner closes maximized windows, edge sliders wait briefly and respect mouse drag, control centre closes on pointer leave unless clicked, refreshed Star Play screen, glass Settings panel with accent glow, Windows Settings opens reliably, no doubled desktop icons, and automatic recovery on crash or GPU driver reset.

### Español

- **Widget de música de goteo realista**: tarjeta de cristal líquido oscuro con portada, gotas con relieve y reflejos, barra de progreso con brillo, anillo de luz en reproducir y controles de aleatorio/repetir.
- **Un solo cristal y cristal en vivo**: barra y marco toman el color del panel abierto, los paneles/menús/vistas previas/carpetas de cristal muestran en vivo lo que hay detrás, los widgets siguen en vivo sobre fondos animados y Wallpaper Engine, y las esquinas redondeadas recortan las ventanas maximizadas sin bordes negros.
- **Reloj de cristal líquido y barra más limpia**: nuevo estilo de reloj transparente, barra limpia sin cápsula en cristal líquido y carpetas de cristal transparente.
- **Mejoras de escritorio y UX**: soltar archivos en carpetas del escritorio (con deshacer), Win+1…9 sin bloqueos, clic en la esquina superior derecha cierra ventanas maximizadas, sliders del borde con retardo y posición configurable, centro de control se cierra al salir con el ratón salvo clic, nuevo Star Play, Ajustes en cristal oscuro con brillo de acento, Configuración de Windows vuelve a abrir, sin iconos dobles y recuperación automática ante cierres o reinicio del controlador gráfico.

## [1.0.0]

### English

- **KromaShell 1.0.0**: Independent desktop shell for Windows 10 and 11 built in Rust over Direct3D, Direct2D, and DirectComposition.
- **Event-driven app detection**: Automatically detects newly installed, updated, or removed apps (Start Menu shortcuts, Store/MSIX packages, and `shell:AppsFolder` notifications) without polling.
- **New KromaShell identity**: Updated branding, icon, and Settings UI.

### Español

- **KromaShell 1.0.0**: Shell de escritorio independiente para Windows 10 y 11 escrito en Rust sobre Direct3D, Direct2D y DirectComposition.
- **Detección automática de apps por eventos**: Detecta al instante aplicaciones nuevas, actualizadas o desinstaladas (Menú Inicio, Store/MSIX y `shell:AppsFolder`) sin *polling* periódico.
- **Nueva identidad KromaShell**: Marca, icono e interfaz de Ajustes actualizados.
