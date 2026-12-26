//! The drawer at the top of the screen: who is signed in and for how long,
//! the weather, a large clock, the month, the performance meters and what is
//! playing, all in one view. Clicking the weather card opens the full forecast.
//!
//! ```text
//! ┌─────────────────────────────┬───────────┬─────────┐
//! │ user · uptime               │  weather  │         │
//! ├────────┬────────────────────┼───────────┤  media  │
//! │ clock  │    calendar        │  meters   │         │
//! ├──────────────────────────────────────────────────┤
//! │ shelf: files kept at hand                        │
//! └──────────────────────────────────────────────────┘
//! ```

mod cards;
mod media;

use self::cards::{calendar_card, date_card, resources_card, user_card};
#[cfg(test)]
use self::cards::{gigabytes, short_windows_name};
use self::media::media_card;

use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};

use kromashell_core::geom::Rect;

use crate::{
    actions::Action,
    icons,
    render::paint::TextStyle,
    state::format_date,
    strings::word,
    ui::{Ctx, Ui},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Dashboard,
    /// The full forecast, opened from the summary or the bar's weather item.
    Weather,
}

impl Page {
    fn index(self) -> usize {
        match self {
            Self::Dashboard => 0,
            Self::Weather => 1,
        }
    }
}

/// Shared dashboard geometry and motion. Values are logical pixels before
/// the dashboard density scale is applied.
mod theme {
    pub const TILE_ALPHA: f32 = 0.42;
    pub const PAGE_SLIDE_SECONDS: f32 = 0.28;
    pub const CALENDAR_SLIDE_SECONDS: f32 = 0.26;
    pub const UPTIME_REFRESH: std::time::Duration = std::time::Duration::from_secs(60);
    pub const PROFILE_AVATAR_HEIGHT: f32 = 52.0;
    pub const CALENDAR_WEEKDAY_WIDTH: f32 = 0.72;
    pub const CALENDAR_MUTED_ALPHA: f32 = 0.46;
    pub const CALENDAR_MONTH_HEADER_EM: f32 = 2.0;
    pub const CALENDAR_BUTTON_EM: f32 = 0.9;
    pub const CALENDAR_WEEKDAY_ROW_EM: f32 = 0.8;
    pub const CALENDAR_ROWS: f32 = 6.0;
    pub const TODAY_MARKER_DIAMETER: f32 = 0.92;
    // Caelestia's DefaultSpatial animation token is 500 ms with the
    // expressiveDefaultSpatial cubic-bezier (0.38, 1.21, 0.22, 1).
    pub const PERFORMANCE_TWEEN_SECONDS: f32 = 0.5;
    pub const PERFORMANCE_MEMORY_WARNING: f32 = 0.85;
    pub const PERFORMANCE_STORAGE_WARNING: f32 = 0.9;
}

#[derive(Default)]
pub struct DashState {
    /// Months away from the current one the calendar shows.
    pub month_offset: i32,
    /// The view shown in the dashboard.
    pub page: Page,
    previous_page: Option<Page>,
    page_changed: Option<Instant>,
    calendar_offset_seen: std::cell::Cell<i32>,
    calendar_changed: std::cell::Cell<Option<Instant>>,
    calendar_direction: std::cell::Cell<f32>,
    performance_tween: std::cell::Cell<PerformanceTween>,
}

#[derive(Clone, Copy, Debug, Default)]
struct PerformanceTween {
    from: [Option<f32>; 3],
    target: [Option<f32>; 3],
    started: Option<Instant>,
}

impl PerformanceTween {
    fn values(self, now: Instant) -> [Option<f32>; 3] {
        let Some(started) = self.started else {
            return self.target;
        };
        let progress = (now.saturating_duration_since(started).as_secs_f32()
            / theme::PERFORMANCE_TWEEN_SECONDS)
            .clamp(0.0, 1.0);
        let eased = expressive_default_spatial(progress);
        std::array::from_fn(|i| match (self.from[i], self.target[i]) {
            (Some(from), Some(target)) => Some(from + (target - from) * eased),
            (None, Some(target)) => Some(target * eased),
            (Some(from), None) => Some(from * (1.0 - eased)),
            (None, None) => None,
        })
    }

    fn animating(self, now: Instant) -> bool {
        self.started.is_some_and(|started| {
            now.saturating_duration_since(started)
                < Duration::from_secs_f32(theme::PERFORMANCE_TWEEN_SECONDS)
        })
    }
}

fn expressive_default_spatial(progress: f32) -> f32 {
    fn cubic(t: f32, p1: f32, p2: f32) -> f32 {
        let inverse = 1.0 - t;
        3.0 * inverse * inverse * t * p1 + 3.0 * inverse * t * t * p2 + t * t * t
    }

    // Invert the curve's x component before evaluating y, as CSS/QML's
    // cubic-bezier timing function does.
    let mut low = 0.0;
    let mut high = 1.0;
    for _ in 0..16 {
        let middle = (low + high) * 0.5;
        if cubic(middle, 0.38, 0.22) < progress {
            low = middle;
        } else {
            high = middle;
        }
    }
    cubic((low + high) * 0.5, 1.21, 1.0)
}

