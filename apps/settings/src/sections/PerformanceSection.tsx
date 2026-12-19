import type { Config } from "../lib/config";
import { Card, Row, VisualChoices } from "../components/controls";
import type { Texts } from "../lib/i18n";
import { Glyph } from "../components/Glyph";
import type { ChangeConfig } from "../lib/types";

export function PerformanceSection({ t, config, change }: { t: Texts; config: Config; change: ChangeConfig }) {
  return <>
    <Card id="performance-profile" title={t.performance} hint={t.performanceIntro}>
      <div className="performance-choices">
        <VisualChoices label={t.performance} hideLabel value={config.appearance.performance ?? "balanced"}
          columns={3}
          options={[
            { value: "max", label: t.performanceMax, preview: <Glyph name="bolt" size={22} /> },
            { value: "balanced", label: t.performanceBalanced, preview: <Glyph name="balance" size={22} /> },
            { value: "visual", label: t.performanceVisual, preview: <Glyph name="sparkles" size={22} /> },
          ]}
          onChange={(performance) => change({ appearance: { performance } })} />
        <p className="card-note">{t.performanceHint}</p>
      </div>
    </Card>
    <Card id="performance-quick" title={t.performanceDisableEffects}>
      <Row label={t.performanceDisableEffects} hint={t.performanceEffectsHint}>
        <button type="button" className="tonal-button" onClick={() => change({
          appearance: {
            neonFrame: false,
            transparency: { enabled: false },
            startupAnimation: false,
            shutdownAnimation: false,
          },
          launcher: { galleryAnimation: false },
        })}>{t.performanceDisableEffects}</button>
      </Row>
    </Card>
  </>;
}
