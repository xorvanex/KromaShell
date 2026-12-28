import { useEffect, useRef, useState } from "react";
import kromaShellLogo from "../assets/kromashell-logo.png";
import {
  BAR_ICON_STEPS, BAR_MONITOR_MODES, pickLogo,
  type BarMonitorMode, type BarStyle, type Config, type DesktopIconSize, type LogoFit,
} from "../lib/config";
import { BarMonitorList } from "../components/BarMonitors";
import { Card, ListEditor, Row, Segmented, Select, Slider, Stepper, SubRow, Toggle, VisualChoices } from "../components/controls";
import type { Texts } from "../lib/i18n";
import type { ChangeConfig } from "../lib/types";

/** What the bar reads on the bare desktop when `bar.defaultTitle` is blank. */
const DEFAULT_BAR_TITLE = "KromaShell";

/** A little screen with the bar at the bottom, in one of its looks. */
function BarStylePreview({ style, centered = false }: { style: BarStyle; centered?: boolean }) {
  // The apps start at the end of the bar unless they are centred.
  const at = centered ? 18 : 3;
  const pane = (x: number, w: number, y = 26, h = 7) => (
    <rect key={x} x={x} y={y} width={w} height={h} rx={2} fill="currentColor"
      fillOpacity={style === "glass" ? 0.2 : 0.9} stroke="currentColor"
      strokeWidth={style === "glass" ? 0.8 : 0} />
  );
  const apps = [5, 10, 15].map((dx) => at + dx).map((x) => (
    <circle key={x} cx={x} cy={style === "dock" ? 30.5 : 29.5} r={1.4} className="bar-style-app"
      fill={style === "glass" ? "currentColor" : undefined} />
  ));
  return (
    <svg viewBox="0 0 56 36" width="56" height="36">
      <rect x="0.5" y="0.5" width="55" height="35" rx="4" fill="none" stroke="currentColor" strokeOpacity="0.35" />
      {style === "frame" ? (
        <path fillRule="evenodd" fill="currentColor" fillOpacity="0.9"
          d="M4 .5h48a3.5 3.5 0 0 1 3.5 3.5v28a3.5 3.5 0 0 1-3.5 3.5H4A3.5 3.5 0 0 1 .5 32V4A3.5 3.5 0 0 1 4 .5ZM6 3a3 3 0 0 0-3 3v17a3 3 0 0 0 3 3h44a3 3 0 0 0 3-3V6a3 3 0 0 0-3-3Z" />
      ) : null}
      {style === "islands" ? [pane(at, 6), pane(at + 7, 6), pane(at + 14, 6), pane(42, 11)] : null}
      {style === "glass" ? [pane(at, 20), pane(42, 11), apps] : null}
      {style === "float" ? [pane(3, 50), apps] : null}
      {style === "dock" ? [
        <path key="dock" d={`M${at} 35.5V29a3 3 0 0 1 3-3h14a3 3 0 0 1 3 3v6.5Z`} fill="currentColor" fillOpacity="0.9" />,
        pane(42, 11), apps,
      ] : null}
    </svg>
  );
}

/** Text field for the bare-desktop title: keeps draft while typing and tidies on blur. */
function TitleInput({ label, value, onChange }: { label: string; value: string; onChange: (title: string) => void }) {
  const [draft, setDraft] = useState(value);
  const focused = useRef(false);
  useEffect(() => { if (!focused.current) setDraft(value); }, [value]);
  return <input className="text-input" value={draft} placeholder={DEFAULT_BAR_TITLE} maxLength={48}
    aria-label={label} spellCheck={false}
    onFocus={() => { focused.current = true; }}
    onChange={(event) => { const next = event.target.value; setDraft(next); onChange(next); }}
    onBlur={() => {
      focused.current = false;
      const trimmed = draft.trim();
      const next = trimmed === "" ? DEFAULT_BAR_TITLE : trimmed;
      setDraft(next);
      if (next !== value) onChange(next);
    }} />;
}

