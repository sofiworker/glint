//! Run one expensive image operation at a time. New opens supersede pending work.

mod folder;
pub(crate) mod resize;

use crate::task::{Latest, Tasks};
use glint_core::image::{PixelSize, RgbaImage};
use glint_ui::{ImageFile, ImageRequest, ImageResult};
use std::{io, path::PathBuf};
use tokio::sync::oneshot;

type Preview = (PathBuf, PixelSize, RgbaImage);
struct Progress {
    canvas: PixelSize,
    wake: cpui::Waker,
    reply: oneshot::Sender<Preview>,
}

type Loaded = io::Result<ImageResult>;

pub(crate) struct Loader {
    jobs: Latest<(ImageRequest, folder::Cache, Option<Progress>), ImageResult>,
    preview: Option<oneshot::Receiver<Preview>>,
    folder: folder::Cache,
}

pub(crate) fn new() -> Loader {
    Loader {
        jobs: Latest::new(|(job, cache, progress), cancelled| {
            process(job, cache, progress, cancelled)
        }),
        preview: None,
        folder: folder::Cache::default(),
    }
}

impl Loader {
    pub(crate) fn request(
        &mut self,
        tasks: &mut Tasks,
        job: ImageRequest,
        canvas: Option<PixelSize>,
        wake: cpui::Waker,
    ) -> io::Result<()> {
        if matches!(job, ImageRequest::Open(_) | ImageRequest::Paste(_)) {
            self.folder = folder::Cache::default();
        }
        self.preview = None;
        let progress = canvas
            .filter(|_| matches!(job, ImageRequest::Browse(..) | ImageRequest::Open(_)))
            .map(|canvas| {
                let (reply, receiver) = oneshot::channel();
                self.preview = Some(receiver);
                Progress {
                    canvas,
                    reply,
                    wake: wake.clone(),
                }
            });
        self.jobs
            .request(tasks, (job, self.folder.clone(), progress), wake)
    }

    pub(crate) fn cancel(&mut self) {
        self.jobs.cancel();
        self.preview = None;
        self.folder = folder::Cache::default();
    }

    pub(crate) fn take_preview(&mut self) -> Option<Preview> {
        self.preview.as_mut()?.try_recv().ok()
    }

    pub(crate) fn take_result(&mut self) -> Option<Loaded> {
        self.jobs.take_result()
    }
}

fn browse(
    path: PathBuf,
    steps: i32,
    cache: folder::Cache,
    mut progress: Option<Progress>,
    cancelled: &dyn Fn() -> bool,
) -> Loaded {
    if steps == 0 {
        return Ok(ImageResult::Unchanged);
    }
    let index = cache.get(&path, cancelled)?;
    let mut failure = None;
    for next in index.candidates(&path, steps) {
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if next
            .file_name()
            .zip(path.file_name())
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
        {
            if failure.is_some() {
                continue;
            }
            return Ok(if index.len() == 1 {
                ImageResult::NoNeighbor
            } else {
                ImageResult::Unchanged
            });
        }
        // Recheck cached entries in case the file has been removed or replaced by a link.
        match next.symlink_metadata() {
            Ok(metadata) if metadata.is_file() => {}
            Ok(_) => continue,
            Err(error) => {
                failure = Some(error);
                continue;
            }
        }
        match open(next, &mut progress, cancelled) {
            Ok(image) => return Ok(image),
            Err(error) => failure = Some(error),
        }
    }
    failure.map_or(Ok(ImageResult::NoNeighbor), Err)
}

fn open(path: PathBuf, progress: &mut Option<Progress>, cancelled: &dyn Fn() -> bool) -> Loaded {
    if cancelled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let (mut image, format) = glint_platform::decode_progressive(
        &path,
        progress.as_ref().map(|p| p.canvas),
        cancelled,
        &mut |size, pixels| {
            if let Some(p) = progress.take()
                && p.reply.send((path.clone(), size, pixels)).is_ok()
            {
                p.wake.wake();
            }
        },
    )?;
    if cancelled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    image.refresh_opacity();
    // Metadata is optional. A file may have moved since WIC finished reading it.
    let bytes = path.metadata().ok().map(|metadata| metadata.len());
    Ok(ImageResult::Opened(
        Some(ImageFile {
            path,
            format,
            bytes,
        }),
        image,
    ))
}

