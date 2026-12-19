import type { Config } from "../lib/config";
import type { Texts } from "../lib/i18n";
import { Glyph, type GlyphName } from "./Glyph";
import type { ChangeConfig } from "../lib/types";

/** The switches people reach for most, one click from the top of the app. */
export function QuickActions({ t, config, change }: { t: Texts; config: Config; change: ChangeConfig }) {
  const mode = config.theme.mode;
  const dark = mode === "dark";
  const neon = config.appearance.neonFrame ?? true;
  const transparent = config.appearance.transparency.enabled;
  const profile = config.appearance.performance ?? "balanced";
  const profileLabel = profile === "max" ? t.performanceMax : profile === "visual" ? t.performanceVisual : t.performanceBalanced;
  const modeLabel = mode === "system" ? t.modeSystem : dark ? t.modeDark : t.modeLight;
  const actions: { key: string; icon: GlyphName; label: string; detail: string; active: boolean; onClick: () => void }[] = [
    {
      key: "mode", icon: dark ? "moon" : "sun", label: t.mode, detail: modeLabel, active: dark,
      onClick: () => change({ theme: { mode: mode === "dark" ? "light" : "dark" } }),
    },
    {
      key: "neon", icon: "sparkles", label: t.neonFrame, detail: neon ? t.enabled : "", active: neon,
      onClick: () => change({ appearance: { neonFrame: !neon } }),
    },
    {
      key: "transparency", icon: "eye", label: t.transparency, detail: transparent ? t.enabled : "", active: transparent,
      onClick: () => change({ appearance: { transparency: { enabled: !transparent } } }),
    },
    {
      key: "performance", icon: "bolt", label: t.performance, detail: profileLabel, active: profile === "max",
      onClick: () => change({ appearance: { performance: profile === "max" ? "balanced" : "max" } }),
    },
  ];
  return <div className="quick-actions">
    {actions.map((action) => <button key={action.key} type="button" className="quick-action"
      data-active={action.active} aria-pressed={action.active} onClick={action.onClick}>
      <span className="quick-action-icon"><Glyph name={action.icon} size={19} /></span>
      <span className="quick-action-text">
        <strong>{action.label}</strong>
        {action.detail ? <small>{action.detail}</small> : null}
      </span>
      <span className="quick-action-dot" aria-hidden="true" />
    </button>)}
  </div>;
}
