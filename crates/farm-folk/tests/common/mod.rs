//! Fake-Ollama für Tests: beantwortet `/api/tags`, `/api/chat` und `/api/generate`, mit einstellbarer Verzögerung,
//! und merkt sich alle Anfragen. Jede Verbindung läuft in einem eigenen Thread.

#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};

pub struct Fake {
    pub url: String,
    /// (Pfad, Körper) aller bisherigen Anfragen
    pub log: Arc<Mutex<Vec<(String, Value)>>>,
}

impl Fake {
    pub fn chats(&self) -> Vec<Value> {
        self.log.lock().unwrap().iter().filter(|(p, _)| p == "/api/chat").map(|(_, b)| b.clone()).collect()
    }

    pub fn count(&self, path: &str) -> usize {
        self.log.lock().unwrap().iter().filter(|(p, _)| p == path).count()
    }
}

/// Antwort auf `/api/chat`: bekommt den Körper, liefert (Inhalt, Verzögerung).
pub type ChatFn = Box<dyn Fn(&Value) -> (String, Duration) + Send + Sync>;

pub struct Behaviour {
    pub models: Vec<String>,
    pub chat: ChatFn,
}

pub fn behaviour(models: &[&str], content: &str) -> Behaviour {
    let content = content.to_string();
    Behaviour { models: models.iter().map(|m| m.to_string()).collect(), chat: Box::new(move |_| (content.clone(), Duration::ZERO)) }
}

fn read_request(stream: &mut std::net::TcpStream) -> Option<(String, Value)> {
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        data.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&data).to_string();
        let Some(head_end) = text.find("\r\n\r\n") else { continue };
        let length = text[..head_end].lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok())).unwrap_or(0);
        if data.len() >= head_end + 4 + length {
            let path = text.lines().next()?.split_whitespace().nth(1)?.to_string();
            let body = serde_json::from_slice(&data[head_end + 4..head_end + 4 + length]).unwrap_or(Value::Null);
            return Some((path, body));
        }
    }
}

pub fn spawn(behaviour: Behaviour) -> Fake {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let log: Arc<Mutex<Vec<(String, Value)>>> = Arc::new(Mutex::new(Vec::new()));
    let behaviour = Arc::new(behaviour);
    let accept_log = log.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let (log, behaviour) = (accept_log.clone(), behaviour.clone());
            thread::spawn(move || {
                let Some((path, body)) = read_request(&mut stream) else { return };
                log.lock().unwrap().push((path.clone(), body.clone()));
                let payload = match path.as_str() {
                    "/api/tags" => json!({ "models": behaviour.models.iter().map(|m| json!({ "name": m })).collect::<Vec<_>>() }),
                    "/api/chat" => {
                        let (content, delay) = (behaviour.chat)(&body);
                        thread::sleep(delay);
                        json!({ "message": { "role": "assistant", "content": content } })
                    }
                    _ => json!({ "done": true }),
                };
                let text = payload.to_string();
                let head = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", text.len());
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(text.as_bytes());
            });
        }
    });
    Fake { url, log }
}

/// Wartet, bis `check` wahr ist (höchstens `secs` Sekunden).
pub fn wait_until(secs: u64, mut check: impl FnMut() -> bool) -> bool {
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_secs(secs) {
        if check() {
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
    false
}
