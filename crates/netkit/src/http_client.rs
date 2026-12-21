//! HTTP/1.1 client pieces shared by HTTP Benchmark and Speed Test: URL
//! parsing, TLS (rustls with ring and the bundled Mozilla roots) and
//! connection setup on top of hyper.

use std::net::SocketAddr;
use std::sync::Arc;

use hyper::Uri;
use hyper::body::Body;
use hyper::client::conn::http1::{self, SendRequest};
use hyper_util::rt::TokioIo;
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_util::sync::CancellationToken;

use crate::{Error, Result};

/// A parsed `http://` or `https://` URL.
#[derive(Debug, Clone)]
pub struct HttpUrl {
    pub https: bool,
    /// Without brackets for IPv6 literals.
    pub host: String,
    pub port: u16,
    /// `host[:port]` without user info, for the Host header.
    pub authority: String,
    /// Path and query, at least `/`.
    pub path: String,
    /// The URL without `user:password@`, safe to show and store.
    pub display: String,
}

fn invalid(msg: impl Into<String>) -> Error {
    Error::InvalidParams(msg.into())
}

/// Parses a URL; a missing scheme means `http://`.
pub fn parse_url(raw: &str) -> Result<HttpUrl> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(invalid("URL is empty"));
    }
    let with_scheme = if raw.contains("://") {
        raw.to_string()
    } else {
        format!("http://{raw}")
    };
    let uri: Uri = with_scheme
        .parse()
        .map_err(|_| invalid(format!("invalid URL: {raw}")))?;
    let https = match uri.scheme_str() {
        Some("http") => false,
        Some("https") => true,
        _ => return Err(invalid("URL must start with http:// or https://")),
    };
    let host = uri
        .host()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| invalid(format!("URL has no host: {raw}")))?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();
    let port = uri.port_u16().unwrap_or(if https { 443 } else { 80 });
    let authority = uri
        .authority()
        .map(|a| a.as_str().rsplit('@').next().unwrap_or_default().to_string())
        .unwrap_or_else(|| host.clone());
    let path = uri.path_and_query().map(|pq| pq.as_str()).unwrap_or("/").to_string();
    let path = if path.is_empty() { "/".into() } else { path };
    // Without user:password@, so credentials never reach results or exports.
    let display = format!("{}://{authority}{path}", if https { "https" } else { "http" });
    Ok(HttpUrl {
        https,
        host,
        port,
        authority,
        path,
        display,
    })
}

#[derive(Debug)]
struct NoVerify(Arc<rustls::crypto::CryptoProvider>);

impl rustls::client::danger::ServerCertVerifier for NoVerify {
    fn verify_server_cert(
        &self,
        _end_entity: &rustls::pki_types::CertificateDer<'_>,
        _intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> std::result::Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

fn tls_connector(insecure: bool) -> Result<TlsConnector> {
    // ring keeps the build free of cmake/NASM on every target; the missing
    // post-quantum key exchange does not matter for these measurements.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let builder = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| Error::Other(e.to_string()))?;
    let mut config = if insecure {
        builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(NoVerify(provider)))
            .with_no_client_auth()
    } else {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        builder.with_root_certificates(roots).with_no_client_auth()
    };
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(TlsConnector::from(Arc::new(config)))
}

/// TLS settings for one host.
pub struct Tls {
    connector: TlsConnector,
    name: ServerName<'static>,
}

impl Tls {
    /// `insecure` skips certificate checks (self-signed test servers).
    pub fn new(host: &str, insecure: bool) -> Result<Self> {
        let name =
            ServerName::try_from(host.to_string()).map_err(|_| invalid(format!("invalid TLS host name: {host}")))?;
        Ok(Self {
            connector: tls_connector(insecure)?,
            name,
        })
    }
}

async fn handshake<S, B>(stream: S, stop: &CancellationToken) -> std::result::Result<SendRequest<B>, String>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    B: Body + Send + 'static,
    B::Data: Send,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let (sender, conn) = http1::handshake(TokioIo::new(stream))
        .await
        .map_err(|e| e.to_string())?;
    let stop = stop.clone();
    tokio::spawn(async move {
        tokio::select! {
            _ = conn => {}
            _ = stop.cancelled() => {}
        }
    });
    Ok(sender)
}

/// Opens one HTTP/1.1 connection. The connection task ends when `stop` fires
/// or the returned sender is dropped.
pub async fn connect<B>(
    addr: SocketAddr,
    tls: Option<&Tls>,
    stop: &CancellationToken,
) -> std::result::Result<SendRequest<B>, String>
where
    B: Body + Send + 'static,
    B::Data: Send,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let tcp = TcpStream::connect(addr).await.map_err(|e| e.to_string())?;
    let _ = tcp.set_nodelay(true);
    match tls {
        Some(tls) => {
            let stream = tls
                .connector
                .connect(tls.name.clone(), tcp)
                .await
                .map_err(|e| format!("TLS: {e}"))?;
            handshake(stream, stop).await
        }
        None => handshake(tcp, stop).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_urls() {
        let u = parse_url("example.com").unwrap();
        assert!(!u.https);
        assert_eq!((u.host.as_str(), u.port, u.path.as_str()), ("example.com", 80, "/"));

        let u = parse_url("https://user:pw@example.com:8443/api?q=1").unwrap();
        assert!(u.https);
        assert_eq!(u.port, 8443);
        assert_eq!(u.authority, "example.com:8443");
        assert_eq!(u.path, "/api?q=1");
        assert_eq!(u.display, "https://example.com:8443/api?q=1");

        let u = parse_url("https://[::1]/").unwrap();
        assert_eq!((u.host.as_str(), u.port), ("::1", 443));

        assert!(parse_url("ftp://example.com").is_err());
        assert!(parse_url("  ").is_err());
    }
}
