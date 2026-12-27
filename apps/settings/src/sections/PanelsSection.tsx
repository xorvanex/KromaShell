import { LYRICS_ANIMATIONS, LYRICS_SOURCES, type Config, type LyricsAnimation, type LyricsSource } from "../lib/config";
import { Card, Row, Segmented, Select, Slider, SubRow, Toggle } from "../components/controls";
import type { Texts } from "../lib/i18n";
import type { ChangeConfig } from "../lib/types";

function lyricsAnimationLabel(t: Texts, value: LyricsAnimation): string {
  return { beautiful: t.lyricsBeautiful, sweep: t.lyricsSweep, word: t.lyricsWord, line: t.lyricsLine, fade: t.lyricsFade }[value];
}

function lyricsSourceLabel(t: Texts, value: LyricsSource): string {
  return {
    auto: t.lyricsSourceAuto, lrclib: "LRCLIB", unison: "Unison", betterLyrics: "Better Lyrics",
    netease: "NetEase", kugou: "Kugou", qq: "QQ Music",
  }[value];
}

export function PanelsSection({ t, config, change }: { t: Texts; config: Config; change: ChangeConfig }) {
  return <>
    <Card id="session" title={t.session}>
      <Row label={t.enabled} hint={t.sessionHint}>
        <Toggle label={t.session} checked={config.session.enabled}
          onChange={(enabled) => change({ session: { enabled } })} />
      </Row>
      <Row label={t.confirmPower} hint={t.confirmPowerHint}>
        <Toggle label={t.confirmPower} checked={config.session.confirmPower ?? true}
          onChange={(confirmPower) => change({ session: { confirmPower } })} />
      </Row>
    </Card>
    <Card id="dashboard" title={t.dashboard}>
      <Row label={t.enabled} hint={t.dashboardHint}>
        <Toggle label={t.dashboard} checked={config.dashboard.enabled}
          onChange={(enabled) => change({ dashboard: { enabled } })} />
      </Row>
      <SubRow open={config.dashboard.enabled} label={t.showOnHover}>
        <Toggle label={t.showOnHover} checked={config.dashboard.showOnHover}
          onChange={(showOnHover) => change({ dashboard: { showOnHover } })} />
      </SubRow>
      <SubRow open={config.dashboard.enabled} label={t.dashboardSize}>
        <Slider label={t.dashboardSize} unit="%" min={70} max={150}
          value={Math.round((config.dashboard.scale ?? 1) * 100)}
          onChange={(v) => change({ dashboard: { scale: v / 100 } })} />
      </SubRow>
      <Row label={t.side}>
        <Segmented label={t.side} value={config.dashboard.side}
          options={[
            { value: "top", label: t.barSideTop },
            { value: "bottom", label: t.barSideBottom },
            { value: "left", label: t.barSideLeft },
            { value: "right", label: t.barSideRight },
          ]}
          onChange={(side) => change({ dashboard: { side } })} />
      </Row>
      <Row label={t.performanceLayout} hint={t.performanceLayoutHint}>
        <Select label={t.performanceLayout} value={config.dashboard.performanceStyle ?? "rings"}
          options={[
            { value: "rings", label: t.performanceOrbit },
            { value: "tiles", label: t.performanceTiles },
            { value: "caelestia", label: t.performanceCaelestia },
          ]}
          onChange={(performanceStyle) => change({ dashboard: { performanceStyle: performanceStyle as "rings" | "tiles" | "caelestia" } })} />
      </Row>
    </Card>
    <Card id="music" title={t.musicTitle}>
      <Row label={t.lyricsIsland} hint={t.lyricsIslandHint}>
        <Toggle label={t.lyricsIsland} checked={config.dashboard.lyrics ?? false}
          onChange={(lyrics) => change({ dashboard: { lyrics } })} />
      </Row>
      <SubRow open={config.dashboard.lyrics ?? false} label={t.lyricsAnimation}>
        <Select label={t.lyricsAnimation} value={config.dashboard.lyricsAnimation ?? "sweep"}
          options={LYRICS_ANIMATIONS.map((value) => ({ value, label: lyricsAnimationLabel(t, value) }))}
          onChange={(lyricsAnimation) => change({ dashboard: { lyricsAnimation } })} />
      </SubRow>
      <Row label={t.lyricsSource} hint={t.lyricsSourceHint}>
        <Select label={t.lyricsSource} value={config.dashboard.lyricsSource ?? "auto"}
          options={LYRICS_SOURCES.map((value) => ({ value, label: lyricsSourceLabel(t, value) }))}
          onChange={(lyricsSource) => change({ dashboard: { lyricsSource } })} />
      </Row>
      <Row label={t.mediaStyle}>
        <Select label={t.mediaStyle} value={config.dashboard.mediaStyle ?? "front"}
          options={[
            { value: "front", label: t.mediaFront },
            { value: "classic", label: t.mediaClassic },
          ]}
          onChange={(mediaStyle) => change({ dashboard: { mediaStyle: mediaStyle as "front" | "classic" } })} />
      </Row>
    </Card>
    <Card id="launcher" title={t.launcher}>
      <Row label={t.enabled} hint={t.launcherHint}>
        <Toggle label={t.launcher} checked={config.launcher.enabled}
          onChange={(enabled) => change({ launcher: { enabled } })} />
      </Row>
      <Row label={t.side}>
        <Segmented label={t.side} value={config.launcher.side}
          options={[
            { value: "bottom", label: t.barSideBottom },
            { value: "top", label: t.barSideTop },
            { value: "left", label: t.barSideLeft },
            { value: "right", label: t.barSideRight },
          ]}
          onChange={(side) => change({ launcher: { side } })} />
      </Row>
      <Row label={t.calculator}>
        <Toggle label={t.calculator} checked={config.launcher.enableCalculator}
          onChange={(enableCalculator) => change({ launcher: { enableCalculator } })} />
      </Row>
    </Card>
  </>;
}
