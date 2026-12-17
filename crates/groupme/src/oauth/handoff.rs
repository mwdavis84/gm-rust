//! Hands a `crabme://` callback from the process the OS starts for the link to
//! the process waiting for sign-in. The channel exists only while a sign-in
//! waits, and only the same OS user can reach it:
//! - Windows: a named pipe created as the first instance of its name, which
//!   rejects remote clients. Other users get read-only access by default and
//!   cannot write a callback.
//! - Unix: a socket in a directory that only the current user can open.
use std::{
    io::{self, Read, Write},
    time::{Duration, Instant},
};

/// Callback URLs are short. Anything longer is not from the relay.
const LIMIT: usize = 8192;

/// The per-user channel name for sign-in callbacks.
pub(super) fn channel() -> String {
    #[cfg(windows)]
    {
        // Pipe names are global, so include the user. The first-instance flag
        // stops another user from claiming the name while CrabMe holds it.
        let user = std::env::var("USERNAME").unwrap_or_default();
        format!("CrabMe-signin-{}", sanitize(&user))
    }
    #[cfg(unix)]
    {
        "signin.sock".into()
    }
}

#[cfg(windows)]
fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

/// Send a callback URL to the waiting sign-in. Returns `false` when nothing is
/// waiting, for example after the sign-in timed out.
pub fn forward(url: &str) -> bool {
    url.len() <= LIMIT && send(&channel(), url).is_ok()
}

fn read(stream: &mut impl Read) -> Option<String> {
    let mut bytes = Vec::new();
    stream.take(LIMIT as u64 + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= LIMIT)
        .then(|| String::from_utf8(bytes).ok())
        .flatten()
}

impl Waiter {
    /// Wait for the first callback, up to `limit`. The channel closes when the
    /// waiter drops, so later links find nothing to hand off to.
    pub(super) fn wait(self, limit: Duration) -> Result<String, String> {
        let start = Instant::now();
        while start.elapsed() < limit {
            match self.accept() {
                Ok(Some(mut stream)) => {
                    if let Some(url) = read(&mut stream) {
                        return Ok(url);
                    }
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(30)),
                Err(_) => return Err("Local callback failed".into()),
            }
        }
        Err("Sign-in timed out. Try again.".into())
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use interprocess::local_socket::{
        GenericNamespaced, ListenerNonblockingMode, ListenerOptions, Stream, prelude::*,
    };

    pub(in super::super) struct Waiter(interprocess::local_socket::Listener);

    impl Waiter {
        pub(in super::super) fn bind(name: &str) -> Result<Self, String> {
            let name = name
                .to_ns_name::<GenericNamespaced>()
                .map_err(|_| "Sign-in channel unavailable")?;
            ListenerOptions::new()
                .name(name)
                .nonblocking(ListenerNonblockingMode::Accept)
                .create_sync()
                .map(Self)
                .map_err(|e| {
                    if e.kind() == io::ErrorKind::AddrInUse
                        || e.kind() == io::ErrorKind::PermissionDenied
                    {
                        "Another CrabMe window is already signing in.".into()
                    } else {
                        "Sign-in channel unavailable".into()
                    }
                })
        }
        pub(super) fn accept(&self) -> io::Result<Option<Stream>> {
            match self.0.accept() {
                Ok(stream) => Ok(Some(stream)),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(None),
                Err(e) => Err(e),
            }
        }
    }

    pub(super) fn send(name: &str, url: &str) -> io::Result<()> {
        let name = name.to_ns_name::<GenericNamespaced>()?;
        let mut stream = Stream::connect(name)?;
        stream.write_all(url.as_bytes())?;
        stream.flush()
    }
}

#[cfg(unix)]
mod platform {
    use super::*;
    use std::{
        os::unix::{
            fs::{DirBuilderExt, MetadataExt, PermissionsExt},
            net::{UnixListener, UnixStream},
        },
        path::PathBuf,
    };

