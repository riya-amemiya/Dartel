use std::ffi::OsStr;
use std::fs::{self, DirBuilder, Permissions};
use std::io::{self, ErrorKind};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use winit::event_loop::EventLoopProxy;

use crate::session::Signal;

const RETRY: Duration = Duration::from_millis(100);

pub struct Reload {
    path: PathBuf,
    stopped: Arc<AtomicBool>,
}

fn reloader(name: &OsStr) -> bool {
    name.as_bytes().starts_with(b"reload-") && name.as_bytes().ends_with(b".sock")
}

fn own() -> String {
    format!("reload-{}.sock", process::id())
}

fn listen(listener: &UnixListener, stopped: &AtomicBool, proxy: &EventLoopProxy<Signal>) {
    for stream in listener.incoming() {
        if stopped.load(Ordering::Acquire) {
            break;
        }
        match stream {
            Ok(stream) => {
                drop(stream);
                if proxy.send_event(Signal::Reload).is_err() {
                    break;
                }
            }
            Err(_) => thread::sleep(RETRY),
        }
    }
}

impl Reload {
    pub fn start(directory: &Path, proxy: EventLoopProxy<Signal>) -> io::Result<Reload> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(directory)?;
        fs::set_permissions(directory, Permissions::from_mode(0o700))?;
        let path = directory.join(own());
        if let Err(error) = fs::remove_file(&path)
            && error.kind() != ErrorKind::NotFound
        {
            return Err(error);
        }
        let listener = UnixListener::bind(&path).map_err(|error| {
            io::Error::new(error.kind(), format!("{}: {error}", path.display()))
        })?;
        let reload = Reload {
            path,
            stopped: Arc::new(AtomicBool::new(false)),
        };
        fs::set_permissions(&reload.path, Permissions::from_mode(0o600))?;
        let stopped = Arc::clone(&reload.stopped);
        thread::Builder::new()
            .name("dartel-reload".into())
            .spawn(move || listen(&listener, &stopped, &proxy))?;
        Ok(reload)
    }
}

impl Drop for Reload {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        let _ = UnixStream::connect(&self.path);
        let _ = fs::remove_file(&self.path);
    }
}

pub fn notify(directory: &Path) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let own = own();
    for entry in entries.flatten() {
        let name = entry.file_name();
        if reloader(&name)
            && name.as_bytes() != own.as_bytes()
            && let Err(error) = UnixStream::connect(entry.path())
            && error.kind() == ErrorKind::ConnectionRefused
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

pub fn announce(directory: &Path) {
    let directory = directory.to_path_buf();
    let _ = thread::Builder::new()
        .name("dartel-notify".into())
        .spawn(move || notify(&directory));
}

#[cfg(test)]
mod tests {
    use std::env;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let path = env::temp_dir().join(format!("dartel-reload-{}-{name}", process::id()));
        fs::remove_dir_all(&path).ok();
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn listener(path: &Path) -> UnixListener {
        let listener = UnixListener::bind(path).unwrap();
        listener.set_nonblocking(true).unwrap();
        listener
    }

    #[test]
    fn reloader_takes_the_names_of_reload_sockets() {
        assert!(reloader(OsStr::new("reload-4021.sock")));
    }

    #[test]
    fn reloader_skips_control_sockets_and_other_files() {
        assert!(!reloader(OsStr::new("control-4021.sock")));
        assert!(!reloader(OsStr::new("settings.bin")));
        assert!(!reloader(OsStr::new("reload-4021.sock.old")));
    }

    #[test]
    fn notify_connects_to_every_reload_socket() {
        let directory = scratch("live");
        let first = listener(&directory.join("reload-1.sock"));
        let second = listener(&directory.join("reload-2.sock"));
        notify(&directory);
        assert!(first.accept().is_ok());
        assert!(second.accept().is_ok());
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn notify_skips_the_reload_socket_of_its_own_process() {
        let directory = scratch("own");
        let mine = listener(&directory.join(own()));
        let other = listener(&directory.join("reload-1.sock"));
        notify(&directory);
        assert!(other.accept().is_ok());
        assert_eq!(
            mine.accept().map(|_| ()).map_err(|error| error.kind()),
            Err(ErrorKind::WouldBlock)
        );
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn announce_connects_to_every_reload_socket_on_another_thread() {
        let directory = scratch("announce");
        let socket = UnixListener::bind(directory.join("reload-1.sock")).unwrap();
        announce(&directory);
        assert!(socket.accept().is_ok());
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn notify_removes_a_reload_socket_that_refuses_the_connection() {
        let directory = scratch("stale");
        let path = directory.join("reload-3.sock");
        drop(UnixListener::bind(&path).unwrap());
        notify(&directory);
        assert!(!path.exists());
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn notify_keeps_other_sockets_that_refuse_the_connection() {
        let directory = scratch("other");
        let path = directory.join("control-3.sock");
        drop(UnixListener::bind(&path).unwrap());
        notify(&directory);
        assert!(path.exists());
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn notify_ignores_a_missing_directory() {
        let directory = scratch("missing");
        fs::remove_dir_all(&directory).unwrap();
        notify(&directory);
        assert!(!directory.exists());
    }
}
