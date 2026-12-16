use super::{Grant, challenge, parse_callback};
use schannel::{
    cert_store::CertStore,
    schannel_cred::{Direction, Protocol, SchannelCred},
    tls_stream,
};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    time::{Duration, Instant},
};

const HOST: &str = "localhost:47831";
const COOKIE: &str = "__Host-gm-login";

fn nonce() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| "Could not initialize login")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

struct Login {
    start: String,
    cookie: String,
    state: String,
    destination: String,
    started: bool,
    verifier: String,
}

impl Login {
    fn new(id: &str) -> Result<Self, String> {
        let state = nonce()?;
        let verifier = nonce()?;
        let mut destination = url::Url::parse("https://oauth.groupme.com/oauth/authorize").unwrap();
        destination
            .query_pairs_mut()
            .append_pair("client_id", id)
            .append_pair("state", &state)
            .append_pair("code_challenge_method", "S256")
            .append_pair("code_challenge", &challenge(&verifier));
        Ok(Self {
            start: format!("/start/{}", nonce()?),
            cookie: nonce()?,
            state,
            destination: destination.into(),
            started: false,
            verifier,
        })
    }

    fn handle(&mut self, stream: &mut (impl Read + Write)) -> Option<Result<Grant, String>> {
        let mut buf = [0; 16384];
        let mut len = 0;
        while !buf[..len].windows(4).any(|s| s == b"\r\n\r\n") {
            let n = stream.read(&mut buf[len..]).ok()?;
            if n == 0 {
                return None;
            }
            len += n;
        }
        let request = std::str::from_utf8(&buf[..len]).ok()?;
        let mut lines = request.lines();
        let path = lines
            .next()?
            .strip_prefix("GET ")?
            .strip_suffix(" HTTP/1.1")?;
        let header = |key: &str| {
            lines.clone().take_while(|l| !l.is_empty()).find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.eq_ignore_ascii_case(key).then(|| v.trim())
            })
        };
        if header("Host") != Some(HOST) {
            return None;
        }

        let flags = "Path=/; Secure; HttpOnly; SameSite=Lax";
        let cookie = format!("{COOKIE}={}", self.cookie);
        let mut result = None;
        let (status, extra, body) = if path == self.start && !self.started {
            self.started = true;
            (
                "302 Found",
                format!(
                    "Location: {}\r\nSet-Cookie: {cookie}; Max-Age=240; {flags}\r\n",
                    self.destination
                ),
                "",
            )
        } else if self.started
            && path.starts_with("/oauth/callback?")
            && header("Cookie").is_some_and(|c| c.split(';').any(|s| s.trim() == cookie))
        {
            self.started = false;
            result = Some(parse_callback(path, &self.state));
            (
                "200 OK",
                format!("Set-Cookie: {COOKIE}=; Max-Age=0; {flags}\r\n"),
                "<!doctype html><meta charset=utf-8><title>gm-rust</title><script>history.replaceState(null,'','/done')</script><h2>Return to gm-rust</h2>You can close this tab. Check the app for the sign-in result.",
            )
        } else {
            (
                "404 Not Found",
                String::new(),
                "No matching login in this browser.",
            )
        };
        // No external resources, request logging or redirect carrying the token.
        let _ = write!(
            stream,
            "HTTP/1.1 {status}\r\n{extra}Connection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; frame-ancestors 'none'\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.flush();
        result
    }
}

fn listener() -> Result<([TcpListener; 2], schannel::cert_context::CertContext), String> {
    let sockets = [
        TcpListener::bind(("127.0.0.1", 47831)).map_err(|_| "IPv4 local port 47831 unavailable")?,
        TcpListener::bind(("::1", 47831)).map_err(|_| "IPv6 local port 47831 unavailable")?,
    ];
    for socket in &sockets {
        socket
            .set_nonblocking(true)
            .map_err(|_| "Loopback setup failed")?;
    }
    let store = CertStore::open_current_user("MY").map_err(|_| "Certificate store unavailable")?;
    let roots = CertStore::open_current_user("ROOT").map_err(|_| "Trust store unavailable")?;
    let cert = store
        .certs()
        .find(|c| {
            c.friendly_name()
                .is_ok_and(|name| name == "ASP.NET Core HTTPS development certificate")
                && c.is_time_valid().unwrap_or(false)
                && roots.certs().any(|r| r.to_der() == c.to_der())
                && c.private_key().silent(true).acquire().is_ok()
        })
        .ok_or("Run dotnet dev-certs https --trust for this Windows user")?;
    Ok((sockets, cert))
}

