//! Hands a `crabme://` callback from the process the OS starts for the link to
//! the process waiting for sign-in. The channel exists only while a sign-in
//! waits, and only the same OS user can reach it:
//! - Windows: a named pipe created as the first instance of its name, which
//!   rejects remote clients. Other users get read-only access by default and
//!   cannot write a callback.
//! - Unix: a socket in a directory that only the current user can open.
//!
//! The sender writes the URL and a newline, then waits for a one-byte receipt
//! before closing. On Windows a client that closes before the listener accepts
//! is discarded as a dead connection, losing the URL, so the receipt keeps the
//! connection open until it is read and tells the sender it was delivered.
use std::{
    io::{self, Read, Write},
    time::{Duration, Instant},
};

/// Callback URLs are short. Anything longer is not from the relay.
const LIMIT: usize = 8192;
/// How long either side waits on a connected peer.
const PEER: Duration = Duration::from_secs(2);
const RECEIPT: u8 = 0x06;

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

/// Read one newline-terminated URL from a nonblocking stream, giving up at
/// `deadline`, then confirm receipt.
fn receive(stream: &mut (impl Read + Write), deadline: Instant) -> Option<String> {
    let mut bytes = Vec::new();
    let mut chunk = [0; 1024];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => {
                bytes.extend_from_slice(&chunk[..n]);
                // The URL may use LIMIT bytes, plus its newline.
                if bytes.len() > LIMIT + 1 {
                    return None;
                }
                if bytes.last() == Some(&b'\n') {
                    break;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return None;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    bytes.pop();
    let url = String::from_utf8(bytes)
        .ok()
        .filter(|u| !u.contains('\n'))?;
    let _ = stream.write_all(&[RECEIPT]).and_then(|()| stream.flush());
    Some(url)
}

/// Write a URL and wait for the receipt.
fn deliver(stream: &mut (impl Read + Write), url: &str) -> io::Result<()> {
    stream.write_all(url.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()?;
    let mut receipt = [0];
    stream.read_exact(&mut receipt)?;
    if receipt[0] == RECEIPT {
        Ok(())
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}

impl Waiter {
    /// Wait for the first callback, up to `limit`. The channel closes when the
    /// waiter drops, so later links find nothing to hand off to.
    pub(super) fn wait(self, limit: Duration) -> Result<String, String> {
        let start = Instant::now();
        while start.elapsed() < limit {
            match self.accept() {
                Ok(Some(mut stream)) => {
                    let deadline = (Instant::now() + PEER).min(start + limit);
                    if let Some(url) = receive(&mut stream, deadline) {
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
                Ok(stream) => {
                    stream.set_nonblocking(true)?;
                    Ok(Some(stream))
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(None),
                Err(e) => Err(e),
            }
        }
    }

    pub(super) fn send(name: &str, url: &str) -> io::Result<()> {
        let name = name.to_ns_name::<GenericNamespaced>()?;
        let mut stream = Stream::connect(name)?;
        // Named pipe streams have no read timeout, so wait for the receipt on
        // a thread. A waiter that never answers leaves it behind when this
        // short-lived process exits.
        let (tx, rx) = std::sync::mpsc::channel();
        let url = url.to_owned();
        std::thread::spawn(move || {
            let _ = tx.send(deliver(&mut stream, &url));
        });
        rx.recv_timeout(PEER)
            .unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into()))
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
                    stream.set_nonblocking(true)?;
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
        stream.set_read_timeout(Some(PEER))?;
        stream.set_write_timeout(Some(PEER))?;
        deliver(&mut stream, url)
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

    /// Regression: the browser starts a second process while the sign-in is
    /// already polling. On Windows a sender that wrote and closed between
    /// polls was dropped as a dead connection, and the sign-in timed out.
    /// This test runs its own binary as that second process.
    #[test]
    fn delivers_from_another_process_to_a_polling_sign_in() {
        let name = unique();
        let waiter = Waiter::bind(&name).unwrap();
        let wait = std::thread::spawn(move || waiter.wait(Duration::from_secs(10)));
        std::thread::sleep(Duration::from_millis(200));
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "oauth::handoff::tests::second_process",
            ])
            .env(CHILD, &name)
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(
            wait.join().unwrap().unwrap(),
            "crabme://oauth/callback?code=c&state=s"
        );
    }

    const CHILD: &str = "CRABME_HANDOFF_TEST_CHANNEL";

    /// The sending half of the test above. Does nothing when run directly.
    #[test]
    #[ignore]
    fn second_process() {
        if let Ok(name) = std::env::var(CHILD) {
            send(&name, "crabme://oauth/callback?code=c&state=s").unwrap();
        }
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

    /// An in-memory peer: reads from `input`, records writes.
    struct Peer(io::Cursor<Vec<u8>>, Vec<u8>);
    impl Read for Peer {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.read(buf)
        }
    }
    impl Write for Peer {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.1.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    fn peer(input: impl Into<Vec<u8>>) -> Peer {
        Peer(io::Cursor::new(input.into()), Vec::new())
    }

    #[test]
    fn receipts_only_for_complete_messages() {
        let soon = Instant::now() + Duration::from_secs(1);
        let mut ok = peer("crabme://x\n");
        assert_eq!(receive(&mut ok, soon).as_deref(), Some("crabme://x"));
        assert_eq!(ok.1, [RECEIPT]);
        // Closed before the newline, oversized or not UTF-8: no URL, no receipt.
        for input in [
            b"crabme://x".to_vec(),
            [vec![b'a'; LIMIT + 1], vec![b'\n']].concat(),
            vec![0xff, 0xfe, b'\n'],
        ] {
            let mut bad = peer(input);
            assert!(receive(&mut bad, soon).is_none());
            assert!(bad.1.is_empty());
        }
        // The sender needs the receipt to report delivery.
        let mut sender = peer([RECEIPT]);
        deliver(&mut sender, "crabme://y").unwrap();
        assert_eq!(sender.1, b"crabme://y\n");
        assert!(deliver(&mut peer(Vec::new()), "crabme://y").is_err());
    }
}
