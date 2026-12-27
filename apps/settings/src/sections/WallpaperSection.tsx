import type { Config, Palette } from "../lib/config";
import { Card, Row, Segmented, Toggle } from "../components/controls";
import type { Texts } from "../lib/i18n";
import { WallpaperGallery } from "../components/WallpaperGallery";
import { AnimatedWallpaper, MusicalWallpaper, ScreenWallpapers, WallpaperFolderCard } from "../components/WallpaperSettings";
import type { ChangeConfig } from "../lib/types";

export function WallpaperSection({
  t,
  config,
  change,
  palette,
  wallpaper,
  setWallpaper,
  liveWallpaper,
  setups,
}: {
  t: Texts;
  config: Config;
  change: ChangeConfig;
  palette: Palette | null;
  wallpaper: string | null;
  setWallpaper: (preview: string | null) => void;
  liveWallpaper: string;
  setups: number;
}) {
  return <>
    <div className="hero">
      <div className="hero-wallpaper" style={wallpaper ? { backgroundImage: `url(${wallpaper})` } : undefined}>
        <div className="hero-frame" />
      </div>
      {palette ? <div className="swatches" aria-label={t.palette}>
        {["primary", "secondary", "tertiary", "primaryContainer", "secondaryContainer", "tertiaryContainer", "surfaceContainerHigh", "error"]
          .map((role) => <span key={role} className="swatch" title={role} style={{ background: palette[role] }} />)}
      </div> : null}
    </div>
    <div id="wallpaper">
      <WallpaperGallery key={setups} texts={t} animated={liveWallpaper !== ""}
        onApplied={(preview) => {
          setWallpaper(preview);
          // One wallpaper at a time: a picture takes the animated one off.
          if (liveWallpaper || config.desktop.musicWallpaper) change({ desktop: { liveWallpaper: "", musicWallpaper: false } });
        }}
        onAnimated={(path) => change({ desktop: { liveWallpaper: path, musicWallpaper: false } })} />
    </div>
    <ScreenWallpapers t={t} config={config} change={change} shared={wallpaper} />
    <AnimatedWallpaper t={t} config={config} change={change} />
    <MusicalWallpaper t={t} config={config} change={change} />
    <WallpaperFolderCard t={t} config={config} change={change} />
    <Card id="wallpaper-gallery" title={t.galleryStyle}>
      <Row label={t.galleryStyle}>
        <Segmented label={t.galleryStyle} value={config.launcher.galleryStyle}
          options={[
            { value: "cinematic", label: t.galleryCinematic },
            { value: "minimal", label: t.galleryMinimal },
            { value: "neon", label: t.galleryNeon },
          ]}
          onChange={(galleryStyle) => change({ launcher: { galleryStyle: galleryStyle as "cinematic" | "minimal" | "neon" } })} />
      </Row>
      <Row label={t.galleryAnimation}>
        <Toggle label={t.galleryAnimation} checked={config.launcher.galleryAnimation}
          onChange={(galleryAnimation) => change({ launcher: { galleryAnimation } })} />
      </Row>
    </Card>
  </>;
}
