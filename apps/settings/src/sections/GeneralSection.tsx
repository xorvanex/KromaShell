import { useState } from "react";
import { setAutostart, type Config } from "../lib/config";
import { Card, Row, Select, SubRow, Toggle } from "../components/controls";
import { LANGUAGE_OPTIONS, type Texts } from "../lib/i18n";
import type { ChangeConfig, CheckState } from "../lib/types";

export function GeneralSection({
  t,
  config,
  change,
  autostart,
  setAutostartState,
  setError,
  checking,
  checkForUpdate,
  reset,
}: {
  t: Texts;
  config: Config;
  change: ChangeConfig;
  autostart: boolean | undefined;
  setAutostartState: (enabled: boolean) => void;
  setError: (error: string | null) => void;
  checking: CheckState;
  checkForUpdate: () => void;
  reset: () => void;
}) {
  const [confirmingReset, setConfirmingReset] = useState(false);
  return <>
    <Card id="general">
      <Row label={t.language}>
        <Select label={t.language} value={config.general.language}
          options={[{ value: "system", label: t.languageSystem }, ...LANGUAGE_OPTIONS]}
          onChange={(language) => change({ general: { language } })} />
      </Row>
      <Row label={t.autostart}>
        <Toggle label={t.autostart} checked={autostart}
          onChange={(enabled) => {
            setAutostartState(enabled);
            setAutostart(enabled).catch((e) => { setAutostartState(!enabled); setError(String(e)); });
          }} />
      </Row>
    </Card>
    <Card id="updates" title={t.updates}>
      <Row label={t.checkUpdates}>
        <Toggle label={t.checkUpdates} checked={config.general.checkUpdates}
          onChange={(checkUpdates) => change({ general: { checkUpdates } })} />
      </Row>
      <SubRow open={config.general.checkUpdates} label={t.autoUpdate}>
        <Toggle label={t.autoUpdate} checked={config.general.autoUpdate}
          onChange={(autoUpdate) => change({ general: { autoUpdate } })} />
      </SubRow>
      <Row label={t.checkNow} hint={checking === "checking" ? t.checking : checking === "current" ? t.upToDate : checking === "failed" ? t.checkFailed : undefined}>
        <button type="button" className="tonal-button" disabled={checking === "checking"} onClick={checkForUpdate}>{t.checkNow}</button>
      </Row>
    </Card>
    <div id="reset" className="danger-zone">
      {confirmingReset ? (
        <>
          <button type="button" className="text-button plain" onClick={() => setConfirmingReset(false)}>✕</button>
          <button type="button" className="tonal-button" onClick={() => { setConfirmingReset(false); reset(); }}>{t.reset}</button>
        </>
      ) : (
        <button type="button" className="text-button" onClick={() => setConfirmingReset(true)}>{t.reset}</button>
      )}
    </div>
  </>;
}