fn tls(
    socket: TcpStream,
    cert: &schannel::cert_context::CertContext,
) -> Option<tls_stream::TlsStream<TcpStream>> {
    socket.set_nonblocking(false).ok()?;
    socket.set_read_timeout(Some(Duration::from_secs(4))).ok()?;
    socket
        .set_write_timeout(Some(Duration::from_secs(4)))
        .ok()?;
    let cred = SchannelCred::builder()
        .enabled_protocols(&[Protocol::Tls12, Protocol::Tls13])
        .cert(cert.clone())
        .acquire(Direction::Inbound)
        .ok()?;
    tls_stream::Builder::new()
        .accept(cred, socket)
        .map_err(|_| eprintln!("Loopback TLS handshake failed"))
        .ok()
}

pub(super) fn login() -> Result<(String, String, Grant), String> {
    let id = std::env::var("GROUPME_CLIENT_ID")
        .or_else(|_| {
            let exe = std::env::current_exe()?;
            let root = exe
                .ancestors()
                .nth(3)
                .filter(|p| p.join("Cargo.toml").is_file())
                .ok_or(std::io::ErrorKind::NotFound)?;
            std::fs::read_to_string(root.join(".local/client-id"))
        })
        .map_err(|_| "Set GROUPME_CLIENT_ID or create .local/client-id")?;
    if id.trim().is_empty() {
        return Err("Missing client ID".into());
    }
    let (sockets, cert) = listener()?;
    let mut login = Login::new(id.trim())?;
    webbrowser::open(&format!("https://{HOST}{}", login.start))
        .map_err(|_| "Could not start browser")?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(240) {
        for server in &sockets {
            match server.accept() {
                Ok((socket, _)) => {
                    eprintln!("Loopback connection accepted.");
                    if let Some(mut stream) = tls(socket, &cert) {
                        let started = login.started;
                        if let Some(result) = login.handle(&mut stream) {
                            eprintln!("Received browser callback.");
                            return Ok((id.trim().to_owned(), login.verifier, result?));
                        }
                        if !started && login.started {
                            eprintln!("Redirected browser to GroupMe.");
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => (),
                Err(_) => return Err("Local callback failed".into()),
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    Err("Sign-in timed out. Try again.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_browser_cookie_and_correct_host() {
        let mut login = Login::new("test").unwrap();
        login.started = true;
        let request = |host: &str, cookie: &str| {
            std::io::Cursor::new(format!(
            "GET /oauth/callback?access_token=example HTTP/1.1\r\nHost: {host}\r\nCookie: {COOKIE}={cookie}\r\n\r\n"
        ).into_bytes())
        };
        assert!(login.handle(&mut request(HOST, "wrong")).is_none());
        assert!(login.handle(&mut request("other", &login.cookie)).is_none());
        assert!(
            matches!(login.handle(&mut request(HOST,&login.cookie)),Some(Ok(Grant::Token(s))) if s=="example")
        );
        assert!(login.handle(&mut request(HOST, &login.cookie)).is_none());
    }

    #[test]
    #[ignore = "requires a trusted Windows localhost development certificate"]
    fn local_tls_roundtrip() {
        let (sockets, cert) = listener().unwrap();
        let worker = std::thread::spawn(move || {
            let mut login = Login::new("test").unwrap();
            for server in sockets {
                server.set_nonblocking(false).unwrap();
                let mut stream = tls(server.accept().unwrap().0, &cert).unwrap();
                assert!(login.handle(&mut stream).is_none());
            }
        });
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            for address in ["127.0.0.1:47831", "[::1]:47831"] {
                let http = reqwest::Client::builder()
                    .no_proxy()
                    .resolve("localhost", address.parse().unwrap())
                    .timeout(Duration::from_secs(10))
                    .build()
                    .unwrap();
                let r = http
                    .get(format!("https://{HOST}/check"))
                    .send()
                    .await
                    .unwrap();
                assert_eq!(r.status(), 404);
            }
        });
        worker.join().unwrap();
    }
}
