use kromashell_core::geom::Rect;

use crate::{
    actions::Action, icons, modules::categories, render::paint::TextStyle, strings::text, ui::Ui,
};

use super::{
    Item, Kind, LauncherState,
    view::{Metrics, item_icon},
};

fn app_source_label(id: &str) -> &'static str {
    let clean = id.strip_prefix("shell:AppsFolder\\").unwrap_or(id);
    if clean.starts_with("http://") || clean.starts_with("https://") {
        "Web app"
    } else if clean.contains('!') {
        "Microsoft Store / UWP"
    } else if clean.to_ascii_lowercase().ends_with(".exe") {
        "Desktop executable"
    } else {
        "Start Menu app"
    }
}

pub(super) fn app_info_panel(
    ui: &mut Ui,
    panel: Rect,
    m: &Metrics,
    launcher: &LauncherState,
    item: &Item,
) {
    let t = *ui.t;
    let pal = *ui.pal;
    ui.p.rect(
        panel,
        t.rounding.medium,
        pal.surface_container_highest.fade(0.45),
    );
    let pad = 16.0 * m.d;
    let inner = panel.inset(pad);

    let icon_side = 52.0 * m.d;
    let icon_box = Rect::new(inner.x, inner.y, icon_side, icon_side);
    ui.p.rect(
        icon_box,
        t.rounding.medium,
        pal.surface_container_highest.fade(0.75),
    );
    item_icon(ui, item, icon_box.inset(8.0 * m.d));

    let Kind::App(id) = &item.kind else {
        return;
    };
    let title_x = icon_box.right() + 14.0 * m.d;
    let title_w = (inner.right() - title_x).max(40.0);
    ui.p.text(
        &item.title,
        Rect::new(title_x, inner.y, title_w, 34.0 * m.d),
        TextStyle::new(t.font.normal).weight(600.0).wrap(),
        pal.on_surface,
    );

    let category = categories::classify(&item.title, id);
    let cat_y = inner.y + 34.0 * m.d;
    ui.p.icon(
        category.glyph(),
        title_x + 8.0 * m.d,
        cat_y + 9.0 * m.d,
        15.0 * m.d,
        1.0,
        pal.primary,
    );
    ui.p.text(
        category.label(),
        Rect::new(
            title_x + 20.0 * m.d,
            cat_y,
            title_w - 20.0 * m.d,
            18.0 * m.d,
        ),
        TextStyle::new(t.font.small).weight(600.0),
        pal.primary,
    );

    let sep_y = icon_box.bottom() + 14.0 * m.d;
    ui.p.rect(
        Rect::new(inner.x, sep_y, inner.w, 1.0),
        0.5,
        pal.on_surface.with_alpha(0.08),
    );

    let mut y = sep_y + 12.0 * m.d;
    let row_h = 22.0 * m.d;
    let launches = launcher.usage.get(id).copied().unwrap_or(0);
    let pinned = launcher.taskbar.iter().any(|p| p == id)
        || ui
            .config
            .bar
            .pins
            .as_ref()
            .is_some_and(|pins| pins.iter().any(|p| p == id));

    y = info_kv(
        ui,
        Rect::new(inner.x, y, inner.w, row_h),
        m,
        "Type",
        app_source_label(id),
    );
    y = info_kv(
        ui,
        Rect::new(inner.x, y, inner.w, row_h),
        m,
        "Launches",
        &launches.to_string(),
    );
    y = info_kv(
        ui,
        Rect::new(inner.x, y, inner.w, row_h),
        m,
        "Pinned",
        if pinned { "Yes" } else { "No" },
    );

    let clean_id = id.strip_prefix("shell:AppsFolder\\").unwrap_or(id);
    y += 6.0 * m.d;
    ui.p.text(
        "App ID / Path",
        Rect::new(inner.x, y, inner.w, 16.0 * m.d),
        TextStyle::new(t.font.small).weight(600.0),
        pal.on_surface_variant,
    );
    y += 18.0 * m.d;
    let btn_h = 34.0 * m.d;
    let buttons_top = inner.bottom() - (btn_h * 2.0 + 8.0 * m.d);
    let path_h = (buttons_top - y - 10.0 * m.d).max(20.0 * m.d);
    ui.p.text(
        clean_id,
        Rect::new(inner.x, y, inner.w, path_h),
        TextStyle::new(t.font.small * 0.92).mono().wrap(),
        pal.on_surface_variant.with_alpha(0.85),
    );

    let open_rect = Rect::new(inner.x, buttons_top, inner.w, btn_h);
    ui.p.rect(open_rect, t.rounding.small, pal.primary.with_alpha(0.18));
    ui.button(
        open_rect,
        t.rounding.small,
        pal.primary,
        Action::Launch(id.clone()),
    );
    ui.p.icon(
        icons::PLAY_ARROW,
        open_rect.x + 16.0 * m.d,
        open_rect.center().1,
        18.0 * m.d,
        1.0,
        pal.primary,
    );
    ui.p.text(
        "Open",
        Rect::new(
            open_rect.x + 34.0 * m.d,
            open_rect.y,
            open_rect.w - 42.0 * m.d,
            btn_h,
        ),
        TextStyle::new(t.font.smaller).weight(600.0),
        pal.primary,
    );

    let admin_rect = Rect::new(inner.x, open_rect.bottom() + 8.0 * m.d, inner.w, btn_h);
    ui.p.rect(
        admin_rect,
        t.rounding.small,
        pal.on_surface.with_alpha(0.07),
    );
    ui.button(
        admin_rect,
        t.rounding.small,
        pal.on_surface,
        Action::LaunchAsAdmin(id.clone()),
    );
    ui.p.icon(
        icons::LOCK,
        admin_rect.x + 16.0 * m.d,
        admin_rect.center().1,
        16.0 * m.d,
        1.0,
        pal.on_surface,
    );
    ui.p.text(
        text().run_as_admin,
        Rect::new(
            admin_rect.x + 34.0 * m.d,
            admin_rect.y,
            admin_rect.w - 42.0 * m.d,
            btn_h,
        ),
        TextStyle::new(t.font.smaller),
        pal.on_surface,
    );
}

fn info_kv(ui: &mut Ui, row: Rect, m: &Metrics, label: &str, value: &str) -> f32 {
    let t = *ui.t;
    let pal = *ui.pal;
    let label_w = 90.0 * m.d;
    ui.p.text(
        label,
        Rect::new(row.x, row.y, label_w, row.h),
        TextStyle::new(t.font.small),
        pal.on_surface_variant,
    );
    ui.p.text(
        value,
        Rect::new(row.x + label_w, row.y, (row.w - label_w).max(20.0), row.h),
        TextStyle::new(t.font.small).weight(600.0),
        pal.on_surface,
    );
    row.bottom()
}
