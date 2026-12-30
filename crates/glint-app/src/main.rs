#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

mod desktop;
mod loader;
#[cfg(all(windows, feature = "sdl3"))]
mod playback;
mod recording;
mod screenshot;
mod surface;
mod task;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    desktop::run()
}
