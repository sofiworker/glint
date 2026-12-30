//! Normalize supported RGB ICC profiles once, before editing, without copying metadata.

use crate::{ColorStatus, PixelFrame};
use image::ColorType;
use moxcms::{ColorProfile, DataColorSpace, Layout};
use std::io;

impl PixelFrame {
    pub(crate) fn apply_profile(
        &mut self,
        bytes: &[u8],
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        self.status = ColorStatus::UnsupportedProfile;
        let layout = match self.color {
            ColorType::Rgb8 | ColorType::Rgb16 => Layout::Rgb,
            ColorType::Rgba8 | ColorType::Rgba16 => Layout::Rgba,
            _ => return Ok(()),
        };
        // Avoid applying a CMYK profile to data already converted to RGB by the decoder.
        if bytes.len() > 4 * 1024 * 1024 {
            return Ok(());
        }
        let Ok(profile) = ColorProfile::new_from_slice(bytes) else {
            return Ok(());
        };
        if profile.color_space != DataColorSpace::Rgb {
            return Ok(());
        }
        let destination = ColorProfile::new_srgb();
        let channels = usize::from(self.color.channel_count());
        let block = channels * 4096;
        // Reject unsupported transforms before modifying any pixels. An execution
        // failure after that point must fail the entire frame to avoid mixed spaces.
        if matches!(self.color, ColorType::Rgb16 | ColorType::Rgba16) {
            let Ok(transform) =
                profile.create_transform_16bit(layout, &destination, layout, Default::default())
            else {
                return Ok(());
            };
            let mut input = vec![0u16; block];
            let mut output = vec![0u16; block];
            for chunk in self.pixels_mut().chunks_mut(block * 2) {
                if cancelled() {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                let samples = chunk.as_chunks_mut::<2>().0;
                for (to, from) in input.iter_mut().zip(samples.iter()) {
                    *to = u16::from_ne_bytes(*from);
                }
                let len = samples.len();
                transform
                    .transform(&input[..len], &mut output[..len])
                    .map_err(io::Error::other)?;
                for (to, from) in samples.iter_mut().zip(&output) {
                    *to = from.to_ne_bytes();
                }
            }
        } else {
            let Ok(transform) =
                profile.create_transform_8bit(layout, &destination, layout, Default::default())
            else {
                return Ok(());
            };
            let mut output = vec![0u8; block];
            for chunk in self.pixels_mut().chunks_mut(block) {
                if cancelled() {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                let output = &mut output[..chunk.len()];
                transform
                    .transform(chunk, output)
                    .map_err(io::Error::other)?;
                chunk.copy_from_slice(output);
            }
        }
        self.status = ColorStatus::ConvertedToSrgb;
        Ok(())
    }
}
