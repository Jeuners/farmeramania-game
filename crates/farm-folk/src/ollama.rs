//! Der Ollama-Client: ein Hintergrund-Thread mit zwei Warteschlangen (Gespräche vor Alltags-Entscheidungen), Statusprüfung,
//! automatischer Modellwahl und Aufwärmen. Die Oberfläche blockiert nie; jede Anfrage liefert einen Empfänger, auf den
//! man nachsieht. Fällt etwas aus, sagt der Status es, und alle Aufrufer weichen auf Vorlagen bzw. das regelbasierte
//! Gehirn aus.

use std::collections::VecDeque;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::llm::{validate_base_url, DEFAULT_MODEL};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const STATUS_TIMEOUT: Duration = Duration::from_secs(5);
/// Alltags-Anfragen, die so lange warten mussten, sind überholt.
pub const AMBIENT_MAX_AGE: Duration = Duration::from_secs(20);
const RECHECK_EVERY: Duration = Duration::from_secs(30);
const KEEP_ALIVE: &str = "30m";
/// Reihenfolge, in der ein passendes Modell automatisch gewählt wird (klein und schnell zuerst).
pub const PREFERRED_MODELS: [&str; 7] = ["gemma3:4b", "qwen3.5:4b", "llama3.2:3b", "qwen3:8b", "qwen3.5:9b", "gemma3:12b", "qwen3:14b"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    /// Der Spieler wartet auf die Antwort.
    Dialog,
    /// Alltags-Entscheidung einer Figur; darf warten oder verfallen.
    Ambient,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiStatus {
    Checking,
    Ready,
    ModelMissing,
    Unreachable,
}

impl AiStatus {
    pub fn label(self) -> &'static str {
        match self {
            AiStatus::Checking => "wird geprüft",
            AiStatus::Ready => "bereit",
            AiStatus::ModelMissing => "Modell fehlt",
            AiStatus::Unreachable => "nicht erreichbar",
        }
    }
}

/// Eine Chat-Anfrage: Nachrichten als (Rolle, Text), das Antwortformat (`"json"` oder ein JSON-Schema) und die Länge.
#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub messages: Vec<(String, String)>,
    pub format: Value,
    pub num_predict: u32,
}

pub type Reply = Result<String, String>;

struct Job {
    priority: Priority,
    queued: Instant,
    request: ChatRequest,
    reply: Sender<Reply>,
}

struct Shared {
    status: Mutex<AiStatus>,
    model: Mutex<Option<String>>,
    ambient_max_age: Mutex<Duration>,
}

/// Wählt das Modell: das gewünschte, falls installiert (auch ohne `:latest`), sonst das erste passende der Vorliste.
pub fn pick_model(installed: &[String], wanted: Option<&str>) -> Option<String> {
    let has = |name: &str| installed.iter().find(|m| m.as_str() == name || m.strip_suffix(":latest") == Some(name)).cloned();
    match wanted {
        Some(name) => has(name),
        None => PREFERRED_MODELS.iter().find_map(|name| has(name)),
    }
}

/// Der Anfragekörper für `/api/chat` (rein, damit testbar). `think: false` verhindert langes „Nachdenken“ bei Denk-Modellen.
pub fn chat_body(model: &str, request: &ChatRequest) -> Value {
    let messages: Vec<Value> = request.messages.iter().map(|(role, content)| json!({ "role": role, "content": content })).collect();
    json!({
        "model": model,
        "stream": false,
        "think": false,
        "format": request.format,
        "keep_alive": KEEP_ALIVE,
        // Kein num_ctx: eine abweichende Kontextgröße lässt Ollama das Modell bei JEDER Anfrage neu laden (gemessen: +4 s)
        "options": { "temperature": 0.7, "num_predict": request.num_predict },
        "messages": messages,
    })
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(timeout)).build().into()
}

fn installed_models(base: &str) -> Result<Vec<String>, String> {
    let mut response = agent(STATUS_TIMEOUT).get(&format!("{base}/api/tags")).call().map_err(|e| e.to_string())?;
    let value: Value = response.body_mut().read_json().map_err(|e| e.to_string())?;
    Ok(value["models"].as_array().map(|m| m.iter().filter_map(|x| x["name"].as_str().map(str::to_string)).collect()).unwrap_or_default())
}

fn chat(base: &str, model: &str, request: &ChatRequest) -> Reply {
    let mut response = agent(REQUEST_TIMEOUT).post(&format!("{base}/api/chat")).send_json(chat_body(model, request)).map_err(|e| format!("Ollama nicht erreichbar: {e}"))?;
    if response.status().as_u16() != 200 {
        return Err(format!("Ollama antwortet mit HTTP {}", response.status().as_u16()));
    }
    let value: Value = response.body_mut().read_json().map_err(|e| format!("Ollama-Antwort unlesbar: {e}"))?;
    value["message"]["content"].as_str().map(str::to_string).ok_or_else(|| "Ollama-Antwort ohne Inhalt".to_string())
}