export function BarSection({
  t,
  config,
  change,
  customLogo,
}: {
  t: Texts;
  config: Config;
  change: ChangeConfig;
  customLogo: string | null;
}) {
  const entryNames = t.entryNames as Record<string, string>;
  const statusNames = t.statusNames as Record<string, string>;
  const logoFit = config.bar.logoFit ?? "cover";
  const logoRounding = config.bar.logoRounding ?? 30;
  return <>
    <Card id="bar-position">
      <Row label={t.barPersistent} hint={t.barPersistentHint}>
        <Toggle label={t.barPersistent} checked={config.bar.persistent}
          onChange={(persistent) => change({ bar: { persistent } })} />
      </Row>
      <SubRow open={!config.bar.persistent} label={t.showOnHover}>
        <Toggle label={t.showOnHover} checked={config.bar.showOnHover}
          onChange={(showOnHover) => change({ bar: { showOnHover } })} />
      </SubRow>
      <Row label={t.barSide}>
        <Segmented label={t.barSide} value={config.bar.side}
          options={[
            { value: "left", label: t.barSideLeft },
            { value: "right", label: t.barSideRight },
            { value: "top", label: t.barSideTop },
            { value: "bottom", label: t.barSideBottom },
          ]}
          onChange={(side) => change({ bar: { side } })} />
      </Row>
      <div className="bar-styles">
        <VisualChoices label={t.barStyle} value={config.bar.style ?? "frame"} columns={5}
          options={[
            { value: "frame", label: t.barStyleFrame, preview: <BarStylePreview style="frame" /> },
            { value: "islands", label: t.barStyleIslands, preview: <BarStylePreview style="islands" centered={config.bar.centered} /> },
            { value: "glass", label: t.barStyleGlass, preview: <BarStylePreview style="glass" centered={config.bar.centered} /> },
            { value: "float", label: t.barStyleFloat, preview: <BarStylePreview style="float" centered={config.bar.centered} /> },
            { value: "dock", label: t.barStyleDock, preview: <BarStylePreview style="dock" centered={config.bar.centered} /> },
          ]}
          onChange={(style) => change({ bar: { style } })} />
        <p className="card-note">{t.barStyleHint}</p>
      </div>
      <Row label={t.barSize}>
        <Slider label={t.barSize} unit="%" min={70} max={150}
          value={Math.round((config.bar.scale ?? 1) * 100)}
          onChange={(v) => change({ bar: { scale: v / 100 } })} />
      </Row>
      <Row label={t.barCentered}
        hint={(config.bar.style ?? "frame") === "frame" ? t.barCenteredHint : t.barCenteredAppsHint}>
        <Toggle label={t.barCentered} checked={config.bar.centered ?? false}
          onChange={(centered) => change({ bar: { centered } })} />
      </Row>
      <Row label={t.barIconSize} hint={t.barIconSizeHint}>
        <Segmented<DesktopIconSize> label={t.barIconSize} value={config.bar.iconSize ?? "medium"}
          options={[
            { value: "small", label: t.iconSizeSmall },
            { value: "medium", label: t.iconSizeMedium },
            { value: "large", label: t.iconSizeLarge },
            { value: "custom", label: t.iconSizeCustom },
          ]}
          onChange={(iconSize) => {
            const from = config.bar.iconSize ?? "medium";
            change({ bar: iconSize === "custom" && from !== "custom"
              ? { iconSize, customIconSize: BAR_ICON_STEPS[from] } : { iconSize } });
          }} />
      </Row>
      <SubRow open={config.bar.iconSize === "custom"} label={t.iconSizeCustom}>
        <Slider label={t.barIconSize} min={20} max={100} value={config.bar.customIconSize ?? 50} format={String}
          onChange={(customIconSize) => change({ bar: { customIconSize } })} />
      </SubRow>
      <Row label={t.barMonitors} hint={t.barMonitorsHint}>
        <Select<BarMonitorMode> label={t.barMonitors} value={config.bar.monitors?.mode ?? "all"}
          options={BAR_MONITOR_MODES.map((mode) => ({
            value: mode,
            label: mode === "primary" ? t.barMonitorsPrimary
              : mode === "selected" ? t.barMonitorsSelected : t.barMonitorsAll,
          }))}
          onChange={(mode) => change({ bar: { monitors: { mode } } })} />
      </Row>
      <SubRow open={config.bar.monitors?.mode === "selected"} label={t.barMonitorsChoose}
        hint={t.barMonitorsChooseHint} stacked>
        <BarMonitorList t={t} config={config} change={change} />
      </SubRow>
      <Row label={t.replaceTaskbar} hint={t.replaceTaskbarHint}>
        <Toggle label={t.replaceTaskbar} checked={config.general.replaceTaskbar}
          onChange={(replaceTaskbar) => change({ general: { replaceTaskbar } })} />
      </Row>
      <SubRow open={config.general.replaceTaskbar} label={t.taskbarOff} hint={t.taskbarOffHint}>
        <Toggle label={t.taskbarOff} checked={config.general.taskbarOff ?? false}
          onChange={(taskbarOff) => change({ general: { taskbarOff } })} />
      </SubRow>
      <SubRow open={config.general.replaceTaskbar && config.launcher.enabled} label={t.hideStart} hint={t.hideStartHint}>
        <Toggle label={t.hideStart} checked={config.general.hideStart ?? true}
          onChange={(hideStart) => change({ general: { hideStart } })} />
      </SubRow>
      <Row label={t.reserveSpace} hint={t.reserveSpaceHint}>
        <Toggle label={t.reserveSpace} checked={config.general.reserveSpace}
          onChange={(reserveSpace) => change({ general: { reserveSpace } })} />
      </Row>
    </Card>
    <Card id="bar-elements" title={t.barEntries}>
      <Row label={t.barDefaultTitle} hint={t.barDefaultTitleHint}>
        <TitleInput label={t.barDefaultTitle} value={config.bar.defaultTitle ?? DEFAULT_BAR_TITLE}
          onChange={(defaultTitle) => change({ bar: { defaultTitle } })} />
      </Row>
      {config.bar.entries.some((e) => e.id === "workspaces") && config.bar.entries.some((e) => e.id === "activeWindow") ? (
        <Row label={t.swapAppsName} hint={t.swapAppsNameHint}>
          <button type="button" className="tonal-button" onClick={() => {
            const entries = [...config.bar.entries];
            const apps = entries.findIndex((e) => e.id === "workspaces");
            const name = entries.findIndex((e) => e.id === "activeWindow");
            const appsEntry = entries[apps];
            const nameEntry = entries[name];
            if (!appsEntry || !nameEntry) return;
            entries[apps] = nameEntry;
            entries[name] = appsEntry;
            change({ bar: { entries } });
          }}>{t.swapAppsNameButton}</button>
        </Row>
      ) : null}
      <ListEditor items={config.bar.entries} names={entryNames} upLabel={t.moveUp} downLabel={t.moveDown}
        onChange={(entries) => change({ bar: { entries } })} />
    </Card>
    <Card id="bar-status" title={t.statusIcons}>
      <Row label={t.keyboardLanguage} hint={t.keyboardLanguageHint}>
        <Toggle label={t.keyboardLanguage}
          checked={config.bar.statusIcons.some((e) => e.id === "kbLayout" && e.enabled)}
          onChange={(enabled) => change({ bar: {
            statusIcons: config.bar.statusIcons.map((e) => e.id === "kbLayout" ? { ...e, enabled } : e),
          } })} />
      </Row>
      <ListEditor items={config.bar.statusIcons} names={statusNames} upLabel={t.moveUp} downLabel={t.moveDown}
        onChange={(statusIcons) => change({ bar: { statusIcons } })} />
    </Card>
    <Card id="bar-workspaces" title={t.workspaces}>
      <Row label={t.workspacesShowWindows}>
        <Toggle label={t.workspacesShowWindows} checked={config.bar.workspaces.showWindows}
          onChange={(showWindows) => change({ bar: { workspaces: { showWindows } } })} />
      </Row>
      <SubRow open={config.bar.workspaces.showWindows} label={t.workspacesApps}>
        <Stepper label={t.workspacesApps} min={1} max={20} value={config.bar.workspaces.maxWindowIcons}
          onChange={(maxWindowIcons) => change({ bar: { workspaces: { maxWindowIcons } } })} />
      </SubRow>
      <SubRow open={config.bar.workspaces.showWindows} label={t.workspacesPerMonitor}>
        <Toggle label={t.workspacesPerMonitor} checked={config.bar.workspaces.perMonitor}
          onChange={(perMonitor) => change({ bar: { workspaces: { perMonitor } } })} />
      </SubRow>
    </Card>
    <Card id="bar-clock" title={t.clock}>
      <Row label={t.clockIcon}>
        <Toggle label={t.clockIcon} checked={config.bar.clock.showIcon}
          onChange={(showIcon) => change({ bar: { clock: { showIcon } } })} />
      </Row>
      <Row label={t.clockDate}>
        <Toggle label={t.clockDate} checked={config.bar.clock.showDate}
          onChange={(showDate) => change({ bar: { clock: { showDate } } })} />
      </Row>
      <Row label={t.clockSeconds}>
        <Toggle label={t.clockSeconds} checked={config.bar.clock.showSeconds}
          onChange={(showSeconds) => change({ bar: { clock: { showSeconds } } })} />
      </Row>
      <Row label={t.clock12}>
        <Toggle label={t.clock12} checked={config.services.useTwelveHourClock}
          onChange={(useTwelveHourClock) => change({ services: { useTwelveHourClock } })} />
      </Row>
    </Card>
    <Card id="bar-logo" title={t.barLogo}>
      <div className="logo-picker">
        {config.bar.logo && customLogo ? (
          <img className="logo-preview" src={customLogo} alt=""
            style={{ borderRadius: `${logoRounding / 2}%`, objectFit: logoFit }} />
        ) : <img className="logo-preview brand-logo" src={kromaShellLogo} alt="" />}
        <div className="logo-text">
          <span className="row-label">{config.bar.logo ? t.logoCustom : t.logoDefault}</span>
          <span className={config.bar.logo ? "row-hint logo-path" : "row-hint"} title={config.bar.logo || undefined}>
            {config.bar.logo ? config.bar.logo.split(/[\\/]/).pop() : t.barLogoHint}
          </span>
        </div>
        <div className="logo-actions">
          {config.bar.logo ? (
            <button type="button" className="text-link" onClick={() => change({ bar: { logo: "" } })}>{t.logoReset}</button>
          ) : null}
          <button type="button" className="tonal-button"
            onClick={() => { pickLogo(t.logoImages).then((path) => { if (path) change({ bar: { logo: path } }); }).catch(() => {}); }}>
            {t.logoChoose}
          </button>
        </div>
      </div>
      {config.bar.logo ? (
        <>
          <Row label={t.logoFit} hint={t.logoFitHint}>
            <Segmented<LogoFit> label={t.logoFit} value={logoFit}
              options={[{ value: "cover", label: t.logoFitCover }, { value: "contain", label: t.logoFitContain }]}
              onChange={(next) => change({ bar: { logoFit: next } })} />
          </Row>
          <Row label={t.logoShape}>
            <Segmented label={t.logoShape} value={String(logoRounding)}
              options={[
                { value: "0", label: t.logoShapeSquare },
                { value: "30", label: t.logoShapeRounded },
                { value: "100", label: t.logoShapeCircle },
              ]}
              onChange={(next) => change({ bar: { logoRounding: Number(next) } })} />
          </Row>
          <Row label={t.logoRounding}>
            <Slider label={t.logoRounding} min={0} max={100} unit="%" value={logoRounding}
              onChange={(next) => change({ bar: { logoRounding: next } })} />
          </Row>
        </>
      ) : null}
    </Card>
    <Card id="bar-scroll" title={t.scroll}>
      <Row label={t.scrollWorkspaces}>
        <Toggle label={t.scrollWorkspaces} checked={config.bar.scrollActions.workspaces}
          onChange={(workspaces) => change({ bar: { scrollActions: { workspaces } } })} />
      </Row>
      <Row label={t.scrollVolume}>
        <Toggle label={t.scrollVolume} checked={config.bar.scrollActions.volume}
          onChange={(volume) => change({ bar: { scrollActions: { volume } } })} />
      </Row>
      <Row label={t.scrollBrightness}>
        <Toggle label={t.scrollBrightness} checked={config.bar.scrollActions.brightness}
          onChange={(brightness) => change({ bar: { scrollActions: { brightness } } })} />
      </Row>
    </Card>
  </>;
}