fn process(
    request: ImageRequest,
    cache: folder::Cache,
    mut progress: Option<Progress>,
    cancelled: &dyn Fn() -> bool,
) -> Loaded {
    match request {
        ImageRequest::Open(path) => open(path, &mut progress, cancelled),
        ImageRequest::Browse(path, steps) => browse(path, steps, cache, progress, cancelled),
        ImageRequest::Rotate(image, turn) => image.rotated(turn).map(ImageResult::Rotated),
        ImageRequest::Crop(image, region) => image.cropped(region).map(ImageResult::Cropped),
        ImageRequest::Flip(image, direction) => image.flipped(direction).map(ImageResult::Flipped),
        ImageRequest::Copy(image) => {
            let size = image.size();
            // Encode borrowed pixels without another full-size Bitmap or RGBA clone.
            let png = cpui_render::png::encode(size.width.get(), size.height.get(), image.pixels());
            cpui::ClipboardImage::from_png(png)
                .map(ImageResult::CopyReady)
                .ok_or_else(|| io::ErrorKind::InvalidData.into())
        }
        ImageRequest::Paste(clip) => {
            let (width, height) = clip.size();
            if u64::from(width) * u64::from(height) > RgbaImage::MAX_PIXELS as u64 {
                return Err(io::ErrorKind::FileTooLarge.into());
            }
            let (w, h, pixels) = cpui_render::png::decode(clip.png(), RgbaImage::MAX_PIXELS)
                .map_err(|_| io::ErrorKind::InvalidData)?;
            let size = PixelSize::new(w, h).ok_or(io::ErrorKind::InvalidData)?;
            let mut image = RgbaImage::from_pixels(size, pixels)?;
            image.refresh_opacity();
            Ok(ImageResult::Opened(None, image))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(job: ImageRequest, cancelled: &dyn Fn() -> bool) -> Loaded {
        super::process(job, folder::Cache::default(), None, cancelled)
    }

    #[cfg(windows)]
    #[test]
    fn navigation_skips_unreadable_files_and_does_not_reload_on_wrap() {
        use std::fs;
        let dir = std::env::temp_dir().join(format!("glint-skip-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let origin = dir.join("1.png");
        let bad = dir.join("2.jpg");
        let good = dir.join("3.png");
        let png = include_bytes!("../assets/window.png");
        fs::write(&origin, png).unwrap();
        fs::write(&bad, b"invalid").unwrap();
        fs::write(&good, png).unwrap();
        let cache = folder::Cache::default();
        let step = |n| browse(origin.clone(), n, cache.clone(), None, &|| false);
        assert!(matches!(step(1), Ok(ImageResult::Opened(Some(file), _)) if file.path == good));
        assert!(matches!(step(3), Ok(ImageResult::Unchanged)));
        assert!(matches!(step(0), Ok(ImageResult::Unchanged)));
        assert!(
            matches!(browse(origin.clone(), 1, cache.clone(), None, &|| true), Err(e) if e.kind() == io::ErrorKind::Interrupted)
        );
        fs::write(&good, b"broken").unwrap();
        assert!(step(1).is_err());
        for path in [origin, bad, good] {
            fs::remove_file(path).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn clipboard_roundtrip_uses_the_flipped_pixels_including_alpha() {
        use glint_core::image::Flip;
        let image = RgbaImage::from_pixels(
            PixelSize::new(2, 1).unwrap(),
            vec![1, 2, 3, 4, 5, 6, 7, 255],
        )
        .unwrap();
        let ImageResult::Flipped(flipped) =
            process(ImageRequest::Flip(image.into(), Flip::Horizontal), &|| {
                false
            })
            .unwrap()
        else {
            panic!()
        };
        let ImageResult::CopyReady(clip) =
            process(ImageRequest::Copy(flipped.into()), &|| false).unwrap()
        else {
            panic!()
        };
        let ImageResult::Opened(None, pasted) =
            process(ImageRequest::Paste(clip), &|| false).unwrap()
        else {
            panic!()
        };
        assert_eq!(pasted.pixels(), &[5, 6, 7, 255, 1, 2, 3, 4]);
    }

    #[test]
    fn clipboard_roundtrip_preserves_the_rotated_pixels_without_using_the_system_clipboard() {
        use glint_core::image::QuarterTurn;
        let image = RgbaImage::from_pixels(
            PixelSize::new(2, 1).unwrap(),
            vec![255, 32, 0, 127, 0, 42, 255, 255],
        )
        .unwrap();
        let rotated = image.rotated(QuarterTurn::Left).unwrap();
        let ImageResult::CopyReady(clip) =
            process(ImageRequest::Copy(rotated.into()), &|| false).unwrap()
        else {
            panic!()
        };
        assert_eq!(clip.size(), (1, 2));
        let ImageResult::Opened(None, pasted) =
            process(ImageRequest::Paste(clip), &|| false).unwrap()
        else {
            panic!()
        };
        assert_eq!(pasted.pixels(), &[0, 42, 255, 255, 255, 32, 0, 127]);
        assert!(!pasted.is_known_opaque());
    }
}
