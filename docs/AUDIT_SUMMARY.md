# Resumen de auditorías — KromaShell (`v1.3.0`)

**Auditoría de producción: `82/100` — Lanzable con observaciones (*Launchable With Caveats*).**  
La base técnica, la seguridad estática, el empaquetado firmado y la arquitectura modular quedaron listos para empezar a construir funciones propias y corregir bugs con bajo riesgo. El puntaje se mantiene en `82` (bajo el tope de `84`) porque aún falta una pasada manual en escritorio Windows real sobre las funciones recién portadas en `v1.3.0` y un escaneo vivo de CVEs (`cargo audit` / `cargo deny` / `pnpm audit`).

---

## 1. Evolución en tres auditorías (en lenguaje simple)

| Indicador | Auditoría 1 (`34e11e5`) | Auditoría 2 — ECC (`6ad65c5`) | Auditoría 3 — Actual (`v1.3.0`) |
| --- | ---: | ---: | ---: |
| **Puntaje de producción** | Sin puntaje | **`58/100`** *(Risky)* | **`82/100`** *(Launchable With Caveats)* |
| **Archivos medidos** | 150 | 240 | **287** *(crece por `v0.2.10`–`v0.2.40` + módulos)* |
| **Líneas totales** | 73,410 | 78,386 | **99,193** |
| **Tests automatizados** | ~240 Rust | 310 Rust + 14 JS | **478 Rust + 14 JS (492)** *(45 `#[ignore]`)* |
| **`unwrap`/`expect`/`panic!` en producción** | No medido | **0** | **0** |
| **Bloques `unsafe {}` sin `// SAFETY:` (prod.)** | No medido | 57 | **0 (100% documentados)** |
| **Atributos `#[allow(...)]`** | No medido | 15 | **15 (0 nuevos añadidos)** |
| **Archivos `.rs` > 800 líneas** | 11+ (máx. 7,441) | 18 (máx. 1,780) | **23** *(máx. 1,631; ninguno > 1,700)* |
| **Claves i18n en Ajustes (8 idiomas)** | Desalineadas | Desalineadas | **444 exactas en los 8 idiomas** |
| **Referencias `Norbanner` en código/rutas** | **68 archivos** | 0 en código | **0 en código** *(solo `LICENSE:3`, nota en `CHANGELOG.md` y metadato binario `u2netp.onnx`)* |

> **Por qué subieron las líneas de 78k a 99k:** no por desorden, sino porque `v1.3.0` integró 31 versiones upstream (`v0.2.10`–`v0.2.40`): exportación/importación `.kromashell`, historial de restauración, fondos por monitor, capa de profundidad, fondo musical/visualizador, editor de color HSV y cuota de Claude Code — todo repartido en módulos pequeños y claros.

---

## 2. Inventario actual por área (`v1.3.0`)

| Área | Archivos | Líneas | `#[test]` / `#[ignore]` | `unsafe {}` | `#[allow]` |
| --- | ---: | ---: | ---: | ---: | ---: |
| `apps/shell/src` (`.rs`, `.hlsl`) | 140 | 62,986 | 201 / 18 | 459 | 15 |
| `crates/kromashell-shell/src` | 61 | 21,248 | 151 / 26 | 393 | 0 |
| `apps/settings/src` (`.ts`, `.tsx`, `.css`) | 41 | 4,806 | 14 JS | 0 | 0 |
| `apps/settings/src-tauri/src` | 10 | 3,637 | 20 / 1 | 15 | 0 |
| `crates/kromashell-config/src` | 12 | 2,835 | 35 / 0 | 0 | 0 |
| `crates/kromashell-core/src` | 14 | 2,460 | 61 / 0 | 0 | 0 |
| `crates/kromashell-theme/src` | 1 | 632 | 10 / 0 | 0 | 0 |
| `scripts/` (`.ps1`, `.py`) | 8 | 589 | — | — | — |
| **Total** | **287** | **99,193** | **478 Rust + 14 JS** | **867** | **15** |

---

## 3. Qué se logró en palabras claras

