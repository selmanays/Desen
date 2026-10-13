//! Platform transport. Loopback HTTP uses the standard library; HTTPS uses
//! the operating system's libcurl, with certificate verification enabled.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use super::{RESPONSE_LIMIT, Request, Response, Transport};

mod tls;

const TIMEOUT: Duration = Duration::from_secs(30);
const HEADER_LIMIT: usize = 64 * 1024;

pub struct Native;

impl Native {
    pub fn new() -> Result<Self, String> {
        Ok(Self)
    }
}

impl Transport for Native {
    fn send(&mut self, request: &Request) -> Result<Response, String> {
        let scheme = request.url.split_once("://").map(|(scheme, _)| scheme).unwrap_or_default();
        if scheme.eq_ignore_ascii_case("http") {
            http(request)
        } else if scheme.eq_ignore_ascii_case("https") {
            tls::send(request)
        } else {
            Err("registry must use HTTPS or loopback HTTP".into())
        }
    }
}

struct TimedStream {
    stream: TcpStream,
    deadline: Instant,
}

impl TimedStream {
    fn remaining(&self) -> std::io::Result<Duration> {
        self.deadline
            .checked_duration_since(Instant::now())
            .filter(|time| !time.is_zero())
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::TimedOut, "registry request timed out"))
    }
}

impl Read for TimedStream {
    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
        self.stream.set_read_timeout(Some(self.remaining()?))?;
        self.stream.read(bytes)
    }
}

impl Write for TimedStream {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.stream.set_write_timeout(Some(self.remaining()?))?;
        self.stream.write(bytes)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.stream.flush()
    }
}

fn http(request: &Request) -> Result<Response, String> {
    let (_, after) = request.url.split_once("://").ok_or("invalid registry URL")?;
    let offset = after.find('/').unwrap_or(after.len());
    let authority = &after[..offset];
    let path = after.get(offset..).filter(|path| !path.is_empty()).unwrap_or("/");
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let end = rest.find(']').ok_or("invalid registry URL")?;
        (&authority[..end + 2], &authority[end + 2..])
    } else if let Some((host, _)) = authority.split_once(':') {
        (host, &authority[host.len()..])
    } else {
        (authority, "")
    };
    let port = if port.is_empty() {
        80
    } else {
        port.strip_prefix(':').and_then(|port| port.parse::<u16>().ok()).ok_or("invalid registry port")?
    };
    let address = if host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    } else if host == "[::1]" {
        IpAddr::V6(Ipv6Addr::LOCALHOST)
    } else {
        return Err("HTTP registry must be loopback".into());
    };
    if path.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return Err("invalid registry URL".into());
    }
    let deadline = Instant::now() + TIMEOUT;
    let stream = TcpStream::connect_timeout(&SocketAddr::new(address, port), TIMEOUT)
        .map_err(|error| error.to_string())?;
    let mut stream = TimedStream { stream, deadline };
    let method = if request.body.is_some() { "POST" } else { "GET" };
    let mut headers = format!(
        "{method} {path} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\nAccept: application/json\r\n"
    );
    if let Some(token) = &request.token {
        if token.bytes().any(|byte| byte <= 0x20 || byte == 0x7f) {
            return Err("invalid registry token".into());
        }
        headers.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    if let Some(body) = &request.body {
        headers.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n", body.len()));
    }
    headers.push_str("\r\n");
    stream.write_all(headers.as_bytes()).map_err(|error| error.to_string())?;
    if let Some(body) = &request.body {
        stream.write_all(body.as_bytes()).map_err(|error| error.to_string())?;
    }
    read_response(BufReader::new(stream))
}

fn bounded_line(reader: &mut impl BufRead, remaining: &mut usize) -> Result<Vec<u8>, String> {
    let mut line = Vec::new();
    let read =
        reader.take(*remaining as u64 + 1).read_until(b'\n', &mut line).map_err(|error| error.to_string())?;
    if read > *remaining || !line.ends_with(b"\r\n") {
        return Err("invalid or oversized registry response headers".into());
    }
    *remaining -= read;
    line.truncate(line.len() - 2);
    Ok(line)
}

