//! Built-in media codecs, validated frames and lossless image operations.

#![forbid(unsafe_code)]

mod color;
mod decode;
mod display;
mod encode;
mod frame;
pub mod video;

pub use decode::{decode_progressive, decode_with_format};
pub use encode::encode_png;
pub use frame::{ColorStatus, FrameView, PixelFrame, PixelLayout};

/// File picker and folder navigation hints. File content determines the codec.
pub const EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "bmp", "gif", "webp", "tif", "tiff", "ico", "qoi",
];
