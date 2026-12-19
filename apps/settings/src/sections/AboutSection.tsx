import kromaShellLogo from "../assets/kromashell-logo.png";
import { Card } from "../components/controls";
import type { Texts } from "../lib/i18n";

export function AboutSection({ t, version }: { t: Texts; version: string }) {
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
  </>;
}
