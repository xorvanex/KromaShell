import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { getVersion } from "@tauri-apps/api/app";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  checkUpdate, claudeStatusCommand, forgetWallpaperPreview, getAutostart, installUpdate, keepMoment, loadConfig, loadWallpaperPreview, logoPreview, merge,
  openReleaseNotes, resetConfig, saveConfig, schemePreview,
  type Config, type Palette, type Patch, type UpdateInfo,
} from "./lib/config";
import { resolveLanguage, textsFor, type Texts } from "./lib/i18n";
import { UpdateBanner } from "./components/UpdateBanner";
import { Plugins } from "./sections/PluginsSection";
import { AboutSection } from "./sections/AboutSection";
import { BarSection } from "./sections/BarSection";
import { DesktopSection } from "./sections/DesktopSection";
import { GeneralSection } from "./sections/GeneralSection";
import { Glyph } from "./components/Glyph";
import { LookSection } from "./sections/LookSection";
import { PanelsSection } from "./sections/PanelsSection";
import { PerformanceSection } from "./sections/PerformanceSection";
import { QuickActions } from "./components/QuickActions";
import { ShareSection } from "./sections/ShareSection";
import { ShortcutsSection } from "./sections/ShortcutsSection";
import { SoundSection } from "./sections/SoundSection";
import { StyleSection } from "./sections/StyleSection";
import { WallpaperSection } from "./sections/WallpaperSection";
import type { CheckState } from "./lib/types";
import kromaShellLogo from "./assets/kromashell-logo.png";

export type Section = "wallpaper" | "share" | "style" | "look" | "desktop" | "bar" | "panels" | "sound" | "shortcuts" | "performance" | "plugins" | "general" | "about";

const SECTIONS: readonly Section[] = ["wallpaper", "share", "style", "look", "desktop", "bar", "panels", "sound", "shortcuts", "performance", "plugins", "general", "about"];

interface SearchEntry {
  section: Section;
  label: string;
  hint?: string;
  target?: string;
  keywords?: string;
}

const normalizeText = (value: string) =>
  value.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
/** Line icons for the navigation pane, drawn on a 24-unit grid. */
function NavIcon({ section }: { section: Section }) {
  const paths: Record<Section, ReactNode> = {
    style: <><circle cx="12" cy="12" r="8.5" /><circle cx="8.5" cy="10" r="1.3" /><circle cx="12" cy="7.5" r="1.3" /><circle cx="15.5" cy="10" r="1.3" /><path d="M12 20.5c-1.5 0-2-1.2-1.4-2.3.7-1.3-.1-2.7-1.6-2.7H7" /></>,
    desktop: <><rect x="3.5" y="4.5" width="17" height="12" rx="3" /><path d="M9 20h6M12 16.5V20M7 8.5h3M7 11.5h3" /></>,
    wallpaper: <><rect x="3.5" y="4.5" width="17" height="15" rx="3.5" /><circle cx="9" cy="10" r="1.6" /><path d="m4 17 5-4.5 4 3.5 2.5-2 4.5 3.5" /></>,
    share: <><path d="M8 4v12M4.5 7.5 8 4l3.5 3.5M16 20V8M12.5 16.5 16 20l3.5-3.5" /></>,
    shortcuts: <><rect x="3" y="6" width="18" height="12" rx="3" /><path d="M7 10h.01M10.5 10h.01M14 10h.01M17 10h.01M8.5 14h7" /></>,
    sound: <><path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5z" /><path d="M15.5 9a4.2 4.2 0 0 1 0 6M18 6.5a7.8 7.8 0 0 1 0 11" /></>,
    bar: <><rect x="3.5" y="3.5" width="17" height="17" rx="4" /><path d="M8.5 3.5v17" /><circle cx="6" cy="7.5" r=".6" /><circle cx="6" cy="10.5" r=".6" /></>,
    panels: <><rect x="3.5" y="3.5" width="17" height="17" rx="4" /><path d="M8 3.5v4.5a2 2 0 0 0 2 2h4a2 2 0 0 0 2-2V3.5M9 20.5V17a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v3.5" /></>,
    look: <><path d="M4 7h10M18 7h2M4 17h4M12 17h8" /><circle cx="16" cy="7" r="2" /><circle cx="10" cy="17" r="2" /></>,
    performance: <><path d="M4 17a8 8 0 1 1 16 0" /><path d="m12 13 4-4" /><circle cx="12" cy="13" r="1.5" /></>,
    plugins: <><path d="M9 4.5v4M15 4.5v4M6.5 8.5h11v3.5a5.5 5.5 0 0 1-11 0z" /><path d="M12 17.5v3" /></>,
    general: <><circle cx="12" cy="12" r="3" /><path d="M12 3.5v2.5M12 18v2.5M3.5 12H6M18 12h2.5M6 6l1.8 1.8M16.2 16.2 18 18M6 18l1.8-1.8M16.2 7.8 18 6" /></>,
    about: <><circle cx="12" cy="12" r="8.5" /><path d="M12 11v5.5" /><circle cx="12" cy="8" r=".8" /></>,
  };
  return <svg className="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">{paths[section]}</svg>;
}

