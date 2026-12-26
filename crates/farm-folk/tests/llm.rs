//! Ollama-Gehirn gegen einen Fake-HTTP-Server; Antworten werden streng geprüft.

use std::thread;
use std::time::{Duration, Instant};

mod common;

use farm_folk::agent::{Activity, Role};
use farm_folk::brain::{Brain, Choice, Intent, Observation, Tag, TrainInfo};
use farm_folk::llm::{build_prompt, parse_reply, validate_base_url, OllamaClient};
use farm_folk::train::TrainState;

fn obs() -> Observation {
    Observation {
        time: 0.0,
        name: "Jonas".into(),
        role: Role::Farmer,
        persona: "praktisch veranlagt".into(),
        activity: Activity::Idle,
        pos: (1.0, 1.0),
        places: vec![],
        train: TrainInfo { state: TrainState::Running },
        nearby: vec![(2, "Mara".into(), 1.5)],
        recent: vec!["geerntet".into()],
        choices: vec![
            Choice { id: "harvest@field_1".into(), intent: Intent::Wander, text: "Feld ernten".into(), tag: Tag::Harvest },
            Choice { id: "rest@bench_1".into(), intent: Intent::Wander, text: "auf der Bank ruhen".into(), tag: Tag::Rest },
        ],
    }
}

fn fake_ollama(content: &'static str) -> String {
    common::spawn(common::behaviour(&["test"], content)).url
}

fn wait_for(brain: &mut dyn Brain, o: &Observation) -> Option<farm_folk::brain::Decision> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if let Some(d) = brain.decide(o) {
            return Some(d);
        }
        thread::sleep(Duration::from_millis(20));
    }
    None
}

#[test]
fn prompt_lists_every_choice_id() {
    let p = build_prompt(&obs());
    assert!(p.contains("harvest@field_1") && p.contains("rest@bench_1") && p.contains("Mara"));
}

#[test]
fn a_valid_reply_becomes_a_decision_with_a_clean_sentence() {
    let d = parse_reply("Hier: {\"choice\":\"rest@bench_1\",\"say\":\"  Ach, \\nschön hier!  \"}", &obs());
    assert_eq!(d.choice, "rest@bench_1");
    assert_eq!(d.say.as_deref(), Some("Ach, schön hier!"));
}

#[test]
fn invented_or_broken_replies_yield_an_empty_choice() {
    for reply in ["{\"choice\":\"fly@moon\"}", "kein json", "{\"choice\": 5}", "} {", ""] {
        assert_eq!(parse_reply(reply, &obs()).choice, "", "{reply}");
    }
}

#[test]
fn overlong_sentences_are_cut() {
    let long = "x".repeat(500);
    let d = parse_reply(&format!("{{\"choice\":\"rest@bench_1\",\"say\":\"{long}\"}}"), &obs());
    assert!(d.say.unwrap().chars().count() <= 70);
}

#[test]
fn the_brain_answers_none_while_waiting_then_the_models_choice() {
    let url = fake_ollama("{\"choice\":\"harvest@field_1\",\"say\":\"Auf geht's\"}");
    let mut brain = OllamaClient::new(&url, "test").unwrap().brain();
    let o = obs();
    assert!(brain.decide(&o).is_none(), "erste Frage startet nur die Anfrage");
    let d = wait_for(&mut brain, &o).expect("Antwort");
    assert_eq!(d.choice, "harvest@field_1");
    assert_eq!(d.say.as_deref(), Some("Auf geht's"));
}

#[test]
fn an_unreachable_service_falls_back_instead_of_hanging() {
    let mut brain = OllamaClient::new("http://127.0.0.1:1", "test").unwrap().brain();
    let o = obs();
    let d = wait_for(&mut brain, &o).expect("Rückfall");
    assert_eq!(d.choice, "");
}

#[test]
fn local_and_private_network_hosts_are_allowed() {
    for url in [
        "http://127.0.0.1:11434",
        "http://localhost:11434/",
        "http://[::1]:11434",
        "http://spielrechner:11434",
        "http://spielrechner.local:11434",
        "http://mini.tail0f2cb2.ts.net:11434",
        "http://100.64.0.10:11434",
        "http://192.168.0.10:11434",
        "http://10.1.2.3:11434",
        "http://172.20.0.5:11434",
        "https://spielrechner:11434",
    ] {
        assert!(validate_base_url(url).is_ok(), "{url} sollte erlaubt sein: {:?}", validate_base_url(url));
    }
}

#[test]
fn public_hosts_and_odd_urls_are_refused() {
    for url in [
        "http://example.com:11434",
        "http://8.8.8.8:11434",
        "http://172.32.0.1:11434",
        "http://100.128.0.1:11434",
        "http://api.openai.com",
        "ftp://127.0.0.1",
        "http://user:pw@127.0.0.1:11434",
        "http://",
        "127.0.0.1:11434",
        "",
    ] {
        assert!(validate_base_url(url).is_err(), "{url} sollte abgelehnt werden");
    }
    assert!(OllamaClient::new("http://example.com", "m").is_err());
}
