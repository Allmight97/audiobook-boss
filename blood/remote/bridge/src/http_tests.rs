use super::*;
use crate::clients::builder;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::rustls::pki_types::PrivateKeyDer;
use tokio_rustls::rustls::{crypto::aws_lc_rs, ServerConfig};
use tokio_rustls::TlsAcceptor;

const HOST: &str = "books.test";

struct Server {
    address: SocketAddr,
    certificate: reqwest::Certificate,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn start(replies: Vec<String>) -> Self {
        let made = rcgen::generate_simple_self_signed([HOST.to_string()]).expect("certificate");
        let certificate = reqwest::Certificate::from_der(made.cert.der()).expect("root");
        let key = PrivateKeyDer::Pkcs8(made.signing_key.serialize_der().into());
        let config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .expect("versions")
            .with_no_client_auth()
            .with_single_cert(vec![made.cert.der().clone()], key)
            .expect("config");
        let acceptor = TlsAcceptor::from(Arc::new(config));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let runtime = runtime().expect("runtime");
        let listener = runtime
            .block_on(TcpListener::bind("127.0.0.1:0"))
            .expect("listener");
        let address = listener.local_addr().expect("address");
        let seen = Arc::clone(&requests);
        runtime.spawn(async move {
            for reply in replies {
                let (tcp, _) = listener.accept().await.expect("connection");
                let Ok(mut tls) = acceptor.accept(tcp).await else {
                    continue;
                };
                let mut request = Vec::new();
                while !request.windows(4).any(|end| end == b"\r\n\r\n") {
                    let mut chunk = [0; 1024];
                    match tls.read(&mut chunk).await {
                        Ok(n) if n > 0 => request.extend_from_slice(&chunk[..n]),
                        _ => break,
                    }
                }
                seen.lock()
                    .expect("requests")
                    .push(String::from_utf8_lossy(&request).to_lowercase());
                tls.write_all(reply.as_bytes()).await.ok();
                tls.shutdown().await.ok();
            }
        });
        Self {
            address,
            certificate,
            requests,
        }
    }

    fn client(&self, kind: Kind) -> Client {
        builder(kind)
            .no_proxy()
            .add_root_certificate(self.certificate.clone())
            .resolve(HOST, self.address)
            .build()
            .expect("client")
    }

    fn get(&self, kind: Kind) -> Http {
        let url = format!("https://{HOST}:{}/start", self.address.port());
        Http::prepare(
            self.client(kind),
            Method::GET,
            Url::parse(&url).expect("url"),
        )
    }

    fn asked(&self) -> usize {
        self.requests.lock().expect("requests").len()
    }
}

