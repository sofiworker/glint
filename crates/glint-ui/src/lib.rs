//! CPUI preferences, image viewer and translation resources.

#![forbid(unsafe_code)]

pub mod i18n;
pub mod motion;
mod panel;
pub mod recording;
pub mod screenshot;
mod viewer;

pub use panel::Panel;
pub use viewer::{ImageFile, ImageRequest, ImageResult, PlaybackAction, Resize, Viewer};
