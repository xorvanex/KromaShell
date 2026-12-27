import kromaShellLogo from "../assets/kromashell-logo.png";
import { Card, Row } from "../components/controls";
import type { Texts } from "../lib/i18n";
import type { CheckState } from "../lib/types";

export function AboutSection({
  t,
  version,
  checking,
  checkForUpdate,
}: {
  t: Texts;
  version: string;
  checking: CheckState;
  checkForUpdate: () => void;
}) {
  const status = checking === "checking"
    ? t.checking
    : checking === "current"
      ? t.upToDate
      : checking === "failed"
        ? t.checkFailed
        : undefined;
  return <>
    <Card id="about">
      <div className="about">
        <img className="about-logo brand-logo" src={kromaShellLogo} alt="" />
        <div>
          <h2 className="about-title">KromaShell</h2>
          <p className="about-body">{t.aboutBody}</p>
          <p className="about-version">{t.version} {version}</p>
        </div>
      </div>
    </Card>
    <Card id="about-engine" title={t.aboutEngineTitle}>
      <Row label={t.aboutEngineTitle} hint={t.aboutEngineBody}>
        <span className="about-badge">Rust · Tauri 2</span>
      </Row>
      <Row label={t.aboutLicenseTitle} hint={t.aboutLicenseBody}>
        <span className="about-badge">MIT</span>
      </Row>
    </Card>
    <Card id="about-updates" title={t.updates}>
      <Row label={t.checkNow} hint={status}>
        <button type="button" className="tonal-button" disabled={checking === "checking"} onClick={checkForUpdate}>
          {t.checkNow}
        </button>
      </Row>
    </Card>
  </>;
}
