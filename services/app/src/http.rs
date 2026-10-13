//! A bounded loopback HTTP host. A reverse proxy owns public TLS; the App
//! handler can also be hosted by a caller without starting this listener.

use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::{Duration, Instant};

use desen_core::base::json::Json;

use crate::{App, MAX_AUTH_BODY_BYTES, MAX_BODY_BYTES};

const MAX_HEADERS: usize = 16 * 1024;
pub const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    pub target: String,
    /// Lowercase unique header names, as required by the HTTP parser.
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
    pub peer: Option<IpAddr>,
}

#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn json(status: u16, value: Json) -> Self {
        let body = value.to_text().into_bytes();
        if body.len() > MAX_RESPONSE_BYTES {
            return Self::error(413, "App response exceeds the size limit");
        }
        Self { status, headers: Vec::new(), body }
    }

    pub fn error(status: u16, message: &str) -> Self {
        Self::json(status, Json::Object(vec![("message".into(), Json::String(message.into()))]))
    }

    pub fn empty(status: u16) -> Self {
        Self { status, headers: Vec::new(), body: Vec::new() }
    }

    pub fn with_header(mut self, name: &str, value: String) -> Self {
        self.headers.push((name.into(), value));
        self
    }

    pub fn write(&self, stream: &mut impl Write) -> io::Result<()> {
        for (name, value) in &self.headers {
            if !token(name) || value.bytes().any(|byte| byte < 0x20 || byte == 0x7f) {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid response header"));
            }
        }
        let reason = match self.status {
            200 => "OK",
            201 => "Created",
            204 => "No Content",
            400 => "Bad Request",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            408 => "Request Timeout",
            409 => "Conflict",
            413 => "Content Too Large",
            415 => "Unsupported Media Type",
            422 => "Unprocessable Content",
            429 => "Too Many Requests",
            431 => "Request Header Fields Too Large",
            503 => "Service Unavailable",
            505 => "HTTP Version Not Supported",
            _ => "Internal Server Error",
        };
        let content_type = self
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map_or("application/json", |(_, value)| value.as_str());
        write!(
            stream,
            "HTTP/1.1 {} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n",
            self.status,
            self.body.len()
        )?;
        for (name, value) in &self.headers {
            if !name.eq_ignore_ascii_case("content-type") {
                write!(stream, "{name}: {value}\r\n")?;
            }
        }
        stream.write_all(b"\r\n")?;
        stream.write_all(&self.body)?;
        stream.flush()
    }
}

pub struct Server {
    listener: TcpListener,
    app: Arc<App>,
}

impl Server {
    pub fn bind(app: App, port: u16) -> io::Result<Self> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))?;
        Ok(Self { listener, app: Arc::new(app) })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    pub fn serve_one(&self) -> io::Result<()> {
        let (stream, _) = self.listener.accept()?;
        serve(&self.app, stream)
    }

    pub fn run(self) -> io::Result<()> {
        let active = Arc::new(AtomicUsize::new(0));
        for stream in self.listener.incoming() {
            let mut stream = stream?;
            if active
                .fetch_update(Ordering::AcqRel, Ordering::Acquire, |count| (count < 16).then_some(count + 1))
                .is_err()
            {
                stream.set_write_timeout(Some(Duration::from_secs(1)))?;
                let _ = Reply::error(503, "App server is busy").write(&mut stream);
                continue;
            }
            let app = self.app.clone();
            let active = active.clone();
            std::thread::spawn(move || {
                let _ = serve(&app, stream);
                active.fetch_sub(1, Ordering::Release);
            });
        }
        Ok(())
    }
}

struct DeadlineReader<'a> {
    stream: &'a TcpStream,
    deadline: Instant,
}

struct DeadlineWriter<'a> {
    stream: &'a mut TcpStream,
    deadline: Instant,
}

impl Write for DeadlineWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let left = self
            .deadline
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "response deadline reached"))?;
        self.stream.set_write_timeout(Some(left))?;
        self.stream.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

impl Read for DeadlineReader<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let left = self
            .deadline
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
            .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "request deadline reached"))?;
        self.stream.set_read_timeout(Some(left))?;
        self.stream.read(bytes)
    }
}

fn serve(app: &App, mut stream: TcpStream) -> io::Result<()> {
    stream.set_write_timeout(Some(REQUEST_TIMEOUT))?;
    let peer = stream.peer_addr()?.ip();
    if !peer.is_loopback() {
        return Reply::error(403, "loopback connection required").write(&mut stream);
    }
    let mut reader =
        BufReader::new(DeadlineReader { stream: &stream, deadline: Instant::now() + REQUEST_TIMEOUT });
    let received = (|| {
        let (mut request, length) = read_head(&mut reader)?;
        request.peer = Some(peer);
        app.preflight(&request)?;
        if length > 0 && request.headers.get("content-type").is_none_or(|value| value != "application/json") {
            return Err(Reply::error(415, "App bodies use application/json"));
        }
        if request.method == "GET" && length != 0 {
            return Err(Reply::error(400, "GET has no request body"));
        }
        request.body = vec![0; length];
        reader.read_exact(&mut request.body).map_err(read_error)?;
        Ok(request)
    })();
    drop(reader);
    let reply = match received {
        Ok(request) => app.handle(&request),
        Err(reply) => reply,
    };
    reply.write(&mut DeadlineWriter { stream: &mut stream, deadline: Instant::now() + REQUEST_TIMEOUT })
}

