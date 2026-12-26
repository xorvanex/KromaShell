import kromaShellLogo from "../assets/kromashell-logo.png";
import { pickLogo, type Config } from "../lib/config";
import { Card, ListEditor, Row, Segmented, Stepper, SubRow, Toggle } from "../components/controls";
import type { Texts } from "../lib/i18n";
import type { ChangeConfig } from "../lib/types";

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
      <Row label={t.barCentered} hint={t.barCenteredHint}>
        <Toggle label={t.barCentered} checked={config.bar.centered ?? false}
          onChange={(centered) => change({ bar: { centered } })} />
      </Row>
      <Row label={t.replaceTaskbar} hint={t.replaceTaskbarHint}>
        <Toggle label={t.replaceTaskbar} checked={config.general.replaceTaskbar}
          onChange={(replaceTaskbar) => change({ general: { replaceTaskbar } })} />
      </Row>
      <Row label={t.reserveSpace} hint={t.reserveSpaceHint}>
        <Toggle label={t.reserveSpace} checked={config.general.reserveSpace}
          onChange={(reserveSpace) => change({ general: { reserveSpace } })} />
      </Row>
    </Card>
    <Card id="bar-elements" title={t.barEntries}>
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
        <img className={config.bar.logo && customLogo ? "logo-preview" : "logo-preview brand-logo"}
          src={config.bar.logo ? customLogo ?? kromaShellLogo : kromaShellLogo} alt="" />
        <div className="logo-text">
          <span className="row-label">{config.bar.logo ? t.logoCustom : t.logoDefault}</span>
          <span className={config.bar.logo ? "row-hint logo-path" : "row-hint"} title={config.bar.logo || undefined}>{config.bar.logo || t.barLogoHint}</span>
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
