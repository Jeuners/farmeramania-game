//! Lokales LLM (Ollama) als Gehirn. Das Modell sieht nur die Beobachtung und wählt eine angebotene Kennung;
//! alles andere (ungültige Antwort, Zeitüberschreitung, Dienst aus) fällt aufs regelbasierte Gehirn zurück.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use serde_json::{json, Value};

use crate::brain::{Brain, Decision, Observation};
use crate::ollama::{AiStatus, ChatRequest, Priority, Reply};

/// Standardmodell, wenn `FARM_OLLAMA_MODEL` fehlt.
pub const DEFAULT_MODEL: &str = "gemma3:4b";
/// Länge einer Alltags-Antwort in Tokens.
const AMBIENT_TOKENS: u32 = 120;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_SAY_CHARS: usize = 70;
const MAX_REPLY_CHARS: usize = 4_000;
const SYSTEM_PROMPT: &str = "Du steuerst eine kleine Figur auf einer Modelleisenbahn-Farm. \
Wähle genau eine der angebotenen Aktionen und antworte NUR mit JSON: {\"choice\": \"<Kennung>\", \"say\": \"<optional ein kurzer Satz>\"}. \
Erfinde keine Kennungen. Bleibe in der Rolle, höchstens ein kurzer deutscher Satz.";

/// Nur lokale und private Netze: Die Figuren-KI soll nie an einen öffentlichen Dienst gehen.
/// Erlaubt sind Loopback, einfache Rechnernamen (`spielrechner`), `.local`, `.ts.net`, 10/8, 172.16/12, 192.168/16,
/// 100.64/10 (Tailscale), 169.254/16 sowie IPv6 ::1, fc00::/7 und fe80::/10. Keine Zugangsdaten in der URL.
pub fn validate_base_url(url: &str) -> Result<(), String> {
    let rest = url.strip_prefix("http://").or_else(|| url.strip_prefix("https://")).ok_or("Adresse muss mit http:// oder https:// beginnen")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() {
        return Err("Adresse ohne Rechner".to_string());
    }
    if authority.contains('@') {
        return Err("Zugangsdaten in der Adresse sind nicht erlaubt".to_string());
    }
    let host = if let Some(inner) = authority.strip_prefix('[') {
        inner.split(']').next().unwrap_or_default().to_string()
    } else {
        authority.rsplit_once(':').filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit())).map_or(authority, |(h, _)| h).to_string()
    };
    if is_private_host(&host.to_ascii_lowercase()) {
        Ok(())
    } else {
        Err(format!("{host} liegt nicht im lokalen oder privaten Netz"))
    }
}

fn is_private_host(host: &str) -> bool {
    if host.is_empty() {
        return false;
    }
    if let Ok(v4) = host.parse::<std::net::Ipv4Addr>() {
        let o = v4.octets();
        return v4.is_loopback() || o[0] == 10 || (o[0] == 172 && (16..=31).contains(&o[1])) || (o[0] == 192 && o[1] == 168) || (o[0] == 100 && (64..=127).contains(&o[1])) || (o[0] == 169 && o[1] == 254);
    }
    if let Ok(v6) = host.parse::<std::net::Ipv6Addr>() {
        let first = v6.segments()[0];
        return v6.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80;
    }
    host == "localhost" || host.ends_with(".local") || host.ends_with(".ts.net") || !host.contains('.')
}

/// Der Text, den das Modell als Nutzernachricht bekommt.
pub fn build_prompt(obs: &Observation) -> String {
    let mut p = format!("Du bist {} ({}). {}\n", obs.name, obs.role.label(), obs.persona);
    p.push_str(&format!("Gerade: {}.\n{}\n", obs.activity.label(), obs.train.describe()));
    if !obs.nearby.is_empty() {
        let names: Vec<String> = obs.nearby.iter().map(|(_, n, d)| format!("{n} ({d:.1} entfernt)")).collect();
        p.push_str(&format!("In der Nähe: {}.\n", names.join(", ")));
    }
    if !obs.recent.is_empty() {
        p.push_str(&format!("Zuletzt: {}.\n", obs.recent.join("; ")));
    }
    p.push_str("Mögliche Aktionen:\n");
    for c in &obs.choices {
        p.push_str(&format!("- {}: {}\n", c.id, c.text));
    }
    p
}