/// Lädt das Modell in den Speicher, damit die erste echte Anfrage nicht den Kaltstart zahlt.
fn warm_up(base: &str, model: &str) {
    let _ = agent(REQUEST_TIMEOUT).post(&format!("{base}/api/generate")).send_json(json!({ "model": model, "keep_alive": KEEP_ALIVE }));
}

/// Der gemeinsame Client; billig zu kopieren.
#[derive(Clone)]
pub struct OllamaClient {
    jobs: Sender<Job>,
    shared: Arc<Shared>,
}

impl OllamaClient {
    /// `model: None` wählt automatisch aus den installierten Modellen.
    pub fn new(base_url: &str, model: &str) -> Result<Self, String> {
        Self::start(base_url, Some(model.to_string()))
    }

    pub fn auto(base_url: &str) -> Result<Self, String> {
        Self::start(base_url, None)
    }

    fn start(base_url: &str, wanted: Option<String>) -> Result<Self, String> {
        validate_base_url(base_url)?;
        let base = base_url.trim_end_matches('/').to_string();
        let (jobs, inbox) = channel::<Job>();
        let shared = Arc::new(Shared { status: Mutex::new(AiStatus::Checking), model: Mutex::new(None), ambient_max_age: Mutex::new(AMBIENT_MAX_AGE) });
        let worker_shared = shared.clone();
        thread::spawn(move || worker(&base, wanted.as_deref(), &inbox, &worker_shared));
        Ok(Self { jobs, shared })
    }

    /// Aus `FARM_OLLAMA` (Basis-URL; leer = aus) und `FARM_OLLAMA_MODEL`. Ohne `FARM_OLLAMA` kein Client.
    pub fn from_env() -> Option<Self> {
        let url = std::env::var("FARM_OLLAMA").ok().filter(|u| !u.trim().is_empty())?;
        let model = std::env::var("FARM_OLLAMA_MODEL").ok().filter(|m| !m.trim().is_empty());
        let started = match model {
            Some(m) => Self::new(&url, &m),
            None => Self::auto(&url),
        };
        started.map_err(|e| eprintln!("Figuren-KI aus: {e}")).ok()
    }

    pub fn status(&self) -> AiStatus {
        self.shared.status.lock().map_or(AiStatus::Unreachable, |s| *s)
    }

    /// Das gewählte Modell, sobald bekannt.
    pub fn model(&self) -> Option<String> {
        self.shared.model.lock().ok().and_then(|m| m.clone())
    }

    /// Nur für Tests: wie lange eine Alltags-Anfrage warten darf, bevor sie verfällt.
    pub fn set_ambient_max_age(&self, age: Duration) {
        if let Ok(mut a) = self.shared.ambient_max_age.lock() {
            *a = age;
        }
    }

    /// Reiht eine Anfrage ein; die Antwort kommt später auf dem Empfänger (`Err` = nicht verfügbar oder überholt).
    pub fn submit(&self, priority: Priority, request: ChatRequest) -> Receiver<Reply> {
        let (reply, receiver) = channel();
        let job = Job { priority, queued: Instant::now(), request, reply };
        if let Err(failed) = self.jobs.send(job) {
            let _ = failed.0.reply.send(Err("Ollama-Worker beendet".to_string()));
        }
        receiver
    }

    pub fn brain(&self) -> crate::llm::OllamaBrain {
        crate::llm::OllamaBrain::new(self.clone())
    }
}

fn set_status(shared: &Shared, status: AiStatus) {
    if let Ok(mut s) = shared.status.lock() {
        *s = status;
    }
}

/// Prüft Erreichbarkeit und Modell; wärmt das Modell beim ersten Mal auf.
fn refresh(base: &str, wanted: Option<&str>, shared: &Shared, warmed: &mut Option<String>) {
    match installed_models(base) {
        Err(_) => set_status(shared, AiStatus::Unreachable),
        Ok(installed) => match pick_model(&installed, wanted) {
            None => {
                if let Ok(mut m) = shared.model.lock() {
                    *m = wanted.map(str::to_string);
                }
                set_status(shared, AiStatus::ModelMissing);
            }
            Some(model) => {
                if let Ok(mut m) = shared.model.lock() {
                    *m = Some(model.clone());
                }
                set_status(shared, AiStatus::Ready);
                if warmed.as_deref() != Some(model.as_str()) {
                    warm_up(base, &model);
                    *warmed = Some(model);
                }
            }
        },
    }
}

/// Nächste Anfrage: Gespräche zuerst (in Eingangsreihenfolge), dann Alltags-Anfragen; überholte werden abgewiesen.
fn next_job(queue: &mut VecDeque<Job>, max_age: Duration) -> Option<Job> {
    if let Some(i) = queue.iter().position(|j| j.priority == Priority::Dialog) {
        return queue.remove(i);
    }
    while let Some(job) = queue.pop_front() {
        if job.queued.elapsed() > max_age {
            let _ = job.reply.send(Err("überholt".to_string()));
            continue;
        }
        return Some(job);
    }
    None
}

