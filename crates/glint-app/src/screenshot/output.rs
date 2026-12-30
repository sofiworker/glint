//! Flatten markup once at native resolution before any image leaves the selection.

use super::{Decision, Output, Overlay, compose};
use cpui::Color;
use cpui_render::Renderer;
use glint_core::image::{Annotation, DesktopRect};
use glint_media::PixelFrame;
use glint_ui::screenshot::AnnotationView;
use std::io;

pub(super) fn finish(
    overlays: &[Overlay],
    marks: &[Annotation],
    decision: Decision,
    copy: impl FnOnce(&PixelFrame) -> io::Result<()>,
) -> io::Result<Output> {
    let area = match &decision {
        Decision::Cancel | Decision::Record(..) => return Err(io::ErrorKind::Interrupted.into()),
        Decision::Edit(area) | Decision::Copy(area) | Decision::Save(area, _) => *area,
    };
    let mut image = compose(overlays, area)?;
    if !marks.is_empty() {
        flatten(&mut image, area, marks)?;
    }
    match decision {
        Decision::Copy(_) => {
            copy(&image)?;
            Ok(Output::Published)
        }
        Decision::Save(_, path) => {
            glint_platform::save_png_copy(&path, &image)?;
            Ok(Output::Published)
        }
        Decision::Edit(_) => Ok(Output::Selected(image)),
        Decision::Cancel | Decision::Record(..) => Err(io::ErrorKind::Interrupted.into()),
    }
}

