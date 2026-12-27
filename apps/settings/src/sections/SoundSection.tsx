import type { Config } from "../lib/config";
import { Card, Row, Segmented, Slider, Stepper, SubRow, Toggle } from "../components/controls";
import type { Texts } from "../lib/i18n";
import type { ChangeConfig } from "../lib/types";

export function SoundSection({ t, config, change }: { t: Texts; config: Config; change: ChangeConfig }) {
  return <>
    <Card id="osd" title={t.osd}>
      <Row label={t.enabled} hint={t.osdHint}>
        <Toggle label={t.osd} checked={config.osd.enabled}
          onChange={(enabled) => change({ osd: { enabled } })} />
      </Row>
      <Row label={t.hideDelay}>
        <Stepper label={t.hideDelay} min={500} max={8000} step={500} value={config.osd.hideDelay}
          format={(v) => `${(v / 1000).toFixed(1)} s`} onChange={(hideDelay) => change({ osd: { hideDelay } })} />
      </Row>
      <Row label={t.brightness}>
        <Toggle label={t.brightness} checked={config.osd.enableBrightness}
          onChange={(enableBrightness) => change({ osd: { enableBrightness } })} />
      </Row>
      <Row label={t.mixer} hint={t.mixerHint}>
        <Toggle label={t.mixer} checked={config.osd.enableMixer ?? true}
          onChange={(enableMixer) => change({ osd: { enableMixer } })} />
      </Row>
      <Row label={t.osdPosition} hint={t.osdPositionHint}>
        <Segmented<"top" | "center" | "bottom"> label={t.osdPosition} value={config.osd.position ?? "center"}
          options={[
            { value: "top", label: t.osdTop },
            { value: "center", label: t.osdCenter },
            { value: "bottom", label: t.osdBottom },
          ]}
          onChange={(position) => change({ osd: { position } })} />
      </Row>
      <SubRow open={config.osd.enableMixer ?? true} label={t.volumeIconOpensMixer} hint={t.volumeIconOpensMixerHint}>
        <Toggle label={t.volumeIconOpensMixer} checked={config.osd.volumeIconOpensMixer ?? false}
          onChange={(volumeIconOpensMixer) => change({ osd: { volumeIconOpensMixer } })} />
      </SubRow>
    </Card>
    <Card id="audio" title={t.audio}>
      <Row label={t.maxVolume}>
        <Slider label={t.maxVolume} unit="%" min={10} max={100} value={Math.round(config.services.maxVolume * 100)}
          onChange={(v) => change({ services: { maxVolume: v / 100 } })} />
      </Row>
      <Row label={t.audioStep}>
        <Stepper label={t.audioStep} min={1} max={20} value={Math.round(config.services.audioIncrement * 100)}
          format={(v) => `${v} %`} onChange={(v) => change({ services: { audioIncrement: v / 100 } })} />
      </Row>
      <Row label={t.brightnessStep}>
        <Stepper label={t.brightnessStep} min={1} max={25} value={Math.round(config.services.brightnessIncrement * 100)}
          format={(v) => `${v} %`} onChange={(v) => change({ services: { brightnessIncrement: v / 100 } })} />
      </Row>
    </Card>
  </>;
}
