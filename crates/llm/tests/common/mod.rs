//! Minimal std-only mock HTTP server for deterministic LLM client tests.
//!
//! Serves canned bodies per path (`/api/version`, `/api/ps`, `/api/chat`) and
//! records every request (method, path, body).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

/// A recorded HTTP request.
#[derive(Debug, Clone)]
pub struct RawRequest {
    pub method: String,
    pub path: String,
    pub body: String,
}

/// The mock server plus access to recorded requests.
pub struct MockServer {
    pub addr: std::net::SocketAddr,
    requests: Arc<Mutex<Vec<RawRequest>>>,
}

impl MockServer {
    /// All requests recorded so far, in arrival order.
    pub fn requests(&self) -> Vec<RawRequest> {
        self.requests.lock().unwrap().clone()
    }
}

/// Spawn a mock server. `version_body` is served at `/api/version`,
/// `ps_body` at `/api/ps`, and `chat_bodies` are served in order at
/// `/api/chat` (the last one is repeated once the queue is exhausted).
pub fn spawn_mock(version_body: String, ps_body: String, chat_bodies: Vec<String>) -> MockServer {
    spawn_mock_with_embed(version_body, ps_body, chat_bodies, Vec::new())
}

/// Like [`spawn_mock`], and `embed_bodies` are served in order at `/api/embed`
/// (`@500@` prefix = HTTP 500, as for chat).
pub fn spawn_mock_with_embed(
    version_body: String,
    ps_body: String,
    chat_bodies: Vec<String>,
    embed_bodies: Vec<String>,
) -> MockServer {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock listener");
    let addr = listener.local_addr().expect("mock listener addr");
    let requests: Arc<Mutex<Vec<RawRequest>>> = Arc::new(Mutex::new(Vec::new()));
    let chat_queue: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(chat_bodies));
    let embed_queue: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(embed_bodies));
    let req_seen = Arc::clone(&requests);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { break };
            let Some(req) = read_request(&stream) else {
                continue;
            };
            req_seen.lock().unwrap().push(req.clone());
            let body = respond(&req, &version_body, &ps_body, &chat_queue, &embed_queue);
            // A chat body starting with `@500@` is served as HTTP 500 (rest = body).
            // A chat body of `@DROP@` closes the connection without any response.
            if body == "@DROP@" {
                continue;
            }
            let (status, body) = match body.strip_prefix("@500@") {
                Some(rest) => ("500 Internal Server Error", rest.to_string()),
                None => ("200 OK", body),
            };
            if write_response(&stream, status, &body).is_err() {
                break;
            }
        }
    });
    MockServer { addr, requests }
}

fn respond(
    req: &RawRequest,
    version_body: &str,
    ps_body: &str,
    chat_queue: &Arc<Mutex<Vec<String>>>,
    embed_queue: &Arc<Mutex<Vec<String>>>,
) -> String {
    match req.path.as_str() {
        "/api/version" => version_body.to_string(),
        "/api/ps" => ps_body.to_string(),
        "/api/chat" => {
            let mut q = chat_queue.lock().unwrap();
            match q.first() {
                Some(b) => {
                    let b = b.clone();
                    q.remove(0);
                    b
                }
                None => q
                    .last()
                    .cloned()
                    .unwrap_or_else(|| "{\"error\":\"mock\"}".to_string()),
            }
        }
        "/api/embed" => {
            let mut q = embed_queue.lock().unwrap();
            if q.is_empty() {
                "{\"error\":\"mock\"}".to_string()
            } else {
                q.remove(0)
            }
        }
        _ => "{}".to_string(),
    }
}

fn read_request(stream: &TcpStream) -> Option<RawRequest> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).ok()? == 0 {
        return None;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    let mut content_length: usize = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            break;
        }
        let t = line.trim();
        if t.is_empty() {
            break;
        }
        if let Some(v) = t.to_ascii_lowercase().strip_prefix("content-length:") {
            content_length = v.trim().parse::<usize>().ok()?;
        }
    }
    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body).ok()?;
    }
    Some(RawRequest {
        method,
        path,
        body: String::from_utf8_lossy(&body).to_string(),
    })
}

fn write_response(mut stream: &TcpStream, status: &str, body: &str) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())
}
