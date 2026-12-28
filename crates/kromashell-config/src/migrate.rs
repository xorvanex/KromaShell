use crate::{
    defaults::{WIDGET_STYLES, widget_min_size},
    schema::{CURRENT_VERSION, Config, DEFAULT_BAR_TITLE, Entry, LYRICS_SOURCES, Visual, Widget},
    store::parse_hex,
};

/// Clamps values the shell cannot draw sensibly and migrates older configs.
pub(crate) fn sanitize(mut config: Config) -> Config {
    let b = &mut config.border;
    b.thickness = b.thickness.clamp(2.0, 60.0);
    b.rounding = b.rounding.clamp(0.0, 80.0);
    b.smoothing = b.smoothing.clamp(0.0, 80.0);
    let a = &mut config.appearance;
    a.anim_scale = a.anim_scale.clamp(0.0, 5.0);
    if parse_hex(&a.neon_color).is_none() {
        a.neon_color.clear();
    }
    a.neon_speed = a.neon_speed.clamp(0.25, 4.0);
    a.neon_width = a.neon_width.clamp(0.25, 4.0);
    a.neon_height = a.neon_height.clamp(0.25, 4.0);
    a.neon_expand = a.neon_expand.clamp(0.0, 3.0);
    a.neon_intensity = a.neon_intensity.clamp(0.2, 2.0);
    for scale in [
        &mut a.rounding,
        &mut a.spacing,
        &mut a.padding,
        &mut a.font.size,
    ] {
        scale.scale = scale.scale.clamp(0.25, 4.0);
    }
    a.transparency.base = a.transparency.base.clamp(0.0, 1.0);
    a.transparency.layers = a.transparency.layers.clamp(0.0, 1.0);
    config.bar.workspaces.shown = config.bar.workspaces.shown.clamp(1, 20);
    config.bar.custom_icon_size = config.bar.custom_icon_size.clamp(20, 100);
    config.bar.logo_rounding = config.bar.logo_rounding.min(100);
    if !config.bar.frameless() {
        config.bar.style = "frame".into();
    }
    let title = config.bar.default_title.trim().to_string();
    config.bar.default_title = if title.is_empty() {
        DEFAULT_BAR_TITLE.to_string()
    } else {
        title
    };
    let mut seen = std::collections::BTreeSet::new();
    config.bar.monitors.selected = std::mem::take(&mut config.bar.monitors.selected)
        .into_iter()
        .map(|id| id.trim().to_lowercase())
        .filter(|id| !id.is_empty() && seen.insert(id.clone()))
        .collect();
    // Lists saved before an item existed lack it: it joins, switched off,
    // before the clock (or last), so Settings offers it.
    for id in ["weather", "claudeQuota"] {
        if !config.bar.entries.iter().any(|e| e.id == id) {
            let at = config
                .bar
                .entries
                .iter()
                .position(|e| e.id == "clock")
                .unwrap_or(config.bar.entries.len());
            config.bar.entries.insert(
                at,
                Entry {
                    id: id.to_string(),
                    enabled: false,
                },
            );
        }
    }
    // The bell, new: on, before the user's picture (or last).
    if !config.bar.entries.iter().any(|e| e.id == "notifications") {
        let entries = &mut config.bar.entries;
        let at = entries.iter().position(|e| e.id == "power");
        entries.insert(
            at.unwrap_or(entries.len()),
            Entry {
                id: "notifications".to_string(),
                enabled: true,
            },
        );
    }
    // The bar's music item, new: before the tray (or the weather, or
    // the clock), on, since it only shows while something plays.
    if !config.bar.entries.iter().any(|e| e.id == "music") {
        let at = ["tray", "weather", "clock"]
            .iter()
            .find_map(|id| config.bar.entries.iter().position(|e| e.id == *id))
            .unwrap_or(config.bar.entries.len());
        config.bar.entries.insert(
            at,
            Entry {
                id: "music".to_string(),
                enabled: true,
            },
        );
    }
    // Version 3: the language indicator became the keyboard switcher,
    // on by default; before, it did nothing and was off.
    if config.version < 3 {
        match config
            .bar
            .status_icons
            .iter_mut()
            .find(|e| e.id == "kbLayout")
        {
            Some(entry) => entry.enabled = true,
            None => config.bar.status_icons.insert(
                0,
                Entry {
                    id: "kbLayout".to_string(),
                    enabled: true,
                },
            ),
        }
    }
    if config.launcher.action_prefix.trim().is_empty() {
        config.launcher.action_prefix = ">".into();
    }
    if config.launcher.win_numbers != "desktops" {
        config.launcher.win_numbers = "apps".into();
    }
    // Settings clears a shortcut by leaving it empty.
    config.launcher.shortcuts = std::mem::take(&mut config.launcher.shortcuts)
        .into_iter()
        .map(|(id, keys)| (id.trim().to_lowercase(), keys.trim().to_lowercase()))
        .filter(|(id, keys)| !id.is_empty() && !keys.is_empty())
        .collect();
    // Version 4: the control centre, beside the user's picture, took over
    // what the status icons did: only the battery stays in the bar (and
    // the keyboard's language, which is more than an icon).
    if config.version < 4 && config.session.enabled {
        for entry in &mut config.bar.status_icons {
            if !matches!(entry.id.as_str(), "battery" | "kbLayout") {
                entry.enabled = false;
            }
        }
        match config.bar.entries.iter_mut().find(|e| e.id == "power") {
            Some(entry) => entry.enabled = true,
            None => config.bar.entries.push(Entry {
                id: "power".to_string(),
                enabled: true,
            }),
        }
    }
    let desktop = &mut config.desktop;
    for list in std::iter::once(&mut desktop.widgets)
        .chain(desktop.layouts.values_mut())
        .chain(desktop.themes.iter_mut().map(|t| &mut t.widgets))
    {
        let dates: Vec<Widget> = list.iter_mut().filter_map(Widget::take_date).collect();
        list.extend(dates);
    }
    if config.osd.volume_icon_opens_mixer && config.osd.enable_mixer {
        match config.bar.status_icons.iter_mut().find(|e| e.id == "audio") {
            Some(entry) => entry.enabled = true,
            None => {
                let at = config
                    .bar
                    .status_icons
                    .iter()
                    .position(|e| e.id == "lockStatus")
                    .map_or(0, |i| i + 1);
                config.bar.status_icons.insert(
                    at,
                    Entry {
                        id: "audio".to_string(),
                        enabled: true,
                    },
                );
            }
        }
        match config
            .bar
            .entries
            .iter_mut()
            .find(|e| e.id == "statusIcons")
        {
            Some(entry) => entry.enabled = true,
            None => {
                let at = ["clock", "power"]
                    .iter()
                    .find_map(|id| config.bar.entries.iter().position(|e| e.id == *id))
                    .unwrap_or(config.bar.entries.len());
                config.bar.entries.insert(
                    at,
                    Entry {
                        id: "statusIcons".to_string(),
                        enabled: true,
                    },
                );
            }
        }
    }
    // 0.1.96 had depth as a style of its own, always without a card and
    // white unless given a colour.
    for w in desktop
        .widgets
        .iter_mut()
        .chain(desktop.layouts.values_mut().flatten())
        .chain(desktop.themes.iter_mut().flat_map(|t| &mut t.widgets))
    {
        if w.kind == "clock" && w.style == "depth" {
            w.style = "huge".into();
            w.depth = true;
            w.background = "none".into();
            if parse_hex(&w.color).is_none() {
                w.color = "#ffffff".into();
            }
        }
        if w.kind == "claude" && w.style == "limits" {
            w.style = "summary".into();
        }
    }
    config.dashboard.scale = config.dashboard.scale.clamp(0.7, 1.5);
    config.bar.scale = config.bar.scale.clamp(0.7, 1.5);
    if !matches!(
        config.dashboard.lyrics_animation.as_str(),
        "beautiful" | "sweep" | "word" | "line" | "fade"
    ) {
        config.dashboard.lyrics_animation = "sweep".into();
    }
    if !LYRICS_SOURCES.contains(&config.dashboard.lyrics_source.as_str()) {
        config.dashboard.lyrics_source = "auto".into();
    }
    if !matches!(config.osd.position.as_str(), "top" | "center" | "bottom") {
        config.osd.position = "center".into();
    }
    if !matches!(config.dashboard.media_style.as_str(), "front" | "classic") {
        config.dashboard.media_style = "front".into();
    }
    if !matches!(
        config.desktop.hover_effect.as_str(),
        "lift" | "glow" | "tile" | "none"
    ) {
        config.desktop.hover_effect = "lift".into();
    }
    if !matches!(
        config.desktop.icon_size.as_str(),
        "small" | "medium" | "large" | "custom"
    ) {
        config.desktop.icon_size = "medium".into();
    }
    config.desktop.custom_icon_size = config.desktop.custom_icon_size.clamp(16, 64);
    if !matches!(config.desktop.arrange.as_str(), "free" | "categories") {
        config.desktop.arrange = "free".into();
    }
    for w in &mut config.desktop.widgets {
        let styles = WIDGET_STYLES
            .iter()
            .find(|(kind, _)| *kind == w.kind)
            .map_or(&[][..], |(_, styles)| *styles);
        if !styles.contains(&w.style.as_str()) {
            w.style = styles.first().copied().unwrap_or_default().into();
        }
        for (color, own) in [(&mut w.color, "primary"), (&mut w.color2, "tertiary")] {
            if !matches!(color.as_str(), "primary" | "secondary" | "tertiary")
                && parse_hex(color).is_none()
            {
                *color = own.into();
            }
        }
        if !matches!(w.background.as_str(), "glass" | "liquid" | "solid" | "none") {
            w.background = "glass".into();
        }
        w.bars = w.bars.min(256);
        if !Visual::Flow.choices().contains(&w.flow.as_str()) {
            w.flow.clear();
        }
        for (value, choices, own) in [
            (&mut w.grow, Visual::Grow.choices(), "bottom"),
            (&mut w.sense, Visual::Sense.choices(), "normal"),
            (&mut w.tone, Visual::Tone.choices(), "even"),
            (&mut w.look, Visual::Look.choices(), "color"),
            (&mut w.blend, Visual::Blend.choices(), "none"),
        ] {
            if !choices.contains(&value.as_str()) {
                *value = own.into();
            }
        }
        let (min_w, min_h) = widget_min_size(&w.kind, &w.style);
        w.width = w.width.clamp(min_w, 2000.0);
        w.height = w.height.clamp(min_h, 2000.0);
        w.x = w.x.clamp(0.0, 0.98);
        w.y = w.y.clamp(0.0, 0.98);
        w.tilt = w.tilt.clamp(-35.0, 35.0);
    }
    let s = &mut config.services;
    s.max_volume = s.max_volume.clamp(0.1, 1.0);
    s.audio_increment = s.audio_increment.clamp(0.01, 0.5);
    s.brightness_increment = s.brightness_increment.clamp(0.01, 0.5);
    config.version = CURRENT_VERSION;
    config
}
