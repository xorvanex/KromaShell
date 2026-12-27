//! Windows services the shell draws: windows and apps, audio, network,
//! power, virtual desktops, session actions and the taskbar it replaces.
//!
//! Modules are grouped by domain (`windowing`, `programs`, `hardware`, `media`,
//! `os`, `desktop`, `integrations`) and re-exported at the crate root so existing
//! call sites keep working while imports migrate gradually.

pub mod desktop;
pub mod hardware;
pub mod integrations;
pub mod media;
pub mod os;
pub mod programs;
pub mod windowing;

pub use desktop::{desktop_items, icon_cache, icons, imagery, subject, wallpaper};
pub use hardware::{
    audio_devices, bluetooth, bluetooth_watch, brightness, keyboard, mixer, power, spectrum, wifi,
};
pub use integrations::{claude_usage, google_fonts, plugins, user_fonts, weather};
pub use media::lyrics;
pub use os::{
    autostart, elevation, log, session, sound, start_menu, status, sysinfo, system, updates, user,
    watch,
};
pub use programs::{apps, launcher, names, shell_link, userassist};
pub use windowing::{appbar, desktops, monitors, pins, taskbar, tracker, tray_apps, workarea};