    /// `$XDG_RUNTIME_DIR/crabme`, or `crabme-<uid>` in the temporary directory.
    /// Refuse a directory that another user owns or can read.
    fn directory() -> io::Result<PathBuf> {
        // SAFETY: getuid has no preconditions and cannot fail.
        let uid = unsafe { libc::getuid() };
        let dir = match std::env::var_os("XDG_RUNTIME_DIR") {
            Some(base) if !base.is_empty() => PathBuf::from(base).join("crabme"),
            _ => std::env::temp_dir().join(format!("crabme-{uid}")),
        };
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        let meta = std::fs::symlink_metadata(&dir)?;
        if !meta.is_dir() || meta.uid() != uid || meta.permissions().mode() & 0o077 != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(dir)
    }

    pub(in super::super) struct Waiter(UnixListener, PathBuf);

    impl Waiter {
        pub(in super::super) fn bind(name: &str) -> Result<Self, String> {
            let path = directory()
                .map_err(|_| "Sign-in channel unavailable")?
                .join(name);
            let listener = match UnixListener::bind(&path) {
                Ok(listener) => listener,
                Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
                    // A live socket means another window is waiting. A dead
                    // one is left over from a crash and can be replaced.
                    if UnixStream::connect(&path).is_ok() {
                        return Err("Another CrabMe window is already signing in.".into());
                    }
                    let _ = std::fs::remove_file(&path);
                    UnixListener::bind(&path).map_err(|_| "Sign-in channel unavailable")?
                }
                Err(_) => return Err("Sign-in channel unavailable".into()),
            };
            listener
                .set_nonblocking(true)
                .map_err(|_| "Sign-in channel unavailable")?;
            Ok(Self(listener, path))
        }
        pub(super) fn accept(&self) -> io::Result<Option<UnixStream>> {
            match self.0.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(false)?;
                    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
                    Ok(Some(stream))
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(None),
                Err(e) => Err(e),
            }
        }
    }

    impl Drop for Waiter {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.1);
        }
    }

    pub(super) fn send(name: &str, url: &str) -> io::Result<()> {
        let mut stream = UnixStream::connect(directory()?.join(name))?;
        stream.write_all(url.as_bytes())?;
        stream.flush()
    }
}

pub(super) use platform::Waiter;
use platform::send;

#[cfg(test)]
mod tests {
    use super::*;

    fn unique() -> String {
        format!("CrabMe-test-{}", getrandom::u64().unwrap())
    }

    #[test]
    fn forwards_one_url_to_the_waiting_sign_in() {
        let name = unique();
        let waiter = Waiter::bind(&name).unwrap();
        // A second sign-in cannot claim the channel while this one waits.
        assert!(Waiter::bind(&name).is_err());
        let sender = {
            let name = name.clone();
            std::thread::spawn(move || send(&name, "crabme://oauth/callback?access_token=a"))
        };
        assert_eq!(
            waiter.wait(Duration::from_secs(5)).unwrap(),
            "crabme://oauth/callback?access_token=a"
        );
        sender.join().unwrap().unwrap();
        // The channel closed with the wait, so a late link finds nobody.
        assert!(send(&name, "crabme://oauth/callback?access_token=b").is_err());
    }

    #[test]
    fn nothing_waiting_means_nothing_delivered() {
        assert!(send(&unique(), "crabme://oauth/callback").is_err());
        assert!(!forward(&"x".repeat(LIMIT + 1)));
    }

    #[test]
    fn waiting_times_out() {
        let waiter = Waiter::bind(&unique()).unwrap();
        assert!(waiter.wait(Duration::from_millis(100)).is_err());
    }

    #[test]
    fn oversized_messages_are_ignored() {
        assert_eq!(
            read(&mut io::Cursor::new("crabme://x")).as_deref(),
            Some("crabme://x")
        );
        assert!(read(&mut io::Cursor::new(vec![b'a'; LIMIT + 1])).is_none());
        assert!(read(&mut io::Cursor::new(vec![0xff, 0xfe])).is_none());
    }
}
