//! HTTP plumbing: requests, responses and a `curl`-backed transport.
//!
//! RustBlox has no TLS implementation of its own and no dependencies, so the actual network
//! call is delegated to the system `curl` binary: it is on every Linux, macOS and Windows 10+
//! machine, it handles TLS, redirects and proxies, and it keeps the Rust side honest (nothing
//! but a request description and a response). Anything that implements [`Transport`] can be
//! plugged in instead — the tests use a mock that never touches the network.

use rustblox_core::{Error, Result};
use std::io::Write;
use std::process::{Command, Stdio};

/// The HTTP methods RustBlox uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// `GET`
    Get,
    /// `POST`
    Post,
    /// `PATCH`
    Patch,
    /// `DELETE`
    Delete,
}

impl Method {
    /// The method as it appears on the request line.
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
        }
    }
}

/// One HTTP request.
#[derive(Clone, Debug)]
pub struct HttpRequest {
    /// The method.
    pub method: Method,
    /// The full URL, including the query string.
    pub url: String,
    /// Extra headers, in order.
    pub headers: Vec<(String, String)>,
    /// The request body, when there is one.
    pub body: Option<String>,
}

impl HttpRequest {
    /// A `GET` request.
    pub fn get(url: impl Into<String>) -> HttpRequest {
        HttpRequest { method: Method::Get, url: url.into(), headers: Vec::new(), body: None }
    }

    /// A `POST` request with a body.
    pub fn post(url: impl Into<String>, body: impl Into<String>) -> HttpRequest {
        HttpRequest {
            method: Method::Post,
            url: url.into(),
            headers: vec![(
                "Content-Type".to_string(),
                "application/json".to_string(),
            )],
            body: Some(body.into()),
        }
    }

    /// Adds a header and returns the request, for chaining.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> HttpRequest {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Whether the request carries a header with this name (case-insensitive).
    pub fn has_header(&self, name: &str) -> bool {
        self.headers.iter().any(|(key, _)| key.eq_ignore_ascii_case(name))
    }
}

/// One HTTP response.
#[derive(Clone, Debug)]
pub struct HttpResponse {
    /// The status code.
    pub status: u16,
    /// The response headers.
    pub headers: Vec<(String, String)>,
    /// The raw body.
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// A header value, matched case-insensitively.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The body decoded as UTF-8 (lossy).
    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// Whether the status is in the 2xx range.
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// Something that can perform an [`HttpRequest`].
pub trait Transport {
    /// Performs the request.
    fn execute(&self, request: &HttpRequest) -> Result<HttpResponse>;
}

/// A [`Transport`] that shells out to `curl`.
#[derive(Clone, Debug)]
pub struct CurlTransport {
    /// The binary to run; defaults to `curl`.
    pub binary: String,
    /// How long a request may take, in seconds.
    pub timeout_seconds: u64,
}

impl Default for CurlTransport {
    fn default() -> Self {
        CurlTransport { binary: "curl".to_string(), timeout_seconds: 60 }
    }
}

impl CurlTransport {
    /// A transport using the `curl` on `PATH`.
    pub fn new() -> CurlTransport {
        CurlTransport::default()
    }

    /// The full command line used for a request, without the request body.
    ///
    /// Exposed for tests and for `rustblox api --dry-run`, which prints what would be run
    /// (never including the body, which may contain a cookie or a DataStore value).
    pub fn command_line(&self, request: &HttpRequest) -> Vec<String> {
        let mut arguments = vec![
            "-sS".to_string(),
            "--location".to_string(),
            "--max-time".to_string(),
            self.timeout_seconds.to_string(),
            "-X".to_string(),
            request.method.as_str().to_string(),
            "--include".to_string(),
        ];
        for (name, value) in &request.headers {
            arguments.push("-H".to_string());
            arguments.push(format!("{}: {}", name, value));
        }
        if request.body.is_some() {
            arguments.push("--data-binary".to_string());
            arguments.push("@-".to_string());
        }
        arguments.push(request.url.clone());
        arguments
    }
}

impl Transport for CurlTransport {
    fn execute(&self, request: &HttpRequest) -> Result<HttpResponse> {
        let mut command = Command::new(&self.binary);
        command.args(self.command_line(request));
        command.stdout(Stdio::piped());
        command.stderr(Stdio::piped());
        if request.body.is_some() {
            command.stdin(Stdio::piped());
        }

        let mut child = command.spawn().map_err(|error| {
            Error::new(format!(
                "could not run `{}`: {} (install curl or use a different transport)",
                self.binary, error
            ))
        })?;

        if let Some(body) = &request.body {
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(body.as_bytes())?;
            }
        }

