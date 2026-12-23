import { useEffect, useState, type CSSProperties } from "react";
import { defaultConfig, listFonts, VARIANTS, type Config } from "../lib/config";
import { Card, ColourInput, Row, Segmented, Select, Slider, SubRow, Toggle } from "../components/controls";
import { FONTS_CHANGED, GoogleFonts } from "../components/GoogleFonts";
import type { Texts } from "../lib/i18n";
import { QuickActions } from "../components/QuickActions";
import type { ChangeConfig } from "../lib/types";

/** Quick choices for the system's main colour (`theme.sourceColor`). */
const MAIN_COLOURS = ["#d32f2f", "#f57c00", "#fbc02d", "#388e3c", "#00897b", "#1e88e5", "#5e35b1", "#d81b60"];

/** A font family picker (every font installed) with a preview of the one
 * chosen. */
function FontRow({ label, value, onChange }: { label: string; value: string; onChange: (font: string) => void }) {
  const [fonts, setFonts] = useState<string[]>([]);
  useEffect(() => {
    let alive = true;
    const load = () => listFonts().then((list) => { if (alive) setFonts(list); }).catch(() => { /* The typed name still works. */ });
    void load();
    // A font installed from Google Fonts joins the list.
    window.addEventListener(FONTS_CHANGED, load);
    return () => { alive = false; window.removeEventListener(FONTS_CHANGED, load); };
  }, []);
  // The configured font may not be installed: keep it visible as the choice.
  const options = fonts.includes(value) || !value ? fonts : [value, ...fonts];
  return <Row label={label} stacked>
    {fonts.length === 0
      ? <input className="text-input" value={value} aria-label={label}
        onChange={(event) => onChange(event.target.value)} />
      : <Select label={label} value={value}
        options={options.map((font) => ({ value: font, label: font }))}
        onChange={onChange} />}
    <span className="font-preview" style={{ fontFamily: `"${value}", sans-serif` }} aria-hidden="true">
      Aa Bb Cc · 0123 · The quick brown fox
    </span>
  </Row>;
}

