//! Platform-independent shell logic that can be tested without Windows:
//! motion, geometry, the surface's distance field, launcher search, the
//! calculator and synced lyrics.
//!
//! Modules are grouped by domain (`motion`, `geometry`, `search`, `content`)
//! and re-exported at the crate root so call sites keep working.

pub mod content;
pub mod geometry;
pub mod motion;
pub mod search;

pub use content::{calendar, lyrics};
pub use geometry::{crop, geom, sdf};
pub use motion::{anim, spring};
pub use search::{calc, fuzzy};