fn clean_say(s: &str) -> Option<String> {
    let cleaned: String = s.chars().filter(|c| !c.is_control()).take(MAX_SAY_CHARS).collect();
    let cleaned = cleaned.trim().to_string();
    (!cleaned.is_empty()).then_some(cleaned)
}

/// Liest die Antwort streng: das erste JSON-Objekt, `choice` muss eine angebotene Kennung sein.
/// Ungültiges ergibt eine Entscheidung mit leerer Kennung (die Engine nimmt dann das regelbasierte Gehirn).
pub fn parse_reply(reply: &str, obs: &Observation) -> Decision {
    let invalid = Decision { choice: String::new(), say: None };
    if reply.len() > MAX_REPLY_CHARS {
        return invalid;
    }
    let (Some(start), Some(end)) = (reply.find('{'), reply.rfind('}')) else { return invalid };
    if end < start {
        return invalid;
    }
    let Ok(value) = serde_json::from_str::<Value>(&reply[start..=end]) else { return invalid };
    let choice = value.get("choice").and_then(Value::as_str).unwrap_or_default();
    if !obs.choices.iter().any(|c| c.id == choice) {
        return invalid;
    }
    Decision { choice: choice.to_string(), say: value.get("say").and_then(Value::as_str).and_then(clean_say) }
}

pub use crate::ollama::OllamaClient;

/// Eine einzelne Anfrage (blockierend) für den Bench: System- und Nutzernachricht, JSON-Antwort.
pub fn ask_once(url: &str, model: &str, prompt: &str) -> Result<String, String> {
    let body = json!({
        "model": model,
        "stream": false,
        "think": false,
        "format": "json",
        "options": { "temperature": 0.7 },
        "messages": [{ "role": "system", "content": SYSTEM_PROMPT }, { "role": "user", "content": prompt }],
    });
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(REQUEST_TIMEOUT)).build().into();
    let mut response = agent.post(url).send_json(&body).map_err(|e| format!("Ollama nicht erreichbar: {e}"))?;
    let value: Value = response.body_mut().read_json().map_err(|e| format!("Ollama-Antwort unlesbar: {e}"))?;
    value["message"]["content"].as_str().map(str::to_string).ok_or_else(|| "Ollama-Antwort ohne Inhalt".to_string())
}

pub struct OllamaBrain {
    client: OllamaClient,
    pending: Option<Receiver<Reply>>,
}

impl OllamaBrain {
    pub fn new(client: OllamaClient) -> Self {
        Self { client, pending: None }
    }
}

fn fallback() -> Option<Decision> {
    Some(Decision { choice: String::new(), say: None })
}

impl Brain for OllamaBrain {
    fn decide(&mut self, obs: &Observation) -> Option<Decision> {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return None,
                Ok(Ok(text)) => {
                    self.pending = None;
                    return Some(parse_reply(&text, obs));
                }
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                    self.pending = None;
                    return fallback();
                }
            }
        }
        match self.client.status() {
            AiStatus::Checking => return None, // gleich noch einmal fragen
            AiStatus::Ready => {}
            _ => return fallback(), // KI nicht verfügbar: die regelbasierte Wahl übernimmt sofort
        }
        let request = ChatRequest {
            messages: vec![("system".into(), SYSTEM_PROMPT.into()), ("user".into(), build_prompt(obs))],
            format: Value::String("json".into()),
            num_predict: AMBIENT_TOKENS,
        };
        self.pending = Some(self.client.submit(Priority::Ambient, request));
        None
    }

    fn name(&self) -> &str {
        "ollama"
    }
}