export function StyleSection({ t, config, change }: { t: Texts; config: Config; change: ChangeConfig }) {
  return <>
    <Card id="quick-actions" title={t.quickActions}>
      <QuickActions t={t} config={config} change={change} />
    </Card>
    <Card id="theme-colour" title={t.colourSource}>
      <Row label={t.colourSource} hint={t.colourSourceHint} stacked>
        <Segmented label={t.colourSource} value={config.theme.source}
          options={[
            { value: "wallpaper", label: t.sourceWallpaper },
            { value: "accent", label: t.sourceAccent },
            { value: "custom", label: t.sourceCustom },
          ]}
          onChange={(source) => change({ theme: { source } })} />
      </Row>
      <Row label={t.mainColours} hint={t.mainColoursHint} stacked>
        <div className="colour-choices" role="radiogroup" aria-label={t.mainColours}>
          {MAIN_COLOURS.map((colour) => {
            const chosen = config.theme.source === "custom" && config.theme.sourceColor.toLowerCase() === colour;
            return (
              <button key={colour} type="button" role="radio" aria-checked={chosen} aria-label={colour}
                className="colour-choice" style={{ background: colour, "--c": colour } as CSSProperties}
                onClick={() => change({ theme: { source: "custom", sourceColor: colour } })} />
            );
          })}
        </div>
      </Row>
      <SubRow open={config.theme.source === "custom"} label={t.customColour}>
        <ColourInput label={t.customColour} value={config.theme.sourceColor}
          onChange={(sourceColor) => change({ theme: { sourceColor } })} />
      </SubRow>
      <Row label={t.resetThemeColour}>
        <button type="button" className="tonal-button"
          onClick={() => void defaultConfig().then((d) => change({
            theme: { source: d.theme.source, sourceColor: d.theme.sourceColor, variant: d.theme.variant },
          }))}>{t.resetThemeColour}</button>
      </Row>
      <Row label={t.mode}>
        <Segmented label={t.mode} value={config.theme.mode}
          options={[
            { value: "dark", label: t.modeDark },
            { value: "light", label: t.modeLight },
            { value: "system", label: t.modeSystem },
          ]}
          onChange={(mode) => change({ theme: { mode } })} />
      </Row>
      <Row label={t.variant} stacked>
        <div className="chips" role="radiogroup" aria-label={t.variant}>
          {VARIANTS.map((variant, i) => (
            <button key={variant} type="button" role="radio" aria-checked={config.theme.variant === variant}
              className="chip" onClick={() => change({ theme: { variant } })}>
              {(t.variantNames as string[])[i] ?? variant}
            </button>
          ))}
        </div>
      </Row>
    </Card>
    <Card id="liquid-glass" title={t.liquidGlass}>
      <Row label={t.liquidGlass} hint={t.liquidGlassHint}>
        <Toggle label={t.liquidGlass} checked={config.theme.liquidGlass ?? false}
          onChange={(liquidGlass) => change({ theme: { liquidGlass } })} />
      </Row>
      <SubRow open={config.theme.liquidGlass ?? false} label={t.glassTint}>
        <Slider label={t.glassTint} unit="%" min={0} max={100} value={Math.round((config.theme.glassTint ?? 0.22) * 100)}
          onChange={(v) => change({ theme: { glassTint: v / 100 } })} />
      </SubRow>
      <SubRow open={config.theme.liquidGlass ?? false} label={t.glassFrame}>
        <Segmented<"soft" | "clear" | "pane"> label={t.glassFrame} value={config.theme.glassFrame ?? "soft"}
          options={[
            { value: "pane", label: t.glassFramePane },
            { value: "clear", label: t.glassFrameClear },
            { value: "soft", label: t.glassFrameSoft },
          ]}
          onChange={(glassFrame) => change({ theme: { glassFrame } })} />
      </SubRow>
      <SubRow open={config.theme.liquidGlass ?? false} label={t.frameTransparency}>
        <Slider label={t.frameTransparency} unit="%" min={0} max={100} value={Math.round((config.theme.frameTransparency ?? 1) * 100)}
          onChange={(v) => change({ theme: { frameTransparency: v / 100 } })} />
      </SubRow>
    </Card>
    <Card id="transparency" title={t.transparency}>
      <Row label={t.transparency} hint={t.transparencyHint}>
        <Toggle label={t.transparency} checked={config.appearance.transparency.enabled}
          onChange={(enabled) => change({ appearance: { transparency: { enabled } } })} />
      </Row>
      <SubRow open={config.appearance.transparency.enabled} label={t.transparencyBase}>
        <Slider label={t.transparencyBase} unit="%" min={20} max={100}
          value={Math.round(config.appearance.transparency.base * 100)}
          onChange={(v) => change({ appearance: { transparency: { base: v / 100 } } })} />
      </SubRow>
      <SubRow open={config.appearance.transparency.enabled} label={t.transparencyLayers}>
        <Slider label={t.transparencyLayers} unit="%" min={10} max={100}
          value={Math.round(config.appearance.transparency.layers * 100)}
          onChange={(v) => change({ appearance: { transparency: { layers: v / 100 } } })} />
      </SubRow>
    </Card>
    <Card id="fonts" title={t.fonts}>
      <FontRow label={t.fontSans} value={config.appearance.font.family.sans}
        onChange={(sans) => change({ appearance: { font: { family: { sans } } } })} />
      <FontRow label={t.fontMono} value={config.appearance.font.family.mono}
        onChange={(mono) => change({ appearance: { font: { family: { mono } } } })} />
      <Row label={t.googleFonts} stacked>
        <GoogleFonts t={t} onUse={(sans) => change({ appearance: { font: { family: { sans } } } })} />
      </Row>
    </Card>
    <Card id="scale" title={t.scale}>
      {([
        ["rounding", t.scaleRounding],
        ["spacing", t.scaleSpacing],
        ["padding", t.scalePadding],
      ] as const).map(([key, label]) => (
        <Row key={key} label={label}>
          <Slider label={label} unit="%" min={50} max={200} value={Math.round(config.appearance[key].scale * 100)}
            onChange={(v) => change({ appearance: { [key]: { scale: v / 100 } } })} />
        </Row>
      ))}
      <Row label={t.scaleFont}>
        <Slider label={t.scaleFont} unit="%" min={75} max={175} value={Math.round(config.appearance.font.size.scale * 100)}
          onChange={(v) => change({ appearance: { font: { size: { scale: v / 100 } } } })} />
      </Row>
    </Card>
  </>;
}
