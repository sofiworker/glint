//! Enumerate siblings only on a navigation request. Never follow directory or file links.
use std::{
    cmp::Ordering,
    ffi::{OsStr, OsString},
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::SystemTime,
};

/// Compare digit runs without parsing integers, so "2" sorts before "10" at any length.
fn by_name(a: &OsStr, b: &OsStr) -> Ordering {
    let (mut left, mut right) = (a.as_encoded_bytes(), b.as_encoded_bytes());
    while let (Some(&x), Some(&y)) = (left.first(), right.first()) {
        let order = if x.is_ascii_digit() && y.is_ascii_digit() {
            let (l, r) = (digits(&mut left), digits(&mut right));
            l.len().cmp(&r.len()).then_with(|| l.cmp(r))
        } else {
            left = &left[1..];
            right = &right[1..];
            x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase())
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    left.len().cmp(&right.len()).then_with(|| a.cmp(b))
}

fn digits<'a>(input: &mut &'a [u8]) -> &'a [u8] {
    let count = input.iter().take_while(|x| x.is_ascii_digit()).count();
    let (number, rest) = input.split_at(count);
    *input = rest;
    let zeros = number.iter().take_while(|&&x| x == b'0').count();
    &number[zeros..]
}

#[derive(Default, Clone)]
pub(super) struct Cache(Arc<Mutex<Option<Arc<Index>>>>);

pub(super) struct Index {
    dir: PathBuf,
    modified: Option<SystemTime>,
    files: Vec<OsString>,
}

impl Cache {
    pub(super) fn get(
        &self,
        current: &Path,
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<Arc<Index>> {
        let dir = current.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let dir = if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        };
        let modified = dir.metadata()?.modified().ok();
        let cached = self.0.lock().expect("only Arc swaps under lock").clone();
        if let Some(index) = cached
            && index.dir == dir
            && modified.is_some()
            && index.modified == modified
        {
            return Ok(index);
        }

        let mut files = Vec::new();
        let mut budget = 16usize * 1024 * 1024;
        for entry in fs::read_dir(dir)? {
            if cancelled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let entry = entry?;
            let name = entry.file_name();
            if Path::new(&name).extension().is_some_and(|ext| {
                ["png", "jpg", "jpeg", "bmp"]
                    .iter()
                    .any(|s| ext.eq_ignore_ascii_case(OsStr::new(s)))
            }) && entry.file_type()?.is_file()
            {
                budget = budget
                    .checked_sub(name.len() + size_of::<OsString>())
                    .ok_or(io::ErrorKind::OutOfMemory)?;
                files.push(name);
            }
        }
        files.sort_unstable_by(|a, b| by_name(a, b));
        let index = Arc::new(Index {
            dir: dir.to_owned(),
            modified,
            files,
        });
        let old = self
            .0
            .lock()
            .expect("only Arc swaps under lock")
            .replace(Arc::clone(&index));
        drop(old);
        Ok(index)
    }
}

impl Index {
    pub(super) fn len(&self) -> usize {
        self.files.len()
    }
    /// If the displayed file was deleted, step from its former insertion point.
    pub(super) fn candidates(
        &self,
        current: &Path,
        steps: i32,
    ) -> impl Iterator<Item = PathBuf> + '_ {
        let name = current.file_name().unwrap_or_default();
        let n = self.files.len();
        let base = match self.files.binary_search_by(|f| by_name(f, name)) {
            Ok(i) => i as i64,
            Err(i) => {
                // A Windows launch argument can have different casing from the directory entry.
                if let Some(i) = self.files.iter().position(|f| f.eq_ignore_ascii_case(name)) {
                    i as i64
                } else {
                    i as i64 - i64::from(steps > 0)
                }
            }
        };
        (0..n).map(move |attempt| {
            let offset = i64::from(steps) + i64::from(steps.signum()) * attempt as i64;
            let i = (base + offset).rem_euclid(n as i64);
            self.dir.join(&self.files[i as usize])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn neighbor(
        path: &Path,
        step: i32,
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<Option<PathBuf>> {
        let index = Cache::default().get(path, cancelled)?;
        Ok(index.candidates(path, step).next().filter(|p| p != path))
    }

    #[test]
    fn numeric_order_wraps_and_ignores_other_files_and_directories() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("glint-folder-{unique}"));
        fs::create_dir(&dir).unwrap();
        let two = dir.join("图2.PNG");
        let ten = dir.join("图10.jpg");
        let last = dir.join("图20.BMP");
        let text = dir.join("图3.txt");
        let nested = dir.join("图4.png");
        fs::create_dir(&nested).unwrap();
        for file in [&two, &text] {
            fs::write(file, []).unwrap();
        }
        assert_eq!(
            neighbor(&two, 1, &|| true).unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        assert_eq!(neighbor(&two, 1, &|| false).unwrap(), None);
        for file in [&ten, &last] {
            fs::write(file, []).unwrap();
        }
        assert_eq!(neighbor(&two, 1, &|| false).unwrap().as_ref(), Some(&ten));
        assert_eq!(neighbor(&two, -1, &|| false).unwrap().as_ref(), Some(&last));
        assert_eq!(neighbor(&last, 1, &|| false).unwrap().as_ref(), Some(&two));
        let cache = Cache::default();
        let index = cache.get(&two, &|| false).unwrap();
        assert!(Arc::ptr_eq(&index, &cache.get(&ten, &|| false).unwrap()));
        assert_eq!(index.candidates(&two, 5).next().as_ref(), Some(&last));
        assert_eq!(index.candidates(&ten, -2).next().as_ref(), Some(&last));
        assert_eq!(
            index.candidates(&dir.join("图3.jpg"), -1).next().as_ref(),
            Some(&two)
        );
        assert_eq!(
            index.candidates(&dir.join("图3.jpg"), 1).next().as_ref(),
            Some(&ten)
        );
        fs::remove_file(&last).unwrap();
        // Simulate a stale timestamp even on a filesystem with coarse time resolution.
        drop(index);
        let mut slot = cache.0.lock().unwrap();
        Arc::get_mut(slot.as_mut().unwrap()).unwrap().modified = None;
        drop(slot);
        assert_eq!(cache.get(&two, &|| false).unwrap().files.len(), 2);
        for file in [two, ten, text] {
            fs::remove_file(file).unwrap();
        }
        fs::remove_dir(nested).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
