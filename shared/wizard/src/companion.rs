//! The form that a phone on the same network fills in with the first account, and the HTTPS
//! server that hands it out. It follows the GTK frontend's `utils/phone_companion.py`, with which
//! it shares the form, `shared/companion/form.html`.
//!
//! The form carries a password. So it is never served in the clear, only on the address the
//! code on the screen names, and only to who has the token in that code.

use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bootc_shared::branding::Branding;
use rustls::pki_types::PrivateKeyDer;
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use serde_json::{Value, json};

use bootc_shared::i18n::{tr, tr_with};

use crate::text::fill;

pub const PORT: u16 = 8443;

const FORM: &str = include_str!("../../companion/form.html");
const MIN_PASSWORD: usize = 8;

const MAX_HEAD: usize = 16 * 1024;
const MAX_BODY: usize = 64 * 1024;
/// Connections at once. The form is for one phone.
const MAX_CONNECTIONS: usize = 16;
/// How long a phone may say nothing, and how long a request may take in all.
const SILENCE: Duration = Duration::from_secs(10);
const REQUEST: Duration = Duration::from_secs(30);
/// How often the server looks whether it should stop.
const POLL: Duration = Duration::from_millis(100);

/// What the form asks for.
#[derive(Clone, PartialEq)]
pub struct Submission {
    pub fullname: String,
    pub username: String,
    pub password: String,
    pub hostname: String,
}

impl std::fmt::Debug for Submission {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Submission({})", self.username)
    }
}

impl Submission {
    /// The fields of what was sent, or nothing when one is missing, isn't text, is too long or
    /// wouldn't be taken if it were typed on this computer.
    fn parse(body: &[u8]) -> Option<Self> {
        let sent: Value = serde_json::from_slice(body).ok()?;
        let field = |name: &str, most: usize| {
            let text = sent.get(name)?.as_str()?;
            (!text.is_empty() && text.chars().count() <= most).then(|| text.to_owned())
        };
        let sent = Self {
            fullname: field("fullname", 256)?,
            username: field("username", 32)?.trim().into(),
            password: field("password", 4096)?,
            hostname: field("hostname", 63)?.trim().to_lowercase(),
        };
        let letter = |c: char| c.is_ascii_lowercase();
        let fits = |c: char| letter(c) || c.is_ascii_digit() || c == '-';
        let username = sent.username.starts_with(|c| letter(c) || c == '_')
            && sent.username.chars().all(|c| fits(c) || c == '_');
        let hostname = !sent.hostname.is_empty()
            && sent.hostname.chars().all(fits)
            && !sent.hostname.starts_with('-')
            && !sent.hostname.ends_with('-');
        let long = sent.password.chars().count() >= MIN_PASSWORD;
        (username && hostname && long).then_some(sent)
    }
}

fn escape(text: &str) -> String {
    let text = text.replace('&', "&amp;").replace('<', "&lt;");
    let text = text.replace('>', "&gt;").replace('"', "&quot;");
    text.replace('\'', "&#x27;")
}

/// The form in the language of the interface, for the product.
pub fn form(brand: &Branding) -> String {
    let hostname = brand.default_hostname.as_str();
    let named = |text: &str| tr_with(text, &[("name", &brand.name), ("hostname", hostname)]);
    let short = fill(
        &tr("Password must be at least %d characters."),
        &[&MIN_PASSWORD.to_string()],
    );
    let texts = [
        ("TITLE", named("{name} Installer Companion")),
        ("HEADING", named("{name} Setup")),
        (
            "SUBTITLE",
            tr("Complete your installation settings from your phone"),
        ),
        ("FULLNAME", tr("Full Name")),
        ("FULLNAME_HINT", tr("e.g. John Doe")),
        ("USERNAME", tr("Username")),
        ("USERNAME_HINT", tr("e.g. johndoe")),
        ("PASSWORD", tr("Password")),
        ("PASSWORD_HINT", tr("Create user password")),
        ("CONFIRM", tr("Confirm Password")),
        ("CONFIRM_HINT", tr("Type the password again")),
        ("REVEAL", tr("Show passwords")),
        ("HOSTNAME", tr("Hostname")),
        ("HOSTNAME_HINT", named("e.g. {hostname}-desktop")),
        ("SUBMIT", tr("Submit Setup")),
        ("DONE_TITLE", tr("Setup Completed!")),
        (
            "DONE_BODY",
            tr(
                "You can now look back at the installer screen to confirm and finish the \
                 installation.",
            ),
        ),
    ];
    let errors = json!({
        "err_required": tr("Please fill out all required fields."),
        "err_short_password": short,
        "err_mismatch": tr("The passwords do not match."),
        "err_rejected": tr("Submission failed, please try again."),
        "err_connection": tr("Connection error."),
    });
    let mut page = FORM.to_owned();
    for (key, text) in texts {
        page = page.replace(&format!("__T_{key}__"), &escape(&text));
    }
    page.replace("__JS_STRINGS__", &errors.to_string().replace("</", "<\\/"))
        .replace("__MIN_PASSWORD_LENGTH__", &MIN_PASSWORD.to_string())
        .replace("__HOSTNAME__", &escape(hostname))
}