fn flatten(image: &mut PixelFrame, area: DesktopRect, marks: &[Annotation]) -> io::Result<()> {
    if image.size() != area.size() || !image.is_known_opaque() || image.rgba8().is_none() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let size = area.size();
    let (w, h) = (size.width.get(), size.height.get());
    // Reuse one 2 MiB surface. Each tile reads only its own source pixels, then
    // copies the composited RGB back to that tile in the owned output frame.
    let (tile_w, tile_h) = (w.min(2048), h.min(256));
    let mut renderer = Renderer::offscreen(tile_w as f32, tile_h as f32, 1., Color::hex(0))
        .map_err(|_| io::Error::other("could not create screenshot compositor"))?;
    let (ox, oy) = area.origin();
    let pixels = image.pixels_mut();
    for top in (0..h).step_by(tile_h as usize) {
        for left in (0..w).step_by(tile_w as usize) {
            let x = ox
                .checked_add_unsigned(left)
                .ok_or(io::ErrorKind::InvalidData)?;
            let y = oy
                .checked_add_unsigned(top)
                .ok_or(io::ErrorKind::InvalidData)?;
            let drawn = renderer.draw(|frame| {
                let clip = frame.bounds();
                frame.pixels((-(left as f32), -(top as f32)), w, h, pixels, clip);
                AnnotationView::tile((x, y), clip).paint(frame, marks);
            });
            let tile = renderer
                .snapshot()
                .filter(|t| drawn && (t.width, t.height) == (tile_w, tile_h))
                .ok_or_else(|| io::Error::other("screenshot tile was not drawn"))?;
            let width = (w - left).min(tile_w) as usize;
            for row in 0..(h - top).min(tile_h) {
                let start = ((top + row) as usize * w as usize + left as usize) * 4;
                let index = (row * tile_w) as usize;
                let target = &mut pixels[start..start + width * 4];
                let source = &tile.pixels[index..index + width];
                for (rgba, argb) in target.as_chunks_mut::<4>().0.iter_mut().zip(source) {
                    let [_, r, g, b] = argb.to_be_bytes();
                    rgba.copy_from_slice(&[r, g, b, 255]);
                }
            }
        }
    }
    image.refresh_opacity();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screenshot::OverlayPlacement;

    fn without_clipboard(
        overlays: &[Overlay],
        marks: &[Annotation],
        decision: Decision,
    ) -> io::Result<Output> {
        finish(overlays, marks, decision, |_| {
            panic!("unexpected clipboard write")
        })
    }

    fn copy_bytes(overlays: &[Overlay], marks: &[Annotation], area: DesktopRect) -> Vec<u8> {
        let mut png = Vec::new();
        let result = finish(overlays, marks, Decision::Copy(area), |image| {
            glint_media::encode_png(&mut png, image)
        });
        assert!(matches!(result, Ok(Output::Published)));
        png
    }

    fn fixture(area: DesktopRect, channel: u8) -> Overlay {
        let size = area.size();
        let (w, h) = (size.width.get(), size.height.get());
        let pixels = (0..h)
            .flat_map(|y| (0..w).flat_map(move |x| [x as u8, y as u8, channel, 255]))
            .collect();
        let mut image = PixelFrame::from_pixels(size, pixels).unwrap();
        image.refresh_opacity();
        Overlay {
            placement: OverlayPlacement {
                window: cpui::Window::named(1),
                tag: 1,
                desktop: area,
                logical_origin: (0., 0.),
                logical_size: (w as f32, h as f32),
                scale: 1.,
            },
            image,
        }
    }

    #[test]
    fn opaque_mask_crosses_both_tile_seams_and_preserves_every_other_pixel() {
        let area = DesktopRect::new(-2048, -256, 2080, 280).unwrap();
        let mask = Annotation::Mosaic(DesktopRect::new(-17, -13, 49, 37).unwrap());
        let render = |channel| {
            let source = fixture(area, channel);
            let Output::Selected(image) =
                without_clipboard(&[source], std::slice::from_ref(&mask), Decision::Edit(area))
                    .unwrap()
            else {
                panic!("expected editable pixels")
            };
            assert!(image.is_known_opaque());
            image
        };
        let (first, second) = (render(0), render(255));
        for (index, (a, b)) in first
            .pixels()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(second.pixels().as_chunks::<4>().0)
            .enumerate()
        {
            let (x, y) = (index % 2080, index / 2080);
            if x >= 2031 && y >= 243 {
                assert_eq!(a, b, "source color leaked at ({x}, {y})");
                assert_eq!(a[3], 255);
            } else {
                assert_eq!(*a, [x as u8, y as u8, 0, 255]);
                assert_eq!(*b, [x as u8, y as u8, 255, 255]);
            }
        }
    }

    #[test]
    fn masking_text_replaces_the_glyphs_and_does_not_embed_the_text_in_png() {
        let area = DesktopRect::new(-64, 0, 256, 64).unwrap();
        let capture = |channel, label: &str| {
            let marks = [
                Annotation::Label((-55, 6), label.into(), 0x80ff80),
                Annotation::Mosaic(area),
            ];
            copy_bytes(&[fixture(area, channel)], &marks, area)
        };
        assert_eq!(capture(0, "private label"), capture(255, "other text"));
    }

    #[test]
    fn failed_publication_keeps_the_same_opaque_selection_for_retry() {
        let area = DesktopRect::new(-32, 0, 64, 32).unwrap();
        let source = [fixture(area, 97)];
        let mask = [Annotation::Mosaic(area)];
        let failed = finish(&source, &mask, Decision::Copy(area), |image| {
            assert_eq!(image.pixels()[..4], [64, 74, 90, 255]);
            Err(io::ErrorKind::ResourceBusy.into())
        });
        assert!(matches!(failed, Err(e) if e.kind() == io::ErrorKind::ResourceBusy));
        assert_eq!(source[0].image.pixels()[..4], [0, 0, 97, 255]);
        let retry = copy_bytes(&source, &mask, area);
        let (_, _, pixels) = cpui_render::png::decode(&retry, PixelFrame::MAX_PIXELS).unwrap();
        assert_eq!(pixels[..4], [64, 74, 90, 255]);
    }

    #[test]
    fn outputs_share_flattened_pixels_without_changing_the_frozen_source() {
        let desktop = DesktopRect::new(-30, -20, 240, 140).unwrap();
        let area = DesktopRect::new(-20, -10, 200, 100).unwrap();
        let sources = [fixture(desktop, 7)];
        let marks = [
            Annotation::Rectangle(DesktopRect::new(-10, 0, 20, 20).unwrap(), 0xff0000),
            Annotation::Arrow((30, 10), (70, 10), 0x00ff00),
            Annotation::Pen([(90, 20), (120, 20), (130, 30)].into(), 0x0000ff),
            Annotation::Label((0, 40), "Glint".into(), 0xffffff),
            Annotation::Mosaic(DesktopRect::new(150, 40, 16, 16).unwrap()),
        ];
        let Output::Selected(image) =
            without_clipboard(&sources, &marks, Decision::Edit(area)).unwrap()
        else {
            panic!("expected editable pixels")
        };
        let pixels = image.pixels().as_chunks::<4>().0;
        let at = |x, y| pixels[y * 200_usize + x];
        assert_eq!(at(0, 0), [10, 10, 7, 255]);
        assert_eq!(at(10, 20), [255, 0, 0, 255]);
        assert_eq!(at(60, 20), [0, 255, 0, 255]);
        assert_eq!(at(120, 30), [0, 0, 255, 255]);
        assert!((50..80).any(|y| (20..110).any(|x| at(x, y)[2] > 100)));
        assert_eq!(at(170, 50), [64, 74, 90, 255]);
        assert_eq!(at(186, 66), [196, 76, 7, 255]);
        let copy = copy_bytes(&sources, &marks, area);
        let (w, h, rgba) = cpui_render::png::decode(&copy, PixelFrame::MAX_PIXELS).unwrap();
        assert_eq!((w, h), (200, 100));
        assert_eq!(rgba, image.pixels());
        assert_eq!(
            sources[0].image.pixels(),
            fixture(desktop, 7).image.pixels()
        );
        #[cfg(windows)]
        {
            let path =
                std::env::temp_dir().join(format!("glint-markup-{}.png", std::process::id()));
            let save = Decision::Save(area, path.clone());
            assert!(matches!(
                without_clipboard(&sources, &marks, save.clone()),
                Ok(Output::Published)
            ));
            let conflict = without_clipboard(&sources, &[], save);
            let saved = std::fs::read(&path).unwrap();
            std::fs::remove_file(path).unwrap();
            assert!(matches!(conflict, Err(e) if e.kind() == io::ErrorKind::AlreadyExists));
            assert_eq!(saved, copy);
            let mut chunks = &saved[8..];
            while !chunks.is_empty() {
                let length = u32::from_be_bytes(chunks[..4].try_into().unwrap()) as usize;
                assert!(matches!(
                    &chunks[4..8],
                    b"IHDR" | b"sRGB" | b"IDAT" | b"IEND"
                ));
                chunks = &chunks[12 + length..];
            }
        }
    }
}