fn redirect(to: &str) -> String {
    format!(
        "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
}

fn page(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn finish(http: &mut Http) -> (i32, String) {
    http.send(0);
    let status = http.wait(20_000);
    let mut body = Vec::new();
    let mut buffer = [0; 7];
    loop {
        match http.read(&mut buffer, 20_000) {
            n if n > 0 => body.extend_from_slice(&buffer[..n as usize]),
            _ => return (status, String::from_utf8(body).expect("text")),
        }
    }
}

#[test]
fn a_small_buffer_reads_a_whole_https_body_in_order() {
    let server = Server::start(vec![page("a body longer than one read")]);
    let mut http = server.get(Kind::AudioDownload);
    assert_eq!(
        finish(&mut http),
        (READY, "a body longer than one read".into())
    );
}

#[test]
fn a_certificate_the_system_does_not_trust_is_refused() {
    let server = Server::start(vec![page("secret")]);
    let client = builder(Kind::AudioDownload)
        .no_proxy()
        .resolve(HOST, server.address)
        .build()
        .expect("client");
    let url = format!("https://{HOST}:{}/", server.address.port());
    let mut http = Http::prepare(client, Method::GET, Url::parse(&url).expect("url"));
    assert_eq!(finish(&mut http), (CONNECT, String::new()));
    assert_eq!(server.asked(), 0);
}

#[test]
fn a_download_follows_four_redirects_and_refuses_the_fifth() {
    for (redirects, expected) in [(4, READY), (5, REDIRECT)] {
        let mut replies = vec![redirect("/next"); redirects];
        replies.push(page("audio"));
        let server = Server::start(replies);
        assert_eq!(
            finish(&mut server.get(Kind::AudioDownload)).0,
            expected,
            "{redirects}"
        );
    }
}

#[test]
fn a_download_never_leaves_https() {
    let server = Server::start(vec![redirect("http://books.test/next")]);
    let mut http = server.get(Kind::AudioDownload);
    assert_eq!(finish(&mut http).0, REDIRECT);
    let State::Failed(_, reason) = &http.0 else {
        panic!("no reason");
    };
    assert!(!reason.contains(HOST), "{reason}");
}

#[test]
fn an_indexer_or_pdf_redirect_is_returned_and_not_followed() {
    for kind in [Kind::Indexer, Kind::PdfDownload] {
        let server = Server::start(vec![redirect("/next"), page("followed")]);
        let mut http = server.get(kind);
        assert!(http.header("x-api-key", b"secret-key"));
        assert_eq!(finish(&mut http), (READY, String::new()), "{kind:?}");
        assert_eq!(abb_http_status(&http), 302, "{kind:?}");
        assert_eq!(server.asked(), 1, "{kind:?}");
    }
}

#[test]
fn a_cover_redirect_to_a_private_or_plain_address_is_refused() {
    for target in [
        "https://127.0.0.1/a.jpg",
        "https://[::1]/a.jpg",
        "http://books.test/a.jpg",
        "https://169.254.169.254/latest",
    ] {
        let server = Server::start(vec![redirect(target), page("followed")]);
        let mut http = server.get(Kind::Cover);
        assert_eq!(finish(&mut http), (REDIRECT, String::new()), "{target}");
        assert_eq!(server.asked(), 1, "{target}");
    }
}

#[test]
fn a_cover_follows_four_public_redirects_and_refuses_the_fifth() {
    for (redirects, expected) in [(4, READY), (5, REDIRECT)] {
        let mut replies = vec![redirect("/next"); redirects];
        replies.push(page("image"));
        let server = Server::start(replies);
        assert_eq!(
            finish(&mut server.get(Kind::Cover)).0,
            expected,
            "{redirects}"
        );
    }
}

#[test]
fn a_cover_address_is_checked_before_anything_is_sent() {
    for (url, expected) in [
        ("http://example.com/a.jpg", NOT_HTTPS),
        ("https://10.0.0.1/a.jpg", NOT_PUBLIC),
        ("https://", INVALID),
    ] {
        assert_eq!(prepare(6, "GET", url).err(), Some(expected), "{url}");
    }
    let mut local =
        prepare(6, "GET", "https://localhost/a.jpg").expect("a name is not resolved yet");
    assert_eq!(finish(&mut local).0, CONNECT);
}

#[test]
fn a_body_cut_short_fails_after_the_bytes_that_came() {
    let cut = "HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\nabc";
    let server = Server::start(vec![cut.to_string()]);
    let mut http = server.get(Kind::AudioDownload);
    assert_eq!(finish(&mut http), (READY, "abc".into()));
    assert_eq!(http.read(&mut [0; 4], 0), i64::from(FAILED));
}

#[test]
fn a_header_that_cannot_be_sent_is_refused() {
    let mut http = prepare(4, "GET", "http://127.0.0.1/").expect("request");
    assert!(!http.header("x-api-key", b"line\nbreak"));
    assert!(!http.header("bad name", b"value"));
    assert!(http.header("x-api-key", b"key"));
    let State::Preparing { headers, .. } = &http.0 else {
        panic!("sent");
    };
    assert_eq!(format!("{:?}", headers["x-api-key"]), "Sensitive");
}
