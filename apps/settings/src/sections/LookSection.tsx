import { useRef } from "react";
import type { Config } from "../lib/config";
import { ColourPicker } from "../components/ColourEditor";
import { Card, Row, Segmented, Slider, Toggle } from "../components/controls";
import type { Texts } from "../lib/i18n";
import type { ChangeConfig } from "../lib/types";

export function LookSection({ t, config, change }: { t: Texts; config: Config; change: ChangeConfig }) {
  const lastNeon = useRef("#00e5ff");
  return <>
    <Card id="border" title={t.border}>
      <Row label={t.borderThickness}>
        <Slider label={t.borderThickness} min={2} max={40} value={config.border.thickness}
          onChange={(thickness) => change({ border: { thickness } })} />
      </Row>
      <Row label={t.borderRounding}>
        <Slider label={t.borderRounding} min={0} max={60} value={config.border.rounding}
          onChange={(rounding) => change({ border: { rounding } })} />
      </Row>
      <Row label={t.borderSmoothing} hint={t.borderSmoothingHint}>
        <Slider label={t.borderSmoothing} min={0} max={60} value={config.border.smoothing}
          onChange={(smoothing) => change({ border: { smoothing } })} />
      </Row>
    </Card>
    <Card id="neon" title={t.neonFrame}>
      <Row id="neon-toggle" label={t.enabled} hint={t.neonFrameHint}>
        <Toggle label={t.neonFrame} checked={config.appearance.neonFrame ?? true}
          onChange={(neonFrame) => change({ appearance: { neonFrame } })} />
      </Row>
      {(config.appearance.neonFrame ?? true) ? <>
        <Row id="neon-colour" label={t.neonColour} hint={t.neonColourHint}>
          <Segmented label={t.neonColour} value={config.appearance.neonColor ? "own" : "song"}
            options={[{ value: "song", label: t.neonColourSong }, { value: "own", label: t.neonColourOwn }]}
            onChange={(source) => {
              if (config.appearance.neonColor) lastNeon.current = config.appearance.neonColor;
              change({ appearance: { neonColor: source === "own" ? lastNeon.current : "" } });
            }} />
        </Row>
        {config.appearance.neonColor ? <div className="gradient-editor">
          <ColourPicker t={t} label={t.neonColour} value={config.appearance.neonColor.toLowerCase()}
            onChange={(neonColor) => change({ appearance: { neonColor } })} />
        </div> : null}
        <Row id="neon-speed" label={t.neonSpeed} hint={t.neonSpeedHint}>
          <Slider label={t.neonSpeed} min={25} max={400} value={Math.round((config.appearance.neonSpeed ?? 1) * 100)}
            format={(v) => `${(v / 100).toFixed(2)}×`}
            onChange={(v) => change({ appearance: { neonSpeed: v / 100 } })} />
        </Row>
        <Row id="neon-width" label={t.neonWidth} hint={t.neonWidthHint}>
          <Slider label={t.neonWidth} unit="%" min={25} max={400} value={Math.round((config.appearance.neonWidth ?? 1) * 100)}
            onChange={(v) => change({ appearance: { neonWidth: v / 100 } })} />
        </Row>
        <Row id="neon-height" label={t.neonHeight} hint={t.neonHeightHint}>
          <Slider label={t.neonHeight} unit="%" min={25} max={400} value={Math.round((config.appearance.neonHeight ?? 1) * 100)}
            onChange={(v) => change({ appearance: { neonHeight: v / 100 } })} />
        </Row>
        <Row id="neon-expand" label={t.neonExpand} hint={t.neonExpandHint}>
          <Slider label={t.neonExpand} unit="%" min={0} max={300} value={Math.round((config.appearance.neonExpand ?? 1) * 100)}
            onChange={(v) => change({ appearance: { neonExpand: v / 100 } })} />
        </Row>
        <Row id="neon-intensity" label={t.neonIntensity} hint={t.neonIntensityHint}>
          <Slider label={t.neonIntensity} unit="%" min={20} max={200} value={Math.round((config.appearance.neonIntensity ?? 1) * 100)}
            onChange={(v) => change({ appearance: { neonIntensity: v / 100 } })} />
        </Row>
      </> : null}
    </Card>
    <Card id="animations" title={t.animations} hint={t.animationsHint}>
      <Row label={t.animations}>
        <Slider label={t.animations} min={0} max={300} value={Math.round(config.appearance.animScale * 100)}
          format={(v) => (v === 0 ? "—" : `${(v / 100).toFixed(1)}×`)}
          onChange={(v) => change({ appearance: { animScale: v / 100 } })} />
      </Row>
      <Row label={t.startupAnimation} hint={t.startupAnimationHint}>
        <Toggle label={t.startupAnimation} checked={config.appearance.startupAnimation ?? true}
          onChange={(startupAnimation) => change({ appearance: { startupAnimation } })} />
      </Row>
      <Row label={t.shutdownAnimation} hint={t.shutdownAnimationHint}>
        <Toggle label={t.shutdownAnimation} checked={config.appearance.shutdownAnimation ?? true}
          onChange={(shutdownAnimation) => change({ appearance: { shutdownAnimation } })} />
      </Row>
    </Card>
  </>;
}
