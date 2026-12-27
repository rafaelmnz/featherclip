use std::{
    io::{Read, Write},
    net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs},
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};
use url::{Host, Url};

const MAX_HEADERS: usize = 24 * 1024;

/// GET over HTTP(S) to public addresses only, following up to 3 redirects, each hop re-validated.
pub fn get(
    url: Url,
    body_limit: usize,
    total: Duration,
    allowed: &dyn Fn(&Url) -> bool,
) -> Option<(Url, Vec<u8>)> {
    get_as(url, body_limit, total, allowed, "FeatherClip Link Preview")
}

/// Like `get`, with another User-Agent (generic: never anything about the user).
pub fn get_as(
    mut url: Url,
    body_limit: usize,
    total: Duration,
    allowed: &dyn Fn(&Url) -> bool,
    agent: &str,
) -> Option<(Url, Vec<u8>)> {
    // Follow redirects ourselves to validate the address before every connection.
    let deadline = Instant::now().checked_add(total)?;
    for _ in 0..4 {
        let mut bytes = download(&url, body_limit.checked_add(MAX_HEADERS)?, deadline, allowed, agent)?;
        let (status, headers, body_start) = response(&bytes)?;
        let lines = headers.lines().skip(1);
        match status {
            200..=299 if bytes.len() - body_start <= body_limit => {
                // A connection closed early (servers often skip TLS close_notify, so an
                // unexpected end is accepted) must not pass a cut-off body as complete.
                let length = lines
                    .filter_map(|line| line.split_once(':'))
                    .find(|(header, _)| header.eq_ignore_ascii_case("content-length"))
                    .and_then(|(_, value)| value.trim().parse::<usize>().ok());
                if length.is_some_and(|length| bytes.len() - body_start < length) {
                    return None;
                }
                bytes.drain(..body_start);
                return Some((url, bytes));
            }
            301 | 302 | 303 | 307 | 308 => {
                let location = lines
                    .filter_map(|line| line.split_once(':'))
                    .find(|(header, _)| header.eq_ignore_ascii_case("location"))?
                    .1
                    .trim();
                let next = url.join(location).ok()?;
                // Never from HTTPS down to plain HTTP.
                if url.scheme() == "https" && next.scheme() != "https" {
                    return None;
                }
                url = next;
            }
            _ => return None,
        }
    }
    None
}

fn response(bytes: &[u8]) -> Option<(u16, std::borrow::Cow<'_, str>, usize)> {
    let mut start = 0;
    loop {
        let end = start
            + bytes[start..]
                .windows(4)
                .position(|bytes| bytes == b"\r\n\r\n")?;
        if end > MAX_HEADERS {
            return None;
        }
        let headers = String::from_utf8_lossy(&bytes[start..end]);
        let status = headers
            .lines()
            .next()?
            .split_ascii_whitespace()
            .nth(1)?
            .parse::<u16>()
            .ok()?;
        start = end + 4;
        if !(100..200).contains(&status) {
            return Some((status, headers, start));
        }
    }
}

struct TimedSocket {
    stream: TcpStream,
    deadline: Instant,
}

impl TimedSocket {
    fn timeout(&self) -> std::io::Result<Duration> {
        self.deadline.checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .map(|left| left.min(Duration::from_secs(2)))
            .ok_or_else(|| std::io::ErrorKind::TimedOut.into())
    }
}

impl Read for TimedSocket {
    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
        self.stream.set_read_timeout(Some(self.timeout()?))?;
        self.stream.read(bytes)
    }
}

impl Write for TimedSocket {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.stream.set_write_timeout(Some(self.timeout()?))?;
        self.stream.write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.stream.flush()
    }
}

/// Single-label names ("router", "nas") and local-only suffixes.
fn local_name(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    !host.contains('.')
        || [".local", ".lan", ".home", ".internal", ".intranet", ".corp", ".localhost", ".home.arpa"]
            .iter()
            .any(|suffix| host.ends_with(suffix))
}

