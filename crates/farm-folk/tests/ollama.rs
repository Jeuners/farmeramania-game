//! Der Ollama-Client gegen einen Fake: Status, Modellwahl, Vorrang für Gespräche, verfallende Alltags-Anfragen.

use std::time::Duration;

use farm_folk::ollama::{AiStatus, ChatRequest, OllamaClient, Priority};
use serde_json::{json, Value};

mod common;
use common::{behaviour, spawn, wait_until, Behaviour};

fn request(text: &str) -> ChatRequest {
    ChatRequest { messages: vec![("system".into(), "regeln".into()), ("user".into(), text.into())], format: json!("json"), num_predict: 50 }
}

#[test]
fn the_status_turns_ready_when_the_wanted_model_is_installed() {
    let fake = spawn(behaviour(&["gemma3:4b", "llama3.2:3b"], "{}"));
    let client = OllamaClient::new(&fake.url, "gemma3:4b").unwrap();
    assert!(wait_until(5, || client.status() == AiStatus::Ready));
    assert_eq!(client.model().as_deref(), Some("gemma3:4b"));
}

#[test]
fn a_missing_model_is_reported_and_chats_fall_back_without_hanging() {
    let fake = spawn(behaviour(&["llama3.2:3b"], "{}"));
    let client = OllamaClient::new(&fake.url, "gemma3:4b").unwrap();
    assert!(wait_until(5, || client.status() == AiStatus::ModelMissing));
    let reply = client.submit(Priority::Dialog, request("hallo")).recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(reply.is_err());
    assert_eq!(fake.count("/api/chat"), 0, "ohne Modell wird nichts gefragt");
}

#[test]
fn an_unreachable_server_is_reported() {
    let client = OllamaClient::new("http://127.0.0.1:1", "x").unwrap();
    assert!(wait_until(5, || client.status() == AiStatus::Unreachable));
}

#[test]
fn auto_mode_picks_the_preferred_installed_model() {
    let fake = spawn(behaviour(&["qwen3:14b", "llama3.2:3b", "nomic-embed-text:latest"], "{}"));
    let client = OllamaClient::auto(&fake.url).unwrap();
    assert!(wait_until(5, || client.status() == AiStatus::Ready));
    assert_eq!(client.model().as_deref(), Some("llama3.2:3b"));
}

#[test]
fn the_model_is_warmed_up_once_it_is_found() {
    let fake = spawn(behaviour(&["gemma3:4b"], "{}"));
    let client = OllamaClient::new(&fake.url, "gemma3:4b").unwrap();
    assert!(wait_until(5, || client.status() == AiStatus::Ready));
    assert!(wait_until(5, || fake.count("/api/generate") == 1), "ein Aufwärm-Aufruf");
    let body = fake.log.lock().unwrap().iter().find(|(p, _)| p == "/api/generate").unwrap().1.clone();
    assert_eq!(body["model"], "gemma3:4b");
    assert_eq!(body["keep_alive"], "30m");
}

#[test]
fn a_chat_sends_the_messages_and_the_format_to_the_model() {
    let fake = spawn(behaviour(&["gemma3:4b"], "{\"reply\":\"ok\"}"));
    let client = OllamaClient::new(&fake.url, "gemma3:4b").unwrap();
    let schema = json!({"type": "object", "properties": {"reply": {"type": "string"}}});
    let reply = client.submit(Priority::Dialog, ChatRequest { messages: vec![("system".into(), "S".into()), ("user".into(), "<besucher>Hi</besucher>".into())], format: schema.clone(), num_predict: 80 }).recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(reply.unwrap(), "{\"reply\":\"ok\"}");
    let body = fake.chats().remove(0);
    assert_eq!(body["format"], schema);
    assert_eq!(body["messages"][1]["content"], "<besucher>Hi</besucher>");
    assert_eq!(body["think"], false);
    assert_eq!(body["options"]["num_predict"], 80);
}

fn slow(content: &'static str, millis: u64) -> Behaviour {
    Behaviour { models: vec!["m".into()], chat: Box::new(move |_| (content.to_string(), Duration::from_millis(millis))) }
}

#[test]
fn a_dialog_is_served_before_waiting_everyday_requests() {
    let fake = spawn(slow("{}", 250));
    let client = OllamaClient::new(&fake.url, "m").unwrap();
    assert!(wait_until(5, || client.status() == AiStatus::Ready));
    let first = client.submit(Priority::Ambient, request("alltag-1"));
    assert!(wait_until(5, || fake.count("/api/chat") == 1), "der erste läuft schon");
    let second = client.submit(Priority::Ambient, request("alltag-2"));
    let third = client.submit(Priority::Ambient, request("alltag-3"));
    let dialog = client.submit(Priority::Dialog, request("gespraech"));
    for rx in [&first, &dialog, &second, &third] {
        rx.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
    }
    let order: Vec<String> = fake.chats().iter().map(|b| b["messages"][1]["content"].as_str().unwrap().to_string()).collect();
    assert_eq!(order, vec!["alltag-1", "gespraech", "alltag-2", "alltag-3"], "das Gespräch überholt die wartenden");
}

#[test]
fn everyday_requests_that_waited_too_long_are_dropped() {
    let fake = spawn(slow("{}", 300));
    let client = OllamaClient::new(&fake.url, "m").unwrap();
    client.set_ambient_max_age(Duration::from_millis(100));
    assert!(wait_until(5, || client.status() == AiStatus::Ready));
    let first = client.submit(Priority::Ambient, request("alltag-1"));
    assert!(wait_until(5, || fake.count("/api/chat") == 1));
    let stale = client.submit(Priority::Ambient, request("veraltet"));
    first.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
    let outcome = stale.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(outcome, Err("überholt".to_string()));
    assert_eq!(fake.count("/api/chat"), 1, "die überholte Anfrage ging nie ans Modell");
}

#[test]
fn private_networks_only() {
    assert!(OllamaClient::new("http://example.com", "m").is_err());
    assert!(OllamaClient::auto("http://8.8.8.8:11434").is_err());
    let _: Value = Value::Null;
}