fn read_head(reader: &mut impl BufRead) -> Result<(Request, usize), Reply> {
    let mut head = Vec::new();
    loop {
        let start = head.len();
        reader
            .by_ref()
            .take((MAX_HEADERS + 1 - start) as u64)
            .read_until(b'\n', &mut head)
            .map_err(read_error)?;
        if head.len() > MAX_HEADERS {
            return Err(Reply::error(431, "request headers are too large"));
        }
        if head.len() == start {
            return Err(Reply::error(400, "request headers ended early"));
        }
        if !head[start..].ends_with(b"\r\n") {
            return Err(Reply::error(400, "HTTP headers require CRLF"));
        }
        if head[start..] == *b"\r\n" {
            break;
        }
    }
    let head = std::str::from_utf8(&head).map_err(|_| Reply::error(400, "invalid HTTP header encoding"))?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (first.next(), first.next(), first.next(), first.next())
    else {
        return Err(Reply::error(400, "invalid request line"));
    };
    if version != "HTTP/1.1" {
        return Err(Reply::error(505, "HTTP/1.1 is required"));
    }
    if !token(method) || target.is_empty() {
        return Err(Reply::error(400, "invalid request line"));
    }
    let mut headers: BTreeMap<String, String> = BTreeMap::new();
    for line in lines.filter(|line| !line.is_empty()) {
        let (name, value) =
            line.split_once(':').ok_or_else(|| Reply::error(400, "invalid request header"))?;
        if !token(name) || value.bytes().any(|byte| byte < 0x20 && byte != b'\t' || byte == 0x7f) {
            return Err(Reply::error(400, "invalid request header"));
        }
        if headers.insert(name.to_ascii_lowercase(), value.trim_matches([' ', '\t']).into()).is_some() {
            return Err(Reply::error(400, "repeated request header"));
        }
    }
    if !headers.contains_key("host")
        || headers.contains_key("transfer-encoding")
        || headers.contains_key("expect")
        || headers.contains_key("upgrade")
    {
        return Err(Reply::error(400, "unsupported HTTP request framing"));
    }
    let length = headers.get("content-length").map_or(Ok(0), |value| {
        if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(Reply::error(400, "invalid content length"));
        }
        value.parse::<usize>().map_err(|_| Reply::error(413, "request body is too large"))
    })?;
    let limit = if target == "/app/v1/login" { MAX_AUTH_BODY_BYTES } else { MAX_BODY_BYTES };
    if length > limit {
        return Err(Reply::error(413, "request body is too large"));
    }
    Ok((
        Request { method: method.into(), target: target.into(), headers, body: Vec::new(), peer: None },
        length,
    ))
}

fn read_error(error: io::Error) -> Reply {
    if matches!(error.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) {
        Reply::error(408, "request deadline reached")
    } else {
        Reply::error(400, "request ended early")
    }
}

fn token(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric()
                || matches!(
                    byte,
                    b'!' | b'#'
                        | b'$'
                        | b'%'
                        | b'&'
                        | b'\''
                        | b'*'
                        | b'+'
                        | b'-'
                        | b'.'
                        | b'^'
                        | b'_'
                        | b'`'
                        | b'|'
                        | b'~'
                )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn binary_download_writes_one_content_type_and_an_attachment() {
        let reply = Reply { status: 200, headers: Vec::new(), body: b"PK\x03\x04".to_vec() }
            .with_header("Content-Type", "application/zip".into())
            .with_header("Content-Disposition", "attachment; filename=\"project.zip\"".into());
        let mut wire = Vec::new();
        assert!(reply.write(&mut wire).is_ok());
        let wire = String::from_utf8_lossy(&wire);
        assert_eq!(wire.matches("Content-Type:").count(), 1);
        assert!(wire.contains("Content-Type: application/zip\r\n"));
        assert!(wire.contains("Content-Disposition: attachment; filename=\"project.zip\"\r\n"));
        assert!(wire.ends_with("\r\n\r\nPK\x03\x04"));
    }

    #[test]
    fn rejects_ambiguous_framing_and_oversized_auth_before_reading_body() {
        for (request, status) in [
            (
                "POST /app/v1/login HTTP/1.1\r\nHost: localhost:8000\r\nContent-Length: 4\r\ncontent-length: 4\r\n\r\n",
                400,
            ),
            (
                "POST /app/v1/login HTTP/1.1\r\nHost: localhost:8000\r\nTransfer-Encoding: chunked\r\n\r\n",
                400,
            ),
            ("POST /app/v1/login HTTP/1.1\r\nHost: localhost:8000\r\nContent-Length: +1\r\n\r\n", 400),
            ("POST /app/v1/login HTTP/1.1\r\nHost: localhost:8000\r\nContent-Length: 4097\r\n\r\n", 413),
            ("GET /app/v1/current-user HTTP/1.1\nHost: localhost:8000\n\n", 400),
            ("GET /app/v1/current-user HTTP/1.1\r\nX-Test: bad\0header\r\nHost: localhost:8000\r\n\r\n", 400),
            ("GET /app/v1/current-user HTTP/1.1\r\n\r\n", 400),
        ] {
            assert_eq!(read_head(&mut Cursor::new(request)).unwrap_err().status, status, "{request:?}");
        }
        let large =
            format!("GET / HTTP/1.1\r\nHost: localhost:8000\r\nX-Large: {}\r\n\r\n", "a".repeat(MAX_HEADERS));
        assert_eq!(read_head(&mut Cursor::new(large)).unwrap_err().status, 431);
    }
}