1. **Identidad limpia y propia (`KromaShell`)**: se eliminaron rutas, claves de registro, variables de entorno y enlaces heredados del proyecto anterior (`Norbanner`), dejando únicamente el aviso MIT obligatorio en `LICENSE` y la nota histórica de origen en `CHANGELOG.md`. El modal **Acerca de** (`AboutSection.tsx`) ya muestra información real de KromaShell (descripción, versión, motor `Rust · Tauri 2`, licencia MIT y botón de actualizaciones) sin apuntar al repositorio antiguo.
2. **Fin de los "archivos dios"**: `app.rs` (7,441 líneas), `widgets.rs` (4,532), `desk.rs` (2,361), `strings.rs` (2,318), `launcher.rs` (2,119), `paint.rs` (1,927), `kromashell-config/src/lib.rs` (1,503), `App.tsx` (1,283) y `styles.css` quedaron divididos por responsabilidad. El nuevo subsistema `.kromashell` (1,943 líneas en upstream) también entró modularizado en `apps/settings/src-tauri/src/setups/`.
3. **Seguridad y publicación endurecidas**:
   - El workflow de release exige firma minisign (`TAURI_SIGNING_PRIVATE_KEY`), genera `SHA256SUMS.txt`, separa el permiso `contents: write` en un job `publish` aislado y fija todas las GitHub Actions por SHA.
   - Se corrigieron accesos `unsafe` sin límites (`clipboard_text`, `tray_host.rs`, `blob.rs`, `dragdrop.rs`), rutas UNC/SMB en IPC y vistas previas, *path traversal* en archivos `.kromashell`, descargas de plugins en streaming con SHA-256 y `hooks.nsh` (ya no borra plugins al desinstalar).
   - **0** panics/unwraps/expects en código de producción y **100%** de bloques `unsafe {}` de producción con `// SAFETY:`.
4. **Ajustes más sólidos y verificados**: se quitó la lente WebGL2 (`lens.ts`) para ahorrar RAM y ganar nitidez, se arregló `reset_config` (restaura todos los campos de forma atómica), se añadió rollback/flush en la cola de guardado, se activaron ESLint 9 (`jsx-a11y`, `react-hooks`) y TypeScript estricto (`noUncheckedIndexedAccess`), y los 8 locales quedaron alineados en 444 claves (con idioma por defecto `system` y soporte completo EN/ES).
5. **Al día con el autor original sin perder arquitectura**: `v0.2.9` → `v0.2.40` quedó integrado con `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` y `pnpm lint/test/build` en verde (CI [`52145040538`](https://github.com/xorvanex/KromaShell/actions/runs/52145040538)).

---

## 4. Observaciones abiertas (honestas, no bloquean desarrollo)

- **Bloqueadores para publicar `v1.3.0`:** ninguno estático encontrado en código ni en CI.
- **Mejoras de alto valor para la siguiente etapa:**
  1. **Smoke test manual en Windows real** sobre las funciones nuevas de `v1.3.0` (exportar/importar `.kromashell`, historial, fondos por monitor, capa de profundidad y fondo musical).
  2. **Auditoría viva de dependencias**: ejecutar `cargo audit`, `cargo deny` y `pnpm audit --prod` cuando quieras revisar vulnerabilidades externas.
  3. **Actualización de actions en CI/Release**: migrar `actions/checkout@v4`, `setup-node@v4` y `pnpm/action-setup@v4` a versiones con Node 24 antes del retiro de Node.js 20 en GitHub Actions.
  4. **Traducción nativa opcional**: algunas claves nuevas de `v1.3.0` en `ar`/`bn`/`hi`/`zh` usan inglés como *fallback* temporal (EN/ES/FR/PT ya están cubiertos en lo principal de `AboutSection`).
  5. **Tamaño de archivos > 800 líneas (deuda menor)**: quedan 23 `.rs` entre 800 y 1,631 líneas (los mayores: `screen/preview.rs` 1,631, `screen/perf.rs` 1,230, `media/lyrics.rs` 1,175, `programs/launcher.rs` 1,120, `overlays/start_play.rs` 1,113, `app/handlers/render.rs` 1,043, `app/handlers/events.rs` 1,033, `media/mod.rs` 1,024, `services/live_wallpaper.rs` 1,015 y `screen.rs` 995) — ninguno es crítico hoy, se pueden dividir si se tocan.

---

## 5. Evidencia revisada y siguiente paso

- **Evidencia revisada:** historial Git `34e11e5..4f1be65`, `Cargo.toml`, `apps/settings/package.json`, `apps/settings/src-tauri/tauri.conf.json`, `apps/settings/src-tauri/tauri.bundle.conf.json`, `.github/workflows/{ci,release}.yml`, `CHANGELOG.md`, `docs/{ARCHITECTURE,CONVENTIONS,REQUIREMENTS,ROADMAP}.md`, conteos locales de código/`unsafe`/`SAFETY`/`allow`/i18n y CI [`52145040538`](https://github.com/xorvanex/KromaShell/actions/runs/52145040538) en verde.
- **Evidencia faltante:** ejecución interactiva E2E en sesión gráfica de Windows y escaneo CVE en vivo.
- **Siguiente acción concreta:** instalar/probar `v1.3.0` en Windows y abrir la fase de **funcionalidades propias y corrección de bugs** de KromaShell sobre esta base limpia.