fn worker(base: &str, wanted: Option<&str>, inbox: &Receiver<Job>, shared: &Shared) {
    let mut queue: VecDeque<Job> = VecDeque::new();
    let mut warmed = None;
    refresh(base, wanted, shared, &mut warmed);
    let mut last_check = Instant::now();
    loop {
        if queue.is_empty() {
            match inbox.recv_timeout(RECHECK_EVERY) {
                Ok(job) => queue.push_back(job),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        while let Ok(job) = inbox.try_recv() {
            queue.push_back(job);
        }
        if last_check.elapsed() >= RECHECK_EVERY {
            refresh(base, wanted, shared, &mut warmed);
            last_check = Instant::now();
        }
        let max_age = shared.ambient_max_age.lock().map_or(AMBIENT_MAX_AGE, |a| *a);
        let Some(job) = next_job(&mut queue, max_age) else { continue };
        let status = shared.status.lock().map_or(AiStatus::Unreachable, |s| *s);
        let model = shared.model.lock().ok().and_then(|m| m.clone());
        let result = match (status, model) {
            (AiStatus::Ready, Some(model)) => chat(base, &model, &job.request),
            _ => Err(format!("KI nicht bereit ({})", status.label())),
        };
        if result.is_err() && status == AiStatus::Ready {
            // Anfrage scheiterte trotz „bereit“: gleich neu prüfen, damit der Status stimmt
            refresh(base, wanted, shared, &mut warmed);
            last_check = Instant::now();
        }
        let _ = job.reply.send(result);
    }
}

/// Standardmodell, wenn nichts gewählt ist (für Anzeigen und Altaufrufe).
pub fn default_model() -> &'static str {
    DEFAULT_MODEL
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_wanted_model_is_used_when_installed_with_or_without_latest() {
        assert_eq!(pick_model(&names(&["a:1b", "gemma3:4b"]), Some("gemma3:4b")), Some("gemma3:4b".into()));
        assert_eq!(pick_model(&names(&["llama3:latest"]), Some("llama3")), Some("llama3:latest".into()));
        assert_eq!(pick_model(&names(&["a:1b"]), Some("gemma3:4b")), None, "gewünscht, aber nicht da");
    }

    #[test]
    fn without_a_wish_the_first_preferred_installed_model_wins() {
        assert_eq!(pick_model(&names(&["qwen3:14b", "llama3.2:3b", "nomic-embed-text:latest"]), None), Some("llama3.2:3b".into()));
        assert_eq!(pick_model(&names(&["nomic-embed-text:latest", "moondream:latest"]), None), None, "Einbettungs-/Bildmodelle taugen nicht");
        assert_eq!(pick_model(&[], None), None);
    }

    #[test]
    fn the_chat_body_asks_for_short_json_without_thinking() {
        let request = ChatRequest { messages: vec![("system".into(), "s".into()), ("user".into(), "u".into())], format: json!({"type": "object"}), num_predict: 90 };
        let body = chat_body("gemma3:4b", &request);
        assert_eq!(body["model"], "gemma3:4b");
        assert_eq!(body["stream"], false);
        assert_eq!(body["think"], false);
        assert_eq!(body["format"], json!({"type": "object"}));
        assert_eq!(body["options"]["num_predict"], 90);
        assert!(body["options"].get("num_ctx").is_none(), "num_ctx würde das Modell bei jeder Anfrage neu laden");
        assert_eq!(body["messages"][0], json!({"role": "system", "content": "s"}));
        assert_eq!(body["messages"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn dialogs_jump_the_queue_and_stale_ambient_jobs_are_dropped() {
        let (tx, _rx) = channel();
        let job = |priority, age: Duration| Job { priority, queued: Instant::now() - age, request: ChatRequest { messages: vec![], format: Value::Null, num_predict: 1 }, reply: tx.clone() };
        let mut queue: VecDeque<Job> = VecDeque::new();
        queue.push_back(job(Priority::Ambient, Duration::from_secs(60)));
        queue.push_back(job(Priority::Ambient, Duration::ZERO));
        queue.push_back(job(Priority::Dialog, Duration::ZERO));
        assert_eq!(next_job(&mut queue, AMBIENT_MAX_AGE).unwrap().priority, Priority::Dialog);
        let next = next_job(&mut queue, AMBIENT_MAX_AGE).unwrap();
        assert_eq!(next.priority, Priority::Ambient);
        assert!(next.queued.elapsed() < Duration::from_secs(5), "der überholte wurde übersprungen");
        assert!(next_job(&mut queue, AMBIENT_MAX_AGE).is_none());
    }

    #[test]
    fn status_labels_are_german_and_distinct() {
        let labels: std::collections::HashSet<&str> = [AiStatus::Checking, AiStatus::Ready, AiStatus::ModelMissing, AiStatus::Unreachable].iter().map(|s| s.label()).collect();
        assert_eq!(labels.len(), 4);
    }
}
