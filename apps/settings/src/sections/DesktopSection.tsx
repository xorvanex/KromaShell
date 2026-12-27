import { DESKTOP_ICON_SIZES, editDesktop, HOVER_EFFECTS, type Config, type DesktopIconSize, type HoverEffect } from "../lib/config";
import { Card, Row, Segmented, Select, Slider, SubRow, Toggle } from "../components/controls";
import { DesktopThemes } from "../components/DesktopThemes";
import type { Texts } from "../lib/i18n";
import type { ChangeConfig } from "../lib/types";

function hoverLabel(t: Texts, value: HoverEffect): string {
  return { lift: t.hoverLift, glow: t.hoverGlow, tile: t.hoverTile, none: t.hoverNone }[value];
}

export function DesktopSection({
  t,
  config,
  change,
  remember,
  claudeCommand,
  setError,
}: {
  t: Texts;
  config: Config;
  change: ChangeConfig;
  remember: (name: string) => Promise<void>;
  claudeCommand: string;
  setError: (error: string | null) => void;
}) {
  const claudeStatusLine = claudeCommand && `"statusLine": ${JSON.stringify({ type: "command", command: claudeCommand, padding: 0 })}`;
  return <>
    <Card id="desktop" title={t.desktop}>
      <Row label={t.enabled} hint={t.desktopHint}>
        <Toggle label={t.desktop} checked={config.desktop?.enabled ?? true}
          onChange={(enabled) => change({ desktop: { enabled } })} />
      </Row>
      <SubRow open={config.desktop?.enabled ?? true} label={t.desktopIcons}>
        <Toggle label={t.desktopIcons} checked={config.desktop?.icons ?? true}
          onChange={(icons) => change({ desktop: { icons } })} />
      </SubRow>
      <SubRow open={config.desktop?.enabled ?? true} label={t.desktopSpread} hint={t.desktopSpreadHint}>
        <Toggle label={t.desktopSpread} checked={config.desktop?.spread ?? true}
          onChange={(spread) => change({ desktop: { spread } })} />
      </SubRow>
      <SubRow open={config.desktop?.enabled ?? true} label={t.iconSize} hint={t.iconSizeHint}>
        <Select<DesktopIconSize> label={t.iconSize}
          value={config.desktop?.iconSize ?? "medium"}
          options={DESKTOP_ICON_SIZES.map((value) => ({
            value,
            label: value === "small" ? t.iconSizeSmall
              : value === "large" ? t.iconSizeLarge
                : value === "custom" ? t.iconSizeCustom : t.iconSizeMedium,
          }))}
          onChange={(iconSize) => change({ desktop: { iconSize } })} />
      </SubRow>
      <SubRow open={(config.desktop?.enabled ?? true) && config.desktop?.iconSize === "custom"}
        label={t.iconSizeCustom}>
        <Slider label={t.iconSizeCustom} min={16} max={64}
          value={config.desktop?.customIconSize ?? 46}
          onChange={(customIconSize) => change({ desktop: { customIconSize } })} />
      </SubRow>
      <SubRow open={config.desktop?.enabled ?? true} label={t.editDesktop}>
        <button type="button" className="tonal-button" onClick={() => void editDesktop()}>{t.editDesktop}</button>
      </SubRow>
      <SubRow open={config.desktop?.enabled ?? true} label={t.folderStyle}>
        <Segmented<"glass" | "theme" | "windows"> label={t.folderStyle}
          value={!(config.desktop?.themedFolders ?? true) ? "windows" : config.desktop?.glassFolders ?? true ? "glass" : "theme"}
          options={[
            { value: "glass", label: t.folderGlass },
            { value: "theme", label: t.folderTheme },
            { value: "windows", label: t.folderWindows },
          ]}
          onChange={(style) => change({ desktop: { themedFolders: style !== "windows", glassFolders: style === "glass" } })} />
      </SubRow>
      <SubRow open={config.desktop?.enabled ?? true} label={t.desktopWallpaper}>
        <Toggle label={t.desktopWallpaper} checked={config.desktop?.wallpaper ?? true}
          onChange={(wallpaper) => change({ desktop: { wallpaper } })} />
      </SubRow>
      <SubRow open={config.desktop?.enabled ?? true} label={t.desktopSampleScreen}>
        <Toggle label={t.desktopSampleScreen} checked={config.desktop?.sampleScreen ?? true}
          onChange={(sampleScreen) => change({ desktop: { sampleScreen } })} />
      </SubRow>
      <SubRow open={config.desktop?.enabled ?? true} label={t.hoverEffect}>
        <Select label={t.hoverEffect} value={config.desktop?.hoverEffect ?? "lift"}
          options={HOVER_EFFECTS.map((value) => ({ value, label: hoverLabel(t, value) }))}
          onChange={(hoverEffect) => change({ desktop: { hoverEffect } })} />
      </SubRow>
    </Card>
    {(config.desktop?.enabled ?? true) && (
      <Card id="desktop-themes" title={t.desktopThemes}>
        <Row label={t.desktopThemes} hint={t.desktopThemesHint} stacked>
          <DesktopThemes remember={remember} t={t} config={config} change={change} />
        </Row>
      </Card>
    )}
    <Card id="claude-quota" title={t.claudeQuota}>
      <Row label={t.claudeQuota} hint={t.claudeQuotaHint} stacked>
        <div className="code-copy">
          <input className="text-input" readOnly value={claudeStatusLine} aria-label={t.claudeQuota} spellCheck={false} />
          <button type="button" className="tonal-button" disabled={!claudeCommand}
            onClick={() => { navigator.clipboard.writeText(claudeStatusLine).catch((e) => setError(String(e))); }}>
            {t.copy}
          </button>
        </div>
      </Row>
      <Row label={t.claudeQuotaChain} stacked>
        <div className="code-copy">
          <input className="text-input" readOnly value={claudeCommand && `${claudeCommand} --tee | `} aria-label={t.claudeQuotaChain} spellCheck={false} />
        </div>
      </Row>
    </Card>
  </>;
}