impl DashState {
    pub fn select(&mut self, page: Page, now: Instant) {
        if page == self.page {
            return;
        }
        self.previous_page = Some(self.page);
        self.page = page;
        self.page_changed = Some(now);
    }

    pub fn animating(&self, now: Instant) -> bool {
        let page = self.page_changed.is_some_and(|changed| {
            now.saturating_duration_since(changed)
                < std::time::Duration::from_secs_f32(theme::PAGE_SLIDE_SECONDS)
        });
        let (progress, _) = self.calendar_transition(now);
        let performance = self.performance_tween.get().animating(now);
        page || progress < 1.0 || performance
    }

    fn performance_values(&self, target: [Option<f32>; 3], now: Instant) -> [Option<f32>; 3] {
        let mut tween = self.performance_tween.get();
        if tween.target != target {
            let current = tween.values(now);
            tween = PerformanceTween {
                from: current,
                target,
                started: Some(now),
            };
            self.performance_tween.set(tween);
        }
        tween.values(now)
    }

    fn transition(&self, now: Instant) -> (f32, f32) {
        let Some(changed) = self.page_changed else {
            return (1.0, 0.0);
        };
        let elapsed = now.saturating_duration_since(changed).as_secs_f32();
        let progress = (elapsed / theme::PAGE_SLIDE_SECONDS).clamp(0.0, 1.0);
        // Material's emphasized deceleration, approximated with a smooth
        // cubic curve for this renderer's frame-by-frame animation model.
        let eased = 1.0 - (1.0 - progress).powi(3);
        let from = self.previous_page.unwrap_or(self.page).index() as i32;
        let direction = (self.page.index() as i32 - from).signum() as f32;
        (eased, direction)
    }

    fn calendar_transition(&self, now: Instant) -> (f32, f32) {
        let previous = self.calendar_offset_seen.get();
        if previous != self.month_offset {
            self.calendar_offset_seen.set(self.month_offset);
            self.calendar_direction
                .set((self.month_offset - previous).signum() as f32);
            self.calendar_changed.set(Some(now));
        }
        let Some(changed) = self.calendar_changed.get() else {
            return (1.0, 0.0);
        };
        let progress = (now.saturating_duration_since(changed).as_secs_f32()
            / theme::CALENDAR_SLIDE_SECONDS)
            .clamp(0.0, 1.0);
        (
            1.0 - (1.0 - progress).powi(3),
            self.calendar_direction.get(),
        )
    }
}

struct Layout {
    user_h: f32,
    row_h: f32,
    date_w: f32,
    calendar_w: f32,
    resources_w: f32,
    media_w: f32,
    shelf_h: f32,
}

fn layout(ui: &Ctx) -> Layout {
    let t = ui.t;
    // Compact: the calendar's cell sets the panel's height and much of its
    // width.
    let cell = t.font.normal * 1.85;
    // Base the compact clock column on the widest abbreviated weekday in
    // the user's locale, so even long native abbreviations fit cleanly.
    static WEEKDAY_ABBREVIATION_CHARS: OnceLock<usize> = OnceLock::new();
    let weekday_chars = *WEEKDAY_ABBREVIATION_CHARS.get_or_init(|| {
        (0..7)
            .map(|day| format_date(2023, 1, day + 1, "ddd").chars().count())
            .max()
            .unwrap_or(2)
    }) as f32;
    let date_w = t
        .dash_date_width
        .max(weekday_chars * t.font.normal * theme::CALENDAR_WEEKDAY_WIDTH + t.padding.large * 2.0);
    // The cover style wants room: the song takes more width.
    let front = ui.config.dashboard.media_style != "classic";
    let media = if front {
        t.dash_media_width * 1.1
    } else {
        t.dash_media_width
    };
    Layout {
        user_h: theme::PROFILE_AVATAR_HEIGHT + t.padding.large * 2.0,
        row_h: cell * 7.0 + t.font.large * 2.0 + t.padding.large * 2.0,
        date_w,
        calendar_w: cell * 7.0 + t.padding.large * 2.0,
        resources_w: t.font.normal * 10.5 + t.padding.large * 2.0,
        media_w: media,
        shelf_h: t.font.normal * 4.0,
    }
}

/// The drawer's natural size.
pub fn size(ui: &Ctx) -> (f32, f32) {
    let t = ui.t;
    let l = layout(ui);
    let gap = t.spacing.medium;
    let left = l.date_w + l.calendar_w + l.resources_w + gap * 2.0;
    let w = left + gap + l.media_w + t.padding.large * 2.0;
    let h = l.user_h + gap + l.row_h + gap + l.shelf_h + t.padding.large * 2.0;
    (w, h)
}

