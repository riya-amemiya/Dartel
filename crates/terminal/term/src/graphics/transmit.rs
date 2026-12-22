use std::env;
use std::ffi::OsStr;
use std::fs::{self, File, Metadata};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dartel_image::{Image, MAX_SIDE};
use dartel_png as png;
use hc_internal::inflate;

use super::place::Prepared;
use super::{Command, MAX_INFLATED, MAX_UPLOAD, QUOTA};
use crate::Term;

const UNREADABLE: &str = "EBADF:Failed to read image file";
const MARK: &[u8] = b"tty-graphics-protocol";

fn sensitive(path: &Path) -> bool {
    ["/proc", "/sys", "/dev"]
        .iter()
        .any(|root| path.starts_with(root))
        && !path.starts_with("/dev/shm")
}

fn temporary(path: &Path) -> bool {
    path.as_os_str()
        .as_bytes()
        .windows(MARK.len())
        .any(|part| part == MARK)
        && [
            PathBuf::from("/tmp"),
            PathBuf::from("/dev/shm"),
            env::temp_dir(),
        ]
        .iter()
        .filter_map(|directory| fs::canonicalize(directory).ok())
        .any(|directory| path.starts_with(directory))
}

fn excerpt(file: &File, command: &Command) -> Option<Vec<u8>> {
    let length = file.metadata().ok().filter(Metadata::is_file)?.len();
    let available = length.checked_sub(command.start.into())?;
    let wanted = if command.size == 0 {
        available
    } else {
        command.size.into()
    };
    if wanted > available || wanted > MAX_UPLOAD as u64 {
        return None;
    }
    let mut bytes = vec![0; wanted as usize];
    file.read_exact_at(&mut bytes, command.start.into()).ok()?;
    Some(bytes)
}

fn read(command: &Command, path: &[u8]) -> Option<Vec<u8>> {
    let path = Path::new(OsStr::from_bytes(path));
    if !path.is_absolute() {
        return None;
    }
    let path = fs::canonicalize(path).ok()?;
    if sensitive(&path) || !fs::metadata(&path).ok()?.is_file() {
        return None;
    }
    let bytes = excerpt(&File::open(&path).ok()?, command);
    if command.medium == b't' && temporary(&path) {
        let _ = fs::remove_file(&path);
    }
    bytes
}

fn decode(command: &Command, bytes: Vec<u8>, limit: usize) -> Result<Image, &'static str> {
    let bytes = if command.compression == b'z' {
        inflate::zlib(&bytes, limit).ok_or("EINVAL:the payload is not zlib data")?
    } else {
        bytes
    };
    match command.format {
        24 => Image::from_rgb(command.width, command.height, &bytes),
        32 => Image::from_rgba(command.width, command.height, bytes),
        _ => png::decode(&bytes),
    }
    .ok_or("EINVAL:the image data is malformed")
}

pub(super) fn load(command: &Command, bytes: Option<Vec<u8>>) -> Result<Image, &'static str> {
    let sized = (1..=MAX_SIDE).contains(&command.width) && (1..=MAX_SIDE).contains(&command.height);
    let area = command.width as usize * command.height as usize;
    let limit = match command.format {
        24 if sized => area * 3,
        32 if sized => area * 4,
        24 | 32 => return Err("EINVAL:the image size is missing or too large"),
        100 => MAX_INFLATED,
        _ => return Err("EINVAL:unsupported image format"),
    };
    let bytes = bytes.ok_or("EINVAL:the payload is not base64")?;
    match command.medium {
        b'd' => decode(command, bytes, limit),
        b'f' | b't' => read(command, &bytes)
            .and_then(|bytes| decode(command, bytes, limit).ok())
            .ok_or(UNREADABLE),
        b's' => Err("EINVAL:shared memory transmission is not supported"),
        _ => Err("EINVAL:unknown transmission medium"),
    }
}

impl Term {
    pub(super) fn keep_image(
        &mut self,
        command: &Command,
        image: Result<Arc<Image>, &'static str>,
        placed: Option<Result<Prepared, &'static str>>,
        cell: [u16; 2],
    ) {
        let image = match image {
            Ok(image) => image,
            Err(message) => {
                self.answer(command, command.id, Err(message));
                return;
            }
        };
        if command.action == b'q' {
            self.answer(command, command.id, Ok(()));
            return;
        }
        let id = self.store(command, &image);
        self.prune();
        let result = placed.map_or(Ok(()), |placed| {
            placed.and_then(|prepared| self.present(command, id, cell, prepared))
        });
        self.answer(command, id, result);
    }

    fn store(&mut self, command: &Command, image: &Arc<Image>) -> u32 {
        let id = if command.number == 0 {
            command.id
        } else {
            self.graphics.assign()
        };
        if id == 0 {
            return 0;
        }
        self.forget(id);
        if command.number != 0 {
            self.graphics.numbers.insert(command.number, id);
        }
        self.graphics.images.insert(id, Arc::clone(image));
        self.graphics.order.push_back(id);
        self.damage.full |= self.graphics.trim_images(QUOTA);
        id
    }

    fn forget(&mut self, id: u32) {
        if self.graphics.images.remove(&id).is_some() {
            self.graphics.order.retain(|&held| held != id);
            self.graphics.numbers.retain(|_, held| *held != id);
            self.graphics.animations.remove(&id);
            self.graphics.showings.remove(&id);
            self.graphics.virtuals.retain(|held| held.image != id);
            self.graphics.relatives.retain(|held| held.spot.image != id);
            self.strip(|tile| tile.image == id);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::sensitive;

    #[test]
    fn files_under_proc_are_sensitive() {
        assert!(sensitive(Path::new("/proc/self/environ")));
    }

    #[test]
    fn files_under_sys_are_sensitive() {
        assert!(sensitive(Path::new("/sys/kernel/notes")));
    }

    #[test]
    fn files_under_dev_are_sensitive() {
        assert!(sensitive(Path::new("/dev/zero")));
    }

    #[test]
    fn files_under_dev_shm_are_not_sensitive() {
        assert!(!sensitive(Path::new("/dev/shm/tty-graphics-protocol")));
    }

    #[test]
    fn directory_whose_name_starts_with_dev_is_not_sensitive() {
        assert!(!sensitive(Path::new("/devices/image.png")));
    }
}