/// Why there is no form for a phone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unavailable {
    /// This computer has no address a phone could reach.
    NoNetwork,
    NoServer,
}

/// This computer's address on the network, from the route a packet would take. None is sent.
fn address() -> Option<Ipv4Addr> {
    let routed = UdpSocket::bind("0.0.0.0:0").and_then(|socket| {
        socket.connect("8.8.8.8:80")?;
        Ok(socket.local_addr()?.ip())
    });
    // A network without a way out still knows this computer by its name.
    let named = || {
        let name = std::fs::read_to_string("/proc/sys/kernel/hostname").ok()?;
        let mut found = (name.trim(), 0).to_socket_addrs().ok()?;
        found.find(|a| a.is_ipv4()).map(|a| a.ip())
    };
    match routed.ok().or_else(named)? {
        IpAddr::V4(ip) => reachable(ip).then_some(ip),
        IpAddr::V6(_) => None,
    }
}

fn reachable(ip: Ipv4Addr) -> bool {
    !(ip.is_loopback() || ip.is_unspecified() || ip.is_link_local() || ip.is_multicast())
}

/// A certificate that nobody vouches for, made anew each time. The key stays in memory.
fn tls() -> Result<ServerConfig, String> {
    let made = rcgen::generate_simple_self_signed(["bootc-companion".to_owned()])
        .map_err(|e| e.to_string())?;
    let key = PrivateKeyDer::Pkcs8(made.signing_key.serialize_der().into());
    let provider = rustls::crypto::aws_lc_rs::default_provider();
    ServerConfig::builder_with_provider(provider.into())
        .with_safe_default_protocol_versions()
        .and_then(|b| {
            b.with_no_client_auth()
                .with_single_cert(vec![made.cert.der().clone()], key)
        })
        .map_err(|e| e.to_string())
}