        let output = child.wait_with_output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(Error::new(format!("curl failed: {}", stderr.trim())));
        }
        parse_response(&output.stdout)
    }
}

/// Splits a `curl --include` style response (status line, headers, blank line, body) into a
/// structured response. Redirect chains produce several header blocks; the last one wins.
pub fn parse_response(bytes: &[u8]) -> Result<HttpResponse> {
    let mut status = 0_u16;
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut cursor = 0_usize;

    loop {
        if !bytes[cursor.min(bytes.len())..].starts_with(b"HTTP/") {
            break;
        }
        let end = match find(&bytes[cursor..], b"\r\n\r\n") {
            Some(relative) => cursor + relative,
            None => return Err(Error::new("http: response headers are not terminated")),
        };
        let block = String::from_utf8_lossy(&bytes[cursor..end]).into_owned();
        headers.clear();
        for (index, line) in block.split("\r\n").enumerate() {
            if index == 0 {
                let mut parts = line.split_whitespace();
                let _version = parts.next();
                status = parts
                    .next()
                    .and_then(|code| code.parse::<u16>().ok())
                    .ok_or_else(|| Error::new(format!("http: bad status line {:?}", line)))?;
                continue;
            }
            if let Some((name, value)) = line.split_once(':') {
                headers.push((name.trim().to_string(), value.trim().to_string()));
            }
        }
        cursor = end + 4;
    }

    if status == 0 {
        return Err(Error::new("http: response did not start with a status line"));
    }
    Ok(HttpResponse { status, headers, body: bytes[cursor.min(bytes.len())..].to_vec() })
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    (0..=haystack.len() - needle.len()).find(|&index| &haystack[index..index + needle.len()] == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_plain_response() {
        let raw = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nX-RateLimit-Remaining: 99\r\n\r\n{\"ok\":true}";
        let response = parse_response(raw).unwrap();
        assert_eq!(response.status, 200);
        assert_eq!(response.header("content-type"), Some("application/json"));
        assert_eq!(response.header("X-RateLimit-Remaining"), Some("99"));
        assert_eq!(response.body_text(), "{\"ok\":true}");
        assert!(response.is_success());
    }

    #[test]
    fn follows_a_redirect_chain_to_the_last_block() {
        let raw = b"HTTP/1.1 302 Found\r\nLocation: https://example.com/next\r\n\r\nHTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\nmoved";
        let response = parse_response(raw).unwrap();
        assert_eq!(response.status, 200);
        assert_eq!(response.header("Content-Type"), Some("text/plain"));
        assert_eq!(response.body_text(), "moved");
    }

    #[test]
    fn keeps_binary_bodies_intact() {
        let mut wire = b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\n\r\n".to_vec();
        wire.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x00, 0xFF]);
        let response = parse_response(&wire).unwrap();
        assert_eq!(response.body, vec![0x89, b'P', b'N', b'G', 0x00, 0xFF]);
    }

    #[test]
    fn rejects_a_response_without_headers() {
        assert!(parse_response(b"just a body").is_err());
    }

    #[test]
    fn command_line_carries_headers_and_reads_the_body_from_stdin() {
        let transport = CurlTransport::new();
        let request = HttpRequest::post("https://apis.roblox.com/x", "{\"a\":1}")
            .header("x-api-key", "secret");
        let arguments = transport.command_line(&request);
        assert!(arguments.contains(&"--data-binary".to_string()));
        assert!(arguments.contains(&"@-".to_string()));
        assert!(arguments.contains(&"-H".to_string()));
        assert!(arguments.contains(&"x-api-key: secret".to_string()));
        assert_eq!(arguments.last(), Some(&"https://apis.roblox.com/x".to_string()));
    }

    #[test]
    fn errors_are_not_successes() {
        let raw = b"HTTP/1.1 403 Forbidden\r\n\r\n";
        let response = parse_response(raw).unwrap();
        assert!(!response.is_success());
        assert_eq!(response.status, 403);
    }
}