fn download(
    url: &Url,
    limit: usize,
    deadline: Instant,
    allowed: &dyn Fn(&Url) -> bool,
    agent: &str,
) -> Option<Vec<u8>> {
    // Check every request, including redirects and images referenced by the page.
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || !allowed(url)
    {
        return None;
    }
    let port = url.port_or_known_default()?;
    // Only web ports: never speak HTTP to SMTP, Redis, etc. on a public host.
    if !matches!(port, 80 | 443) {
        return None;
    }
    let address = match url.host()? {
        // Names that only exist on a local network are not even looked up: the lookup
        // itself (mDNS, the router's DNS) would announce the address.
        Host::Domain(host) if local_name(host) => return None,
        Host::Domain(host) => (host, port)
            .to_socket_addrs()
            .ok()?
            .filter(|socket| public_ip(socket.ip()))
            .min_by_key(|socket| socket.is_ipv6())?,
        Host::Ipv4(ip) if public_ip(ip.into()) => SocketAddr::new(ip.into(), port),
        Host::Ipv6(ip) if public_ip(ip.into()) => SocketAddr::new(ip.into(), port),
        _ => return None,
    };
    // Connect to the validated address only (no proxy, no second lookup); TLS still verifies the hostname.
    let remaining = deadline.checked_duration_since(Instant::now())?;
    let stream = TimedSocket {
        stream: TcpStream::connect_timeout(&address, remaining.min(Duration::from_secs(2))).ok()?,
        deadline,
    };
    let host = url.host_str()?.trim_start_matches('[').trim_end_matches(']').to_owned();
    let mut target = url.path().to_owned();
    if let Some(query) = url.query() {
        target.push('?');
        target.push_str(query);
    }
    let host_header = match url.port() {
        Some(port) => format!("{}:{port}", url.host_str()?),
        None => url.host_str()?.to_owned(),
    };
    // HTTP/1.0 keeps the body close-delimited (no chunked encoding to decode).
    let request = format!(
        "GET {target} HTTP/1.0\r\nHost: {host_header}\r\nUser-Agent: {agent}\r\nAccept: */*\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n"
    );
    let mut bytes = Vec::new();
    let mut read_all = |reader: &mut dyn Read| -> Option<()> {
        let mut buffer = [0u8; 16 * 1024];
        loop {
            if Instant::now() > deadline {
                return None;
            }
            match reader.read(&mut buffer) {
                Ok(0) => return Some(()),
                Ok(count) => {
                    bytes.extend_from_slice(&buffer[..count]);
                    if bytes.len() > limit {
                        return None;
                    }
                }
                // Servers often close TLS without close_notify; treat it as end of body.
                Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => return Some(()),
                Err(_) => return None,
            }
        }
    };
    if url.scheme() == "https" {
        let name = rustls::pki_types::ServerName::try_from(host).ok()?;
        let connection = rustls::ClientConnection::new(TLS.clone(), name).ok()?;
        let mut tls = rustls::StreamOwned::new(connection, stream);
        tls.write_all(request.as_bytes()).ok()?;
        read_all(&mut tls)?;
    } else {
        let mut plain = stream;
        plain.write_all(request.as_bytes()).ok()?;
        read_all(&mut plain)?;
    }
    Some(bytes)
}

static TLS: LazyLock<Arc<rustls::ClientConfig>> = LazyLock::new(|| {
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    // rustls marks its ring provider deprecated only for lacking post-quantum key exchange; the
    // alternative, aws-lc-rs, would add a second C crypto library to every platform's build.
    #[expect(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Arc::new(
        rustls::ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
            .expect("TLS 1.2 and 1.3 are supported")
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
});

pub fn public_ip(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !ip.is_private()
                && !ip.is_loopback()
                && !ip.is_link_local()
                && !ip.is_documentation()
                && a != 0
                && a < 224
                && !matches!(
                    (a, b, c),
                    (100, 64..=127, _)
                        | (192, 0, 0)
                        | (192, 88, 99)
                        | (198, 18..=19, _)
                        // AS112 and AMT anycast (RFC 7534, 7535, 7450).
                        | (192, 31, 196)
                        | (192, 52, 193)
                        | (192, 175, 48)
                )
        }
        IpAddr::V6(ip) => {
            let [a, b, ..] = ip.segments();
            a & 0xe000 == 0x2000
                && a != 0x2002
                && a != 0x3fff
                && !(a == 0x2001 && (b < 0x200 || b == 0xdb8))
                // AS112 for IPv6 (RFC 7534).
                && !(a == 0x2620 && b == 0x4f && ip.segments()[2] == 0x8000)
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn special_purpose_ranges_are_not_public() {
        for ip in ["192.31.196.1", "192.52.193.9", "192.175.48.6", "2620:4f:8000::1", "100.64.0.1", "::ffff:10.0.0.1"] {
            assert!(!public_ip(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["93.184.216.34", "2606:4700::1111"] {
            assert!(public_ip(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn local_names_are_never_looked_up() {
        for host in ["router", "nas.local", "printer.lan", "fritz.box.home.arpa", "intranet.corp", "LOCALHOST", "a.local."] {
            assert!(local_name(host), "{host}");
        }
        for host in ["example.com", "github.com", "news.bbc.co.uk", "localdomain.org"] {
            assert!(!local_name(host), "{host}");
        }
    }
}