fn random_token() -> std::io::Result<String> {
    let mut bytes = [0; 32];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

struct Shared {
    form: String,
    tls: Arc<ServerConfig>,
    /// Gone once the form was sent, or the server stopped.
    token: Mutex<Option<String>>,
    stop: AtomicBool,
    connections: AtomicUsize,
    received: Box<dyn Fn(Submission) + Send + Sync>,
}

impl Shared {
    fn token(&self) -> std::sync::MutexGuard<'_, Option<String>> {
        self.token.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The running server. It stops when this is dropped, without waiting for a phone.
pub struct Server {
    /// `address:port`, as the page shows it.
    pub host: String,
    /// The link in the code. It holds the token.
    pub link: String,
    shared: Arc<Shared>,
}

impl Drop for Server {
    fn drop(&mut self) {
        *self.shared.token() = None;
        self.shared.stop.store(true, Ordering::SeqCst);
    }
}

impl Server {
    /// Serves `form` on the network. `received` gets what is sent, once.
    pub fn start(
        form: String,
        received: impl Fn(Submission) + Send + Sync + 'static,
    ) -> Result<Self, Unavailable> {
        let ip = address().ok_or(Unavailable::NoNetwork)?;
        Self::start_on(ip, PORT, form, received).map_err(|error| {
            eprintln!("the form for the phone: {error}");
            Unavailable::NoServer
        })
    }

    fn start_on(
        ip: Ipv4Addr,
        port: u16,
        form: String,
        received: impl Fn(Submission) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let tls = Arc::new(tls()?);
        let token = random_token().map_err(|e| e.to_string())?;
        let listener = bind(ip, port).map_err(|e| format!("{ip}:{port}: {e}"))?;
        let listen = || {
            listener.set_nonblocking(true)?;
            listener.local_addr()
        };
        let host = listen().map_err(|e| e.to_string())?.to_string();
        let shared = Arc::new(Shared {
            form,
            tls,
            token: Mutex::new(Some(token.clone())),
            stop: AtomicBool::new(false),
            connections: AtomicUsize::new(0),
            received: Box::new(received),
        });
        let link = format!("https://{host}/?token={token}");
        let server = Self {
            host,
            link,
            shared: shared.clone(),
        };
        std::thread::spawn(move || accept(&listener, &shared));
        Ok(server)
    }
}

/// The one before may still be on its way out when the page is opened again.
fn bind(ip: Ipv4Addr, port: u16) -> std::io::Result<TcpListener> {
    let until = Instant::now() + Duration::from_secs(2);
    loop {
        match TcpListener::bind((ip, port)) {
            Err(e) if e.kind() == ErrorKind::AddrInUse && Instant::now() < until => {
                std::thread::sleep(POLL);
            }
            done => return done,
        }
    }
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>) {
    while !shared.stop.load(Ordering::SeqCst) {
        let Ok((stream, _)) = listener.accept() else {
            std::thread::sleep(POLL);
            continue;
        };
        // One too many is closed again.
        if shared.connections.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            shared.connections.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let shared = shared.clone();
        std::thread::spawn(move || {
            // One that breaks off is the phone's affair.
            let _ = serve(stream, &shared);
            shared.connections.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

struct Request {
    method: String,
    /// The path, and what comes after its question mark.
    path: String,
    query: String,
    authorization: String,
    body: Vec<u8>,
}

fn serve(stream: TcpStream, shared: &Shared) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(SILENCE))?;
    stream.set_write_timeout(Some(SILENCE))?;
    let connection = ServerConnection::new(shared.tls.clone()).map_err(std::io::Error::other)?;
    let mut stream = StreamOwned::new(connection, stream);
    let answer = match read_request(&mut stream)? {
        Ok(request) => answer(&request, shared),
        Err(status) => Answer::error(status),
    };
    let head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        answer.status,
        answer.kind,
        answer.body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(answer.body.as_bytes())?;
    stream.conn.send_close_notify();
    stream.flush()?;
    if let Some(sent) = answer.sent {
        (shared.received)(sent);
    }
    Ok(())
}

/// Reads one request, or says with which status to refuse it.
fn read_request(stream: &mut impl Read) -> std::io::Result<Result<Request, &'static str>> {
    let until = Instant::now() + REQUEST;
    let mut data = Vec::new();
    let mut more = |data: &mut Vec<u8>| {
        let mut part = [0; 4096];
        let n = stream.read(&mut part)?;
        data.extend_from_slice(&part[..n]);
        match n > 0 && Instant::now() < until {
            true => Ok(()),
            false => Err(std::io::Error::from(ErrorKind::UnexpectedEof)),
        }
    };
    let end = loop {
        if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        if data.len() > MAX_HEAD {
            return Ok(Err("431 Request Header Fields Too Large"));
        }
        more(&mut data)?;
    };
    let head = String::from_utf8_lossy(&data[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let method = first.next().unwrap_or("").to_owned();
    let target = first.next().unwrap_or("");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let header = |name: &str| {
        let mut headers = head.split("\r\n").skip(1).filter_map(|l| l.split_once(':'));
        let found = headers.find(|(n, _)| n.eq_ignore_ascii_case(name));
        found.map_or("", |(_, value)| value.trim()).to_owned()
    };
    let mut body = data.split_off(end + 4);
    let length = header("content-length");
    let length = match length.as_str() {
        "" => 0,
        length => match length.parse::<usize>() {
            Ok(length) if length <= MAX_BODY => length,
            Ok(_) => return Ok(Err("413 Content Too Large")),
            Err(_) => return Ok(Err("400 Bad Request")),
        },
    };
    while body.len() < length {
        more(&mut body)?;
    }
    body.truncate(length);
    Ok(Ok(Request {
        method,
        path: path.into(),
        query: query.into(),
        authorization: header("authorization"),
        body,
    }))
}

struct Answer {
    status: &'static str,
    kind: &'static str,
    body: String,
    sent: Option<Submission>,
}

impl Answer {
    fn new(status: &'static str, kind: &'static str, body: impl Into<String>) -> Self {
        Self {
            status,
            kind,
            body: body.into(),
            sent: None,
        }
    }

    fn error(status: &'static str) -> Self {
        Self::new(status, "text/plain; charset=utf-8", status)
    }
}

/// Whether both are the same, in a time that doesn't tell how much of them is.
fn same(a: &str, b: &str) -> bool {
    let differ = a.bytes().zip(b.bytes()).fold(0, |d, (a, b)| d | (a ^ b));
    a.len() == b.len() && differ == 0
}

/// The code brings the token in the link; the form sends it in a header, so that no list of
/// addresses keeps it.
fn answer(request: &Request, shared: &Shared) -> Answer {
    let posts = request.method == "POST";
    let given = if posts {
        let scheme = request.authorization.split_once(' ');
        scheme.filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
    } else {
        let mut pairs = request.query.split('&').filter_map(|p| p.split_once('='));
        pairs.find(|(name, _)| *name == "token")
    };
    let given = given.map_or("", |(_, token)| token.trim());
    let mut token = shared.token();
    if !token.as_deref().is_some_and(|token| same(token, given)) {
        return Answer::error("403 Forbidden");
    }
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/" | "/index.html") => {
            Answer::new("200 OK", "text/html; charset=utf-8", shared.form.as_str())
        }
        ("POST", "/api/config") => match Submission::parse(&request.body) {
            Some(sent) => {
                // It counts once: after this the code opens nothing.
                *token = None;
                let mut done = Answer::new("200 OK", "application/json", r#"{"status":"success"}"#);
                done.sent = Some(sent);
                done
            }
            None => Answer::new(
                "400 Bad Request",
                "application/json",
                r#"{"status":"error"}"#,
            ),
        },
        _ => Answer::error("404 Not Found"),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
    use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme};

    use super::*;

    const SENT: &str =
        r#"{"fullname":"Ada","username":"ada","password":"password1","hostname":"Ada-PC"}"#;

    /// A phone whose owner says yes to the warning.
    #[derive(Debug)]
    struct AnyCertificate;

    impl ServerCertVerifier for AnyCertificate {
        fn verify_server_cert(
            &self,
            _: &CertificateDer<'_>,
            _: &[CertificateDer<'_>],
            _: &ServerName<'_>,
            _: &[u8],
            _: UnixTime,
        ) -> Result<ServerCertVerified, rustls::Error> {
            Ok(ServerCertVerified::assertion())
        }
        fn verify_tls12_signature(
            &self,
            _: &[u8],
            _: &CertificateDer<'_>,
            _: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            Ok(HandshakeSignatureValid::assertion())
        }
        fn verify_tls13_signature(
            &self,
            _: &[u8],
            _: &CertificateDer<'_>,
            _: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            Ok(HandshakeSignatureValid::assertion())
        }
        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            let provider = rustls::crypto::aws_lc_rs::default_provider();
            let schemes = provider.signature_verification_algorithms;
            schemes.supported_schemes()
        }
    }

    fn ask(server: &Server, request: &str) -> String {
        let provider = rustls::crypto::aws_lc_rs::default_provider();
        let config = ClientConfig::builder_with_provider(provider.into())
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AnyCertificate))
            .with_no_client_auth();
        let name = "bootc-companion".try_into().unwrap();
        let connection = ClientConnection::new(Arc::new(config), name).unwrap();
        let mut stream = StreamOwned::new(connection, TcpStream::connect(&server.host).unwrap());
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    fn post(token: &str, body: &str) -> String {
        let length = body.len();
        format!(
            "POST /api/config HTTP/1.1\r\nauthorization: Bearer {token}\r\n\
             Content-Length: {length}\r\n\r\n{body}"
        )
    }

    fn server() -> (Server, String, mpsc::Receiver<Submission>) {
        let (sent, received) = mpsc::channel();
        let sent = Mutex::new(sent);
        let form = "the form".to_owned();
        let server = Server::start_on(Ipv4Addr::LOCALHOST, 0, form, move |s| {
            sent.lock().unwrap().send(s).unwrap();
        });
        let server = server.unwrap();
        let token = server.link.split_once("token=").unwrap().1.to_owned();
        (server, token, received)
    }

    #[test]
    fn the_form_is_for_who_has_the_token_and_is_sent_once() {
        let (server, token, received) = server();
        assert!(ask(&server, "GET / HTTP/1.1\r\n\r\n").contains("403"));
        assert!(ask(&server, "GET /?token=no HTTP/1.1\r\n\r\n").contains("403"));
        let page = ask(&server, &format!("GET /?token={token} HTTP/1.1\r\n\r\n"));
        assert!(page.starts_with("HTTP/1.1 200") && page.ends_with("the form"));
        assert!(page.contains("no-store"));
        assert!(ask(&server, &post("no", SENT)).contains("403"));
        assert!(ask(&server, &post(&token, "{}")).contains("400"));
        assert!(received.try_recv().is_err());
        assert!(ask(&server, &post(&token, SENT)).contains("success"));
        let sent = received.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            (sent.username.as_str(), sent.hostname.as_str()),
            ("ada", "ada-pc")
        );
        assert!(ask(&server, &post(&token, SENT)).contains("403"));
    }

    #[test]
    fn a_phone_that_says_nothing_holds_nobody_up() {
        let (server, token, _received) = server();
        let _silent = TcpStream::connect(&server.host).unwrap();
        let page = ask(&server, &format!("GET /?token={token} HTTP/1.1\r\n\r\n"));
        assert!(page.contains("200 OK"));
        let host = server.host.clone();
        drop(server);
        std::thread::sleep(POLL * 4);
        assert!(TcpStream::connect(host).is_err(), "it still listens");
    }

    #[test]
    fn too_much_is_refused() {
        let (server, token, _received) = server();
        let long = format!(
            "POST /api/config HTTP/1.1\r\nAuthorization: Bearer {token}\r\n\
             Content-Length: 99999999\r\n\r\n"
        );
        assert!(ask(&server, &long).contains("413"));
    }

    #[test]
    fn only_what_could_be_typed_is_taken() {
        let with = |key: &str, value: Value| {
            let mut sent: Value = serde_json::from_str(SENT).unwrap();
            sent[key] = value;
            Submission::parse(sent.to_string().as_bytes())
        };
        assert!(with("extra", json!("x")).is_some());
        for (key, value) in [
            ("username", json!("Ada")),
            ("username", json!("0ada")),
            ("username", json!("a".repeat(33))),
            ("hostname", json!("-pc")),
            ("hostname", json!("my_pc")),
            ("password", json!("short")),
            ("password", json!(12345678)),
            ("fullname", json!("")),
            ("fullname", Value::Null),
        ] {
            assert_eq!(with(key, value.clone()), None, "{key} = {value}");
        }
    }

    #[test]
    fn the_form_names_the_product_and_escapes_it() {
        let mut brand = bootc_shared::branding::from_sources(None, None, "");
        brand.name = "<Hat> \"OS\"".into();
        let page = form(&brand);
        assert!(page.contains("&lt;Hat&gt; &quot;OS&quot; Setup"), "{page}");
        assert!(!page.contains("__"), "a placeholder is left");
        assert!(page.contains("at least 8 characters"));
    }

    #[test]
    fn only_an_address_on_a_network_is_shown() {
        assert!(reachable(Ipv4Addr::new(192, 168, 1, 7)));
        assert!(!reachable(Ipv4Addr::LOCALHOST));
        assert!(!reachable(Ipv4Addr::new(169, 254, 3, 4)));
    }
}