function sectionLabel(t: Texts, section: Section): string {
  return {
    style: t.navStyle, look: t.navLook, desktop: t.desktop, wallpaper: t.navWallpaper, share: t.navShare, shortcuts: t.navShortcuts, bar: t.navBar, panels: t.navPanels,
    sound: t.navSound, performance: t.performance,
    plugins: t.navPlugins, general: t.navGeneral, about: t.navAbout,
  }[section];
}

/** Maps the shell's Material roles onto the window's CSS variables. */
function paletteStyle(palette: Palette | null): CSSProperties {
  if (!palette) return {};
  const vars: Record<string, string> = {};
  for (const [role, colour] of Object.entries(palette)) {
    vars[`--m3-${role.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`)}`] = colour;
  }
  return vars as CSSProperties;
}

/** Whether the scheme is a light one, judged by its surface colour, so the
    window's native parts (scrollbar, dropdowns) and the logo follow it. */
function isLightPalette(palette: Palette | null): boolean {
  const hex = palette?.surface?.replace("#", "");
  if (!hex || hex.length !== 6) return false;
  const [r = 0, g = 0, b = 0] = [0, 2, 4].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.5;
}

export function App() {
  const [config, setConfigState] = useState<Config | null>(null);
  const [palette, setPalette] = useState<Palette | null>(null);
  const [autostart, setAutostartState] = useState<boolean | undefined>(undefined);
  const [section, setSection] = useState<Section>("wallpaper");
  const [error, setError] = useState<string | null>(null);
  const [wallpaper, setWallpaper] = useState<string | null>(null);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [updateHidden, setUpdateHidden] = useState(false);
  const [checking, setChecking] = useState<CheckState>("idle");
  const [installing, setInstalling] = useState(false);
  const [installFailed, setInstallFailed] = useState(false);
  const [progress, setProgress] = useState<number | null>(null);
  const [version, setVersion] = useState("");
  /** How many setups came from a file: the gallery looks again after each. */
  const [setups, setSetups] = useState(0);
  const [customLogo, setCustomLogo] = useState<string | null>(null);
  const [claudeCommand, setClaudeCommand] = useState("");
  const pending = useRef<Patch<Config>>({});
  const timer = useRef<number | undefined>(undefined);
  const saveQueue = useRef<Promise<void>>(Promise.resolve());
  const [search, setSearch] = useState("");
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchIndex, setSearchIndex] = useState(0);
  const [jump, setJump] = useState<{ section: Section; target?: string } | null>(null);
  const searchInput = useRef<HTMLInputElement>(null);
  const searchWrap = useRef<HTMLDivElement>(null);

  const resolvedLang = useMemo(
    () => resolveLanguage(config?.general.language ?? "system", navigator.language),
    [config?.general.language],
  );
  const t = useMemo(() => textsFor(resolvedLang), [resolvedLang]);

  useEffect(() => {
    document.documentElement.lang = resolvedLang;
    document.documentElement.dir = resolvedLang === "ar" ? "rtl" : "ltr";
  }, [resolvedLang]);

  const confirmed = useRef<Config | null>(null);
  const revision = useRef(0);
  const checkedOnStart = useRef(false);

  useEffect(() => {
    let alive = true;
    loadConfig()
      .then((loaded) => {
        if (!alive) return;
        confirmed.current = loaded;
        setConfigState(loaded);
      })
      .catch((e) => { if (alive) setError(String(e)); });
    getAutostart()
      .then((on) => { if (alive) setAutostartState(on); })
      .catch(() => { if (alive) setAutostartState(false); });
    loadWallpaperPreview().then((uri) => { if (alive) setWallpaper(uri); }).catch(() => {});
    getVersion().then((v) => { if (alive) setVersion(v); }).catch(() => {});
    claudeStatusCommand().then((cmd) => { if (alive) setClaudeCommand(cmd); }).catch((e) => { if (alive) setError(String(e)); });
    return () => { alive = false; };
  }, []);

  // Back in Settings after changing the wallpaper elsewhere: show the new one
  // and the colours made from it.
  useEffect(() => {
    let alive = true;
    let stop: (() => void) | undefined;
    getCurrentWindow().onFocusChanged(({ payload: focused }) => {
      if (!focused || !alive) return;
      forgetWallpaperPreview();
      loadWallpaperPreview().then((uri) => { if (alive) setWallpaper(uri); }).catch(() => {});
    }).then((unlisten) => {
      if (!alive) { unlisten(); return; }
      stop = unlisten;
    }).catch(() => {});
    return () => { alive = false; stop?.(); };
  }, []);

  const maximized = useMaximized();

  // The window's own material is dark or light by Windows' mode: it follows
  // the shell's instead.
  const lightScheme = isLightPalette(palette);
  useEffect(() => {
    if (palette) getCurrentWindow().setTheme(lightScheme ? "light" : "dark").catch(() => {});
  }, [palette, lightScheme]);

  // A preview of the logo the bar shows, when it is the user's own image.
  const logoPath = config?.bar.logo ?? "";
  const logoFit = config?.bar.logoFit ?? "cover";
  useEffect(() => {
    let alive = true;
    if (!logoPath) { setCustomLogo(null); return; }
    logoPreview(logoPath, logoFit === "cover").then((uri) => { if (alive) setCustomLogo(uri); }).catch(() => { if (alive) setCustomLogo(null); });
    return () => { alive = false; };
  }, [logoPath, logoFit]);

  // The window wears the colours the shell will use.
  const theme = config?.theme;
  const liveWallpaper = config?.desktop.liveWallpaper ?? "";
  useEffect(() => {
    if (!theme) return;
    let alive = true;
    schemePreview(theme, liveWallpaper).then((p) => { if (alive) setPalette(p); }).catch(() => {});
    return () => { alive = false; };
  }, [theme, wallpaper, liveWallpaper]);

  const checkForUpdate = useCallback(() => {
    setChecking("checking");
    checkUpdate()
      .then((info) => { setUpdate(info); setChecking(info ? "idle" : "current"); })
      .catch(() => setChecking("failed"));
  }, []);

  useEffect(() => {
    if (config !== null && !checkedOnStart.current) {
      checkedOnStart.current = true;
      if (config.general.checkUpdates) checkForUpdate();
    }
  }, [config, checkForUpdate]);

  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | undefined;
    listen<{ downloaded: number; total: number | null }>("update-progress", (event) => {
      if (!alive) return;
      const { downloaded, total } = event.payload;
      setProgress(total ? downloaded / total : null);
    }).then((stop) => {
      if (!alive) { stop(); return; }
      unlisten = stop;
    }).catch(() => {});
    return () => { alive = false; unlisten?.(); };
  }, []);

  // Ctrl+K opens the settings search from anywhere.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setSearchOpen(true);
        requestAnimationFrame(() => searchInput.current?.focus());
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // A click outside the search closes its results.
  useEffect(() => {
    if (!searchOpen) return;
    const onDown = (event: MouseEvent) => {
      if (searchWrap.current && !searchWrap.current.contains(event.target as Node)) {
        setSearchOpen(false);
        setSearch("");
      }
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [searchOpen]);

  // Scroll to the setting a search result points at, once its page is up.
  useEffect(() => {
    if (!jump) return;
    const handle = window.setTimeout(() => {
      if (jump.target) {
        const target = document.getElementById(jump.target);
        if (target) {
          target.scrollIntoView({ behavior: "smooth", block: "center" });
          target.classList.add("search-target");
          window.setTimeout(() => target.classList.remove("search-target"), 1800);
        }
      }
      setJump(null);
    }, 60);
    return () => window.clearTimeout(handle);
  }, [jump, section]);

  const flushPending = useCallback(() => {
    window.clearTimeout(timer.current);
    if (Object.keys(pending.current).length > 0) {
      const send = pending.current;
      const sentRevision = revision.current;
      pending.current = {};
      saveQueue.current = saveQueue.current.then(async () => {
        try {
          const saved = await saveConfig(send);
          confirmed.current = saved;
          if (revision.current === sentRevision) {
            setConfigState(saved);
          }
          setError(null);
        } catch (e) {
          if (revision.current === sentRevision && confirmed.current) {
            setConfigState(confirmed.current);
          }
          setError(t.saveError.replace("{error}", String(e)));
        }
      });
    }
    return saveQueue.current;
  }, [t]);

  /** Another setup came from a file: everything shown here is its own. */
  const setupLoaded = useCallback((loaded: Config) => {
    confirmed.current = loaded;
    revision.current += 1;
    setConfigState(loaded);
    setSetups((n) => n + 1);
    forgetWallpaperPreview();
    loadWallpaperPreview().then((uri) => setWallpaper(uri)).catch(() => {});
  }, []);

  /** Before a desktop theme: a moment to go back to. One that cannot be kept does not stop it. */
  const rememberDesktop = useCallback(async (name: string) => {
    await flushPending();
    await keepMoment(name).catch(() => {});
  }, [flushPending]);

  useEffect(() => {
    const onUnload = () => flushPending();
    window.addEventListener("beforeunload", onUnload);
    return () => {
      window.removeEventListener("beforeunload", onUnload);
      window.clearTimeout(timer.current);
    };
  }, [flushPending]);

  /** Applies a change at once and saves it shortly after (sliders send bursts). */
  const change = useCallback((patch: Patch<Config>) => {
    revision.current += 1;
    setConfigState((current) => current && merge(current, patch));
    pending.current = merge(pending.current as Config, patch) as Patch<Config>;
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(flushPending, 140);
  }, [flushPending]);

  const jumpTo = useCallback((next: Section, target?: string) => {
    setSearchOpen(false);
    setSearch("");
    setSearchIndex(0);
    setJump({ section: next, target });
    setSection(next);
  }, []);

  const reset = useCallback(() => {
    window.clearTimeout(timer.current);
    pending.current = {};
    revision.current += 1;
    const sentRevision = revision.current;
    saveQueue.current = saveQueue.current.then(async () => {
      try {
        const saved = await resetConfig();
        confirmed.current = saved;
        if (revision.current === sentRevision) setConfigState(saved);
        setError(null);
      } catch (e) {
        setError(String(e));
      }
    });
  }, []);

  if (!config) {
    return <div className="app loading">{error ?? "…"}</div>;
  }

  // Everything the search can jump to. Keywords carry both English and
  // Spanish names so a query still finds the setting in either language.
  const searchEntries: SearchEntry[] = [
    { section: "style", label: t.quickActions, target: "quick-actions", keywords: "quick actions accesos rapidos atajos" },
    { section: "style", label: t.colourSource, hint: t.colourSourceHint, target: "theme-colour", keywords: "theme colour color palette tema color principal" },
    { section: "style", label: t.mode, target: "theme-colour", keywords: "dark light system oscuro claro sistema" },
    { section: "style", label: t.liquidGlass, hint: t.liquidGlassHint, target: "liquid-glass", keywords: "liquid glass cristal liquido vidrio transparente apple ios" },
    { section: "style", label: t.glassFrame, target: "liquid-glass", keywords: "glass frame edge border clear borde marco fondo barra transparente borroso" },
    { section: "style", label: t.frameTransparency, target: "liquid-glass", keywords: "bar frame background transparency opacity fondo barra marco transparencia opacidad" },
    { section: "style", label: t.variant, target: "theme-colour", keywords: "variant variante esquema scheme" },
    { section: "wallpaper", label: t.wallpaperGalleryTitle, target: "wallpaper", keywords: "wallpaper background fondo pantalla imagen" },
    { section: "style", label: t.transparency, hint: t.transparencyHint, target: "transparency", keywords: "transparency blur glass transparencia cristal" },
    { section: "style", label: t.transparencyBase, target: "transparency", keywords: "transparency base opacidad opacity" },
    { section: "style", label: t.transparencyLayers, target: "transparency", keywords: "transparency layers capas opacity" },
    { section: "style", label: t.resetThemeColour, target: "theme-colour", keywords: "reset colour color restablecer tema" },
    { section: "bar", label: t.barPersistent, hint: t.barPersistentHint, target: "bar-position", keywords: "bar persistent siempre visible" },
    { section: "bar", label: t.barSide, target: "bar-position", keywords: "bar side position izquierda derecha arriba abajo" },
    { section: "bar", label: t.barStyle, hint: t.barStyleHint, target: "bar-position", keywords: "bar style estilo islands islas glass cristal float flotante dock frame marco sin borde transparente" },
    { section: "bar", label: t.barSize, target: "bar-position", keywords: "bar size tamano barra" },
    { section: "bar", label: t.barCentered, target: "bar-position", keywords: "bar centered centrada" },
    { section: "bar", label: t.barIconSize, hint: t.barIconSizeHint, target: "bar-position", keywords: "bar icon size tamaño iconos barra pequeño mediano grande small large" },
    { section: "bar", label: t.barMonitors, hint: t.barMonitorsHint, target: "bar-position", keywords: "bar monitors monitor pantalla screen principal primary selected elegir" },
    { section: "bar", label: t.barDefaultTitle, hint: t.barDefaultTitleHint, target: "bar-elements", keywords: "bar name nombre titulo título title default defecto ventana window escritorio activa" },
    { section: "bar", label: t.barLogo, target: "bar-logo", keywords: "logo icon imagen avatar redondeado circulo rounded circle" },
    { section: "bar", label: t.barEntries, target: "bar-elements", keywords: "bar items elementos iconos" },
    { section: "bar", label: t.workspaces, target: "bar-workspaces", keywords: "workspaces escritorios spaces" },
    { section: "bar", label: t.clock, target: "bar-clock", keywords: "clock reloj hora time" },
    { section: "bar", label: t.statusIcons, target: "bar-status", keywords: "status icons estado iconos wifi bluetooth bateria" },
    { section: "bar", label: t.keyboardLanguage, hint: t.keyboardLanguageHint, target: "bar-status", keywords: "keyboard language layout teclado idioma distribucion español ingles win espacio space" },
    { section: "bar", label: t.scroll, target: "bar-scroll", keywords: "scroll rueda barra" },
    { section: "bar", label: t.clockIcon, target: "bar-clock", keywords: "clock icon reloj icono" },
    { section: "bar", label: t.clockDate, target: "bar-clock", keywords: "clock date fecha reloj" },
    { section: "bar", label: t.clockSeconds, target: "bar-clock", keywords: "clock seconds segundos reloj" },
    { section: "bar", label: t.workspacesApps, target: "bar-workspaces", keywords: "workspaces apps iconos espacios" },
    { section: "bar", label: t.workspacesPerMonitor, target: "bar-workspaces", keywords: "monitor monitors pantalla screen apps" },
    { section: "bar", label: t.workspacesShowWindows, target: "bar-workspaces", keywords: "workspaces windows ventanas espacios" },
    { section: "bar", label: t.scrollWorkspaces, target: "bar-scroll", keywords: "scroll workspaces rueda espacios" },
    { section: "bar", label: t.scrollVolume, target: "bar-scroll", keywords: "scroll volume rueda volumen" },
    { section: "bar", label: t.scrollBrightness, target: "bar-scroll", keywords: "scroll brightness rueda brillo" },
    { section: "desktop", label: t.desktop, hint: t.desktopHint, target: "desktop", keywords: "desktop escritorio widgets iconos wallpaper" },
    { section: "desktop", label: t.desktopThemes, target: "desktop-themes", keywords: "desktop themes temas escritorio" },
    { section: "panels", label: t.dashboard, hint: t.dashboardHint, target: "dashboard", keywords: "dashboard panel reloj calendario" },
    { section: "panels", label: t.dashboardSize, target: "dashboard", keywords: "dashboard size tamano panel" },
    { section: "panels", label: t.showOnHover, target: "dashboard", keywords: "show on hover mostrar al pasar" },
    { section: "panels", label: t.lyricsAnimation, target: "music", keywords: "lyrics animation animacion letras" },
    { section: "panels", label: t.lyricsSource, target: "music", keywords: "lyrics server source servidor letras netease kugou qq lrclib" },
    { section: "panels", label: t.mediaStyle, target: "music", keywords: "media style estilo multimedia" },
    { section: "panels", label: t.lyricsIsland, hint: t.lyricsIslandHint, target: "music", keywords: "lyrics letras island isla" },
    { section: "panels", label: t.launcher, hint: t.launcherHint, target: "launcher", keywords: "launcher lanzador apps aplicaciones" },
    { section: "wallpaper", label: t.galleryStyle, target: "wallpaper-gallery", keywords: "gallery style estilo galeria" },
    { section: "panels", label: t.calculator, target: "launcher", keywords: "calculator calculadora" },
    { section: "wallpaper", label: t.galleryAnimation, target: "wallpaper-gallery", keywords: "gallery wallpaper animation galeria animacion" },
    { section: "sound", label: t.osd, hint: t.osdHint, target: "osd", keywords: "osd volume brightness volumen brillo" },
    { section: "sound", label: t.hideDelay, target: "osd", keywords: "hide delay ocultar retraso" },
    { section: "sound", label: t.brightness, target: "osd", keywords: "brightness brillo" },
    { section: "sound", label: t.mixer, hint: t.mixerHint, target: "osd", keywords: "mixer mezclador volumen apps" },
    { section: "sound", label: t.osdPosition, hint: t.osdPositionHint, target: "osd", keywords: "position posición borde edge arriba abajo top bottom" },
    { section: "sound", label: t.volumeIconOpensMixer, hint: t.volumeIconOpensMixerHint, target: "osd", keywords: "volumen volume mixer mezclador icono icon clic click" },
    { section: "panels", label: t.session, hint: t.sessionHint, target: "session", keywords: "session sesion power apagar control centre centro wifi bluetooth temporizador timer bloquear" },
    { section: "panels", label: t.confirmPower, hint: t.confirmPowerHint, target: "session", keywords: "confirm confirmation confirmar confirmacion apagar reiniciar shutdown restart reboot power encendido" },
    { section: "desktop", label: t.editDesktop, target: "desktop", keywords: "edit desktop editar escritorio" },
    { section: "desktop", label: t.iconSize, target: "desktop", keywords: "desktop icon size tamaño iconos escritorio" },
    { section: "desktop", label: t.folderStyle, target: "desktop", keywords: "themed glass folders carpetas tema cristal vidrio transparentes" },
    { section: "desktop", label: t.desktopIcons, target: "desktop", keywords: "desktop icons iconos escritorio ocultar hide show" },
    { section: "desktop", label: t.desktopSampleScreen, target: "desktop", keywords: "sample screen colours colores pantalla" },
    { section: "desktop", label: t.hoverEffect, target: "desktop", keywords: "hover effect efecto pasar raton" },
    { section: "desktop", label: t.claudeQuota, hint: t.claudeQuotaHint, target: "claude-quota", keywords: "claude code limits quota status line limites cuota plan" },
    { section: "look", label: t.border, target: "border", keywords: "border frame marco borde ventana" },
    { section: "look", label: t.borderThickness, target: "border", keywords: "border thickness grosor marco" },
    { section: "look", label: t.borderRounding, target: "border", keywords: "border rounding redondeo marco" },
    { section: "look", label: t.borderSmoothing, target: "border", keywords: "border smoothing suavizado marco" },
    { section: "style", label: t.scale, target: "scale", keywords: "scale escala rounding spacing padding" },
    { section: "style", label: t.scaleRounding, target: "scale", keywords: "scale rounding escala redondeo" },
    { section: "style", label: t.scaleSpacing, target: "scale", keywords: "scale spacing escala espacio" },
    { section: "style", label: t.scalePadding, target: "scale", keywords: "scale padding escala relleno" },
    { section: "style", label: t.scaleFont, target: "scale", keywords: "font size text tamano fuente" },
    { section: "look", label: t.neonFrame, hint: t.neonFrameHint, target: "neon", keywords: "neon neon frame marco neon" },
    { section: "look", label: t.neonColour, hint: t.neonColourHint, target: "neon", keywords: "neon colour color static fixed fijo estatico" },
    { section: "look", label: t.neonSpeed, hint: t.neonSpeedHint, target: "neon", keywords: "neon speed rhythm ritmo onda wave" },
    { section: "look", label: t.neonWidth, hint: t.neonWidthHint, target: "neon", keywords: "neon width ancho grosor tube" },
    { section: "look", label: t.neonHeight, hint: t.neonHeightHint, target: "neon", keywords: "neon height altura reach glow brillo" },
    { section: "look", label: t.neonExpand, hint: t.neonExpandHint, target: "neon", keywords: "neon expand expansion expandir beat ritmo" },
    { section: "look", label: t.neonIntensity, hint: t.neonIntensityHint, target: "neon", keywords: "neon intensity intensidad brightness brillo" },
    { section: "style", label: t.fonts, target: "fonts", keywords: "fonts fuentes tipografia tipografía" },
    { section: "style", label: t.fontSans, target: "fonts", keywords: "font text fuente texto" },
    { section: "style", label: t.fontMono, target: "fonts", keywords: "font mono monospace fuente monoespaciada" },
    { section: "performance", label: t.performance, hint: t.performanceIntro, target: "performance-profile", keywords: "performance rendimiento speed velocidad" },
    { section: "performance", label: t.performanceMax, target: "performance-profile", keywords: "maximum max maximo rendimiento" },
    { section: "performance", label: t.performanceBalanced, target: "performance-profile", keywords: "balanced equilibrado" },
    { section: "performance", label: t.performanceVisual, target: "performance-profile", keywords: "visual visual" },
    { section: "look", label: t.animations, target: "animations", keywords: "animations animaciones animacion" },
    { section: "look", label: t.startupAnimation, target: "animations", keywords: "startup inicio animacion" },
    { section: "look", label: t.shutdownAnimation, target: "animations", keywords: "shutdown apagado animacion" },
    { section: "performance", label: t.performanceDisableEffects, target: "performance-quick", keywords: "heavy effects pesados desactivar" },
    { section: "plugins", label: t.pluginsAdd, hint: t.pluginsHint, target: "plugins-add", keywords: "plugins github repository repositorio aplicacion extension" },
    { section: "plugins", label: t.pluginsMine, target: "plugins-list", keywords: "plugins installed instalados" },
    { section: "general", label: t.language, target: "general", keywords: "language idioma idiomas" },
    { section: "general", label: t.autostart, target: "general", keywords: "autostart inicio windows" },
    { section: "bar", label: t.replaceTaskbar, target: "bar-position", keywords: "taskbar barra tareas windows" },
    { section: "bar", label: t.taskbarOff, hint: t.taskbarOffHint, target: "bar-position", keywords: "taskbar off disable hide barra tareas windows desactivar quitar ocultar doble" },
    { section: "bar", label: t.hideStart, hint: t.hideStartHint, target: "bar-position", keywords: "start menu windows key ctrl esc menu inicio tecla desactivar activar" },
    { section: "bar", label: t.reserveSpace, target: "bar-position", keywords: "reserve reserve space area trabajo" },
    { section: "sound", label: t.audio, target: "audio", keywords: "audio sound sonido volumen brillo" },
    { section: "sound", label: t.maxVolume, target: "audio", keywords: "volume volumen max" },
    { section: "sound", label: t.audioStep, target: "audio", keywords: "audio step paso volumen" },
    { section: "sound", label: t.brightnessStep, target: "audio", keywords: "brightness step paso brillo" },
    { section: "wallpaper", label: t.wallpaperDir, hint: t.wallpaperDirHint, target: "wallpaper-dir", keywords: "wallpaper folder carpeta fondos" },
    { section: "share", label: t.setup, hint: t.setupHint, target: "share-export", keywords: "save export backup file computer guardar exportar copia respaldo archivo computadora configuracion" },
    { section: "share", label: t.setupTheme, hint: t.setupThemeHint, target: "share-export", keywords: "theme look share export tema aspecto compartir exportar crear" },
    { section: "share", label: t.setupImport, hint: t.setupImportHint, target: "share-import", keywords: "load import restore theme setup cargar importar restaurar tema configuracion" },
    { section: "share", label: t.history, hint: t.historyHint, target: "share-history", keywords: "history undo restore point back historial deshacer restaurar punto volver cambios" },
    { section: "share", label: t.setupScreen, hint: t.setupScreenHint, target: "share-export", keywords: "screen monitor template export pantalla plantilla exportar" },
    { section: "share", label: t.templates, hint: t.templatesHint, target: "share-templates", keywords: "templates gallery community download plantillas galeria descargar" },
    { section: "wallpaper", label: t.screenWallpapers, hint: t.screenWallpapersHint, target: "wallpaper-screens", keywords: "monitor second screen wallpaper segundo monitor pantalla fondo distinto" },
    { section: "desktop", label: t.desktopSpread, hint: t.desktopSpreadHint, target: "desktop", keywords: "spread screens monitors overflow repartir pantallas monitores" },
    { section: "wallpaper", label: t.wallpaperAnimated, hint: t.wallpaperAnimatedHint, target: "wallpaper-animated", keywords: "live animated video gif mp4 animado vivo fondo" },
    { section: "wallpaper", label: t.wallpaperMusic, hint: t.wallpaperMusicHint, target: "wallpaper-music", keywords: "music lyrics words song beat musica musical letra palabra cancion golpes fondo" },
    { section: "shortcuts", label: t.launcher, target: "shortcut-main", keywords: "hotkey shortcut atajo tecla windows super launcher lanzador" },
    { section: "shortcuts", label: t.session, target: "shortcut-main", keywords: "hotkey shortcut atajo sesion session" },
    { section: "shortcuts", label: t.winNumbers, target: "shortcut-main", keywords: "linux win windows number numero 1 2 3 4 desktop escritorio workspace app ventana atajo shortcut" },
    ...Object.entries(t.commandNames as Record<string, string>).map(([id, label]) => ({
      section: "shortcuts" as Section, label, target: "shortcut-commands", keywords: `shortcut hotkey command atajo tecla comando ${id}`,
    })),
    { section: "general", label: t.updates, target: "updates", keywords: "updates update actualizaciones actualizar" },
    { section: "general", label: t.checkUpdates, target: "updates", keywords: "check updates buscar actualizaciones" },
    { section: "general", label: t.autoUpdate, target: "updates", keywords: "auto update actualizar automatico" },
    { section: "general", label: t.reset, target: "reset", keywords: "reset restore restablecer restaurar" },
    { section: "about", label: t.navAbout, target: "about", keywords: "about version license mit licencia" },
    { section: "about", label: t.aboutEngineTitle, target: "about-engine", keywords: "architecture engine rust tauri arquitectura motor" },
    { section: "general", label: t.checkNow, target: "updates", keywords: "check now buscar actualizacion" },
    ...Object.entries(t.entryNames as Record<string, string>).map(([id, label]) => ({
      section: "bar" as Section, label, target: "bar-elements", keywords: `bar item ${id}`,
    })),
    ...Object.entries(t.statusNames as Record<string, string>).map(([id, label]) => ({
      section: "bar" as Section, label, target: "bar-status", keywords: `status ${id}`,
    })),
  ];
  const query = normalizeText(search.trim());
  const tokens = query.split(/\s+/).filter(Boolean);
  const matchScore = (entry: SearchEntry) => {
    const label = normalizeText(entry.label);
    if (label === query) return 4;
    if (label.startsWith(query)) return 3;
    if (label.includes(query)) return 2;
    return 1;
  };
  const searchResults = tokens.length === 0 ? [] : searchEntries
    .filter((entry) => tokens.every((token) => normalizeText(
      [entry.label, entry.hint ?? "", entry.keywords ?? "", sectionLabel(t, entry.section)].join(" "),
    ).includes(token)))
    .sort((a, b) => matchScore(b) - matchScore(a))
    .slice(0, 14);

  const pages: Record<Section, ReactNode> = {
    wallpaper: (
      <WallpaperSection t={t} config={config} change={change} palette={palette}
        wallpaper={wallpaper} setWallpaper={setWallpaper} liveWallpaper={liveWallpaper} setups={setups} />
    ),
    share: <ShareSection t={t} settle={flushPending} onLoaded={setupLoaded} />,
    style: <StyleSection t={t} config={config} palette={palette} change={change} />,
    look: <LookSection t={t} config={config} change={change} />,
    desktop: (
      <DesktopSection t={t} config={config} change={change}
        remember={rememberDesktop} claudeCommand={claudeCommand} setError={setError} />
    ),
    bar: <BarSection t={t} config={config} change={change} customLogo={customLogo} />,
    panels: <PanelsSection t={t} config={config} change={change} />,
    sound: <SoundSection t={t} config={config} change={change} />,
    shortcuts: <ShortcutsSection t={t} config={config} change={change} />,
    performance: <PerformanceSection t={t} config={config} change={change} />,
    general: (
      <GeneralSection t={t} config={config} change={change}
        autostart={autostart} setAutostartState={setAutostartState} setError={setError}
        checking={checking} checkForUpdate={checkForUpdate} reset={reset} />
    ),
    plugins: <Plugins t={t} />,
    about: <AboutSection t={t} version={version} checking={checking} checkForUpdate={checkForUpdate} />,
  };

  return (
    <div className="app" style={paletteStyle(palette)} data-mode={config.theme.mode}
      data-scheme={isLightPalette(palette) ? "light" : "dark"}>
      <nav className="nav" aria-label={t.title} data-tauri-drag-region>
        <div className="nav-header" data-tauri-drag-region>
          <img className="nav-logo brand-logo" src={kromaShellLogo} alt="" />
          <span className="nav-titles" data-tauri-drag-region>
            <span className="nav-title">{t.title}</span>
            <span className="nav-subtitle">{t.subtitle}</span>
          </span>
        </div>
        {SECTIONS.map((id) => (
          <button key={id} type="button" className="nav-item" aria-current={section === id ? "page" : undefined}
            onClick={() => { setSection(id); setSearchOpen(false); setSearch(""); setJump(null); }}>
            <NavIcon section={id} />
            <span>{sectionLabel(t, id)}</span>
          </button>
        ))}
        <div className="nav-foot" data-tauri-drag-region>
          <span className="nav-foot-dot" />
          <span>KromaShell{version ? ` v${version}` : ""}</span>
        </div>
      </nav>
      <main className="content">
        <header className="content-header" data-tauri-drag-region>
          <div className="header-title" data-tauri-drag-region>
            <span className="header-eyebrow" data-tauri-drag-region>{t.title}</span>
            <h1 data-tauri-drag-region>{sectionLabel(t, section)}</h1>
          </div>
          <div className="header-search" ref={searchWrap}>
            <div className={searchOpen ? "search-box is-open" : "search-box"}>
              <Glyph name="search" size={17} />
              <input
                ref={searchInput}
                value={search}
                placeholder={t.searchPlaceholder}
                aria-label={t.searchPlaceholder}
                spellCheck={false}
                onChange={(event) => { setSearch(event.target.value); setSearchOpen(true); setSearchIndex(0); }}
                onFocus={() => setSearchOpen(true)}
                onKeyDown={(event) => {
                  if (event.key === "Escape") {
                    event.preventDefault();
                    setSearchOpen(false);
                    setSearch("");
                    searchInput.current?.blur();
                  } else if (query && searchResults.length > 0) {
                    if (event.key === "ArrowDown") {
                      event.preventDefault();
                      setSearchIndex((current) => (current + 1) % searchResults.length);
                    } else if (event.key === "ArrowUp") {
                      event.preventDefault();
                      setSearchIndex((current) => (current - 1 + searchResults.length) % searchResults.length);
                    } else if (event.key === "Enter") {
                      event.preventDefault();
                      const result = searchResults[searchIndex] ?? searchResults[0];
                      if (result) jumpTo(result.section, result.target);
                    }
                  }
                }}
              />
              <kbd>Ctrl K</kbd>
            </div>
            {searchOpen ? (
              <div className="search-popover" role="dialog" aria-label={t.searchPlaceholder}>
                {query === "" ? <>
                  <p className="search-heading">{t.quickActions}</p>
                  <QuickActions t={t} config={config} change={change} />
                  <p className="search-heading">{t.searchSections}</p>
                  <div className="search-sections">
                    {SECTIONS.map((id) => (
                      <button key={id} type="button" className="search-section" onClick={() => jumpTo(id)}>
                        <NavIcon section={id} />
                        <span>{sectionLabel(t, id)}</span>
                      </button>
                    ))}
                  </div>
                </> : searchResults.length ? (
                  <div className="search-results">
                    {searchResults.map((result, index) => (
                      <button key={`${result.section}-${index}-${result.target ?? ""}`} type="button"
                        className="search-result" data-active={index === Math.min(searchIndex, searchResults.length - 1)}
                        onMouseEnter={() => setSearchIndex(index)}
                        onClick={() => jumpTo(result.section, result.target)}>
                        <span className="search-result-icon"><NavIcon section={result.section} /></span>
                        <span className="search-result-text">
                          <strong>{result.label}</strong>
                          {result.hint ? <small>{result.hint}</small> : null}
                        </span>
                        <span className="search-result-section">{sectionLabel(t, result.section)}</span>
                      </button>
                    ))}
                  </div>
                ) : <p className="search-empty">{t.searchNoResults}</p>}
              </div>
            ) : null}
          </div>
          <span className="window-buttons">
            <button type="button" aria-label={t.windowMinimize} title={t.windowMinimize} onClick={() => void getCurrentWindow().minimize()}>
              <WindowGlyph><path d="M2 6h8" /></WindowGlyph>
            </button>
            <button type="button" aria-label={maximized ? t.windowRestore : t.windowMaximize} title={maximized ? t.windowRestore : t.windowMaximize}
              onClick={() => void getCurrentWindow().toggleMaximize()}>
              <WindowGlyph>{maximized
                ? <><rect x="1.5" y="3.5" width="7" height="7" rx="1.2" /><path d="M4 3.5v-1a1 1 0 0 1 1-1h4.5a1 1 0 0 1 1 1V7a1 1 0 0 1-1 1h-1" /></>
                : <rect x="1.8" y="1.8" width="8.4" height="8.4" rx="1.4" />}</WindowGlyph>
            </button>
            <button type="button" aria-label={t.windowClose} title={t.windowClose} onClick={() => void getCurrentWindow().close()}>
              <WindowGlyph><path d="m2 2 8 8M10 2l-8 8" /></WindowGlyph>
            </button>
          </span>
        </header>
        {update && !updateHidden ? (
          <UpdateBanner t={t} info={update} progress={progress} installing={installing} failed={installFailed}
            onInstall={() => {
              setProgress(null);
              setInstalling(true);
              setInstallFailed(false);
              installUpdate().catch(() => { setInstalling(false); setInstallFailed(true); });
            }}
            onLater={() => setUpdateHidden(true)}
            onNotes={() => { if (update.notes) void openReleaseNotes(update.notes); }} />
        ) : null}
        {error ? <p className="error" role="alert">{error} <button type="button" className="text-button plain" onClick={() => setError(null)}>✕</button></p> : null}
        <div className="page" key={section}>{pages[section]}</div>
      </main>
    </div>
  );
}

const WindowGlyph = ({ children }: { children: ReactNode }) =>
  <svg viewBox="0 0 12 12" width="12" height="12" fill="none" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">{children}</svg>;

/** Whether the window fills the screen. It opens the way it was left. */
function useMaximized() {
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    let alive = true;
    let stop: (() => void) | undefined;
    const settings = getCurrentWindow();
    const read = () => settings.isMaximized().then((now) => {
      if (!alive) return;
      setMaximized(now);
      localStorage.setItem("maximized", String(now));
    }).catch(() => {});
    const start = async () => {
      if (localStorage.getItem("maximized") === "true" && !(await settings.isMaximized())) await settings.toggleMaximize();
      const unlisten = await settings.onResized(() => {
        settings.isMinimized().then((hidden) => { if (!hidden) void read(); }).catch(() => {});
      });
      if (alive) stop = unlisten; else unlisten();
      await read();
    };
    start().catch(() => {});
    return () => { alive = false; stop?.(); };
  }, []);
  return maximized;
}