fn read_response(mut reader: impl BufRead) -> Result<Response, String> {
    let mut budget = HEADER_LIMIT;
    let (status, length, chunked) = loop {
        let line = bounded_line(&mut reader, &mut budget)?;
        let line = std::str::from_utf8(&line).map_err(|_| "invalid HTTP status")?;
        let mut parts = line.splitn(3, ' ');
        if !matches!(parts.next(), Some("HTTP/1.0" | "HTTP/1.1")) {
            return Err("invalid HTTP status".into());
        }
        let status = parts
            .next()
            .and_then(|status| status.parse::<u16>().ok())
            .filter(|status| (100..=599).contains(status))
            .ok_or("invalid HTTP status")?;
        let mut length = None;
        let mut chunked = false;
        loop {
            let line = bounded_line(&mut reader, &mut budget)?;
            if line.is_empty() {
                break;
            }
            let text = std::str::from_utf8(&line).map_err(|_| "invalid HTTP response header")?;
            let (name, value) = text.split_once(':').ok_or("invalid HTTP response header")?;
            if name.is_empty() || !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-') {
                return Err("invalid HTTP response header".into());
            }
            let value = value.trim();
            if name.eq_ignore_ascii_case("content-length") {
                if length.is_some() {
                    return Err("repeated registry content length".into());
                }
                let parsed = value.parse::<usize>().map_err(|_| "invalid registry content length")?;
                if parsed > RESPONSE_LIMIT {
                    return Err("registry response too large".into());
                }
                length = Some(parsed);
            } else if name.eq_ignore_ascii_case("transfer-encoding") {
                if chunked || !value.eq_ignore_ascii_case("chunked") {
                    return Err("unsupported registry transfer encoding".into());
                }
                chunked = true;
            } else if name.eq_ignore_ascii_case("content-encoding") && !value.eq_ignore_ascii_case("identity")
            {
                return Err("unsupported registry content encoding".into());
            }
        }
        if status >= 200 {
            break (status, length, chunked);
        }
        if status == 101 {
            return Err("registry protocol upgrades are not allowed".into());
        }
    };
    if (300..400).contains(&status) {
        return Err("registry redirects are not allowed".into());
    }
    if chunked && length.is_some() {
        return Err("ambiguous registry response length".into());
    }
    let mut body = Vec::new();
    if chunked {
        loop {
            let mut chunk_budget = HEADER_LIMIT;
            let line = bounded_line(&mut reader, &mut chunk_budget)?;
            let size = std::str::from_utf8(&line)
                .map_err(|_| "invalid registry chunk")?
                .split(';')
                .next()
                .unwrap_or_default();
            if size.is_empty() || !size.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err("invalid registry chunk".into());
            }
            let size = usize::from_str_radix(size, 16).map_err(|_| "registry response too large")?;
            if size > RESPONSE_LIMIT - body.len() {
                return Err("registry response too large".into());
            }
            if size == 0 {
                while !bounded_line(&mut reader, &mut budget)?.is_empty() {}
                break;
            }
            let mut chunk = reader.by_ref().take(size as u64);
            let read = chunk.read_to_end(&mut body).map_err(|error| error.to_string())?;
            if read != size {
                return Err("truncated registry response".into());
            }
            let mut crlf = [0; 2];
            reader.read_exact(&mut crlf).map_err(|error| error.to_string())?;
            if crlf != *b"\r\n" {
                return Err("invalid registry chunk terminator".into());
            }
        }
    } else if let Some(length) = length {
        let read = reader.take(length as u64).read_to_end(&mut body).map_err(|error| error.to_string())?;
        if read != length {
            return Err("truncated registry response".into());
        }
    } else {
        reader.take(RESPONSE_LIMIT as u64 + 1).read_to_end(&mut body).map_err(|error| error.to_string())?;
        if body.len() > RESPONSE_LIMIT {
            return Err("registry response too large".into());
        }
    }
    Ok(Response { status, body })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn bounded_http_reader_rejects_redirects_oversize_and_ambiguous_framing() {
        for response in [
            "HTTP/1.1 302 Found\r\nLocation: https://other.example/\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: 268435457\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nTransfer-Encoding: chunked\r\n\r\n",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n10000001\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\n{}",
        ] {
            assert!(read_response(std::io::Cursor::new(response.as_bytes())).is_err());
        }
        let response = read_response(std::io::Cursor::new(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n{}\r\n0\r\n\r\n",
        ))
        .unwrap();
        assert_eq!(response.body, b"{}");
        let response = read_response(std::io::Cursor::new(
            b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}",
        ))
        .unwrap();
        assert_eq!(response.status, 200);
    }
}