/// Kept for the drawer's placement: the dashboard and the forecast share one
/// size, so there is no jump when the weather card opens its full page.
pub fn animated_size(ui: &Ctx, _dash: &DashState, _now: Instant) -> (f32, f32) {
    size(ui)
}

pub fn draw(ui: &mut Ui, rect: Rect, dash: &DashState) {
    let t = *ui.t;
    let area = rect.inset(t.padding.large);
    let (progress, direction) = dash.transition(ui.now);
    let before = ui.p.opacity;
    ui.p.opacity *= progress;
    let body = Rect::new(
        area.x + direction * (1.0 - progress) * t.spacing.large_increased,
        area.y,
        area.w,
        area.h,
    );
    match dash.page {
        Page::Weather => weather_page(ui, body),
        Page::Dashboard => dashboard_page(ui, body, dash),
    }
    ui.p.opacity = before;
}

/// The full weather forecast: a back button and a refresh button over it.
fn weather_page(ui: &mut Ui, area: Rect) {
    let t = *ui.t;
    let pal = *ui.pal;
    let gap = t.spacing.medium;
    let head = t.font.normal * 2.6;
    ui.icon_button(
        Rect::new(area.x, area.y, head, head),
        icons::CHEVRON_LEFT,
        t.icon.medium,
        0.0,
        Some(pal.surface_container_high),
        pal.on_surface_variant,
        Action::DashboardPage(Page::Dashboard),
    );
    ui.icon_button(
        Rect::new(area.right() - head, area.y, head, head),
        icons::CACHED,
        t.icon.medium,
        0.0,
        Some(pal.surface_container_high),
        pal.on_surface_variant,
        Action::RefreshWeather,
    );
    ui.p.text(
        word("tab_weather"),
        Rect::new(
            area.x + head + gap,
            area.y,
            area.w - head * 2.0 - gap * 2.0,
            head,
        ),
        TextStyle::new(t.font.large).weight(600.0),
        pal.on_surface,
    );
    let body = Rect::new(area.x, area.y + head + gap, area.w, area.h - head - gap);
    crate::modules::weather::page(ui, body);
}

fn dashboard_page(ui: &mut Ui, area: Rect, dash: &DashState) {
    let t = *ui.t;
    let l = layout(&ui.ctx());
    let gap = t.spacing.medium;
    let shelf = Rect::new(area.x, area.bottom() - l.shelf_h, area.w, l.shelf_h);
    crate::modules::shelf::draw(ui, shelf);
    let area = Rect::new(area.x, area.y, area.w, area.h - l.shelf_h - gap);
    let media_x = area.right() - l.media_w;
    let main_w = media_x - gap - area.x;
    // The weather summary gets a little room for its icon badge and its
    // temperature; the profile card keeps the rest of the top row.
    let weather_w = (main_w * 0.32).max(l.date_w * 1.2).min(main_w * 0.40);
    let weather = Rect::new(area.x, area.y, weather_w, l.user_h);
    let user_x = weather.right() + gap;
    let user = Rect::new(user_x, area.y, (media_x - gap - user_x).max(1.0), l.user_h);
    let row_y = area.y + l.user_h + gap;
    let row_h = area.bottom() - row_y;
    let date = Rect::new(area.x, row_y, l.date_w, row_h);
    let calendar_x = date.right() + gap;
    let calendar = Rect::new(calendar_x, row_y, l.calendar_w, row_h);
    let resources_x = calendar.right() + gap;
    let resources = Rect::new(resources_x, row_y, media_x - gap - resources_x, row_h);
    let media = Rect::new(media_x, area.y, l.media_w, area.h);
    crate::modules::weather::summary(ui, weather);
    user_card(ui, user);
    date_card(ui, date);
    calendar_card(ui, calendar, dash);
    resources_card(ui, resources, dash);
    media_card(ui, media);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_name_drops_the_edition() {
        assert_eq!(
            short_windows_name("Windows 11 CoreSingleLanguage"),
            "Windows 11"
        );
        assert_eq!(short_windows_name("Windows 11 Pro"), "Windows 11");
        assert_eq!(short_windows_name("Windows Server"), "Windows Server");
    }

    #[test]
    fn gigabytes_stay_short() {
        assert_eq!(gigabytes(8_700_000_000), "8.1 GB");
        assert_eq!(gigabytes(374_500_000_000), "349 GB");
    }

    #[test]
    fn calendar_month_changes_slide_and_finish() {
        let now = Instant::now();
        let dash = DashState {
            month_offset: 1,
            ..DashState::default()
        };

        assert!(dash.animating(now));
        let (progress, direction) = dash.calendar_transition(now);
        assert_eq!(direction, 1.0);
        assert!(progress < 1.0);

        let later = now + Duration::from_millis(300);
        let (progress, _) = dash.calendar_transition(later);
        assert_eq!(progress, 1.0);
        assert!(!dash.animating(later));
    }
}
