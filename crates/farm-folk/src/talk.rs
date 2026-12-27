//! Gespräche zwischen Spieler und Figuren. Funktioniert ohne KI (Antworten aus Vorlagen) und mit KI (lokales Sprachmodell
//! über Ollama): Ist das Modell nicht bereit, zu langsam oder liefert Unbrauchbares, antwortet sofort eine Vorlage.
//! Das Modell darf nur Bitten wählen, die die Figur gerade wirklich erfüllen kann; Spielertext wird bereinigt und nie
//! gespeichert.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::agent::{Deposit, Role};
use crate::bond::{Bond, DepositCount, FolkBook, Memory, Seen};
use crate::brain::{Tag, TrainInfo};
use crate::dialog::{self, DialogContext, Turn};
use crate::folk::Folk;
use crate::lines::{line, Kind, Vars};
use crate::ollama::{AiStatus, ChatRequest, OllamaClient, Priority, Reply};

const DIALOG_TOKENS: u32 = 120;
const MAX_REQUEST_PILLS: usize = 4;
/// Reihenfolge der Bitten, die als Schnellauswahl angeboten werden.
const REQUEST_TAGS: [Tag; 5] = [Tag::Harvest, Tag::Feed, Tag::Tend, Tag::Meet, Tag::Rest];

/// Was der Spieler sagt oder tut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Say {
    Greet,
    AskWork,
    AskTrain,
    Farewell,
    /// eine der angebotenen Bitten (Kennung aus `requestable`)
    Request(String),
    /// freier Text (Pro: nur sinnvoll, wenn die KI bereit ist)
    Free(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    Player,
    Agent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Player,
    Template,
    Model,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub who: Who,
    pub text: String,
    pub source: Source,
    /// Bitte, die mit dieser Antwort angenommen wurde (Kennung)
    pub action: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TalkError {
    NotOpen,
    /// Die Figur überlegt noch.
    Busy,
    /// Das Gespräch ist zu Ende (zu viele Wortwechsel).
    Ended,
}

#[derive(Debug, Clone, Copy)]
pub struct TalkConfig {
    /// So lange wartet das Spiel auf das Modell, danach antwortet eine Vorlage.
    pub dialog_timeout: Duration,
    pub max_exchanges: usize,
}

impl Default for TalkConfig {
    fn default() -> Self {
        Self { dialog_timeout: Duration::from_secs(12), max_exchanges: 8 }
    }
}

struct Pending {
    receiver: Receiver<Reply>,
    started: Instant,
    say: Say,
    player_text: String,
    allowed: Vec<String>,
    /// Zugzustand beim Fragen, damit eine Rückfall-Vorlage nichts Erfundenes sagt
    train: TrainInfo,
}

#[derive(Default)]
struct Session {
    history: Vec<Turn>,
    lines: Vec<Line>,
    pending: Option<Pending>,
    player_turns: usize,
    ended: bool,
}

pub struct Talk {
    ai: Option<OllamaClient>,
    config: TalkConfig,
    book: FolkBook,
    garden: usize,
    today: u32,
    sessions: HashMap<u32, Session>,
    dirty: bool,
}

fn player_text(say: &Say) -> String {
    match say {
        Say::Greet => "Hallo!".into(),
        Say::AskWork => "Was machst du gerade?".into(),
        Say::AskTrain => "Wann kommt der Zug?".into(),
        Say::Farewell => "Tschüss!".into(),
        Say::Request(_) => String::new(),
        Say::Free(text) => dialog::sanitize_player(text),
    }
}

fn template_kind(say: &Say, timed_out: bool) -> Kind {
    match say {
        Say::Greet => Kind::Greet,
        Say::AskWork => Kind::AskWork,
        Say::AskTrain => Kind::AskTrain,
        Say::Farewell => Kind::Farewell,
        Say::Request(_) => Kind::Accept,
        Say::Free(_) if timed_out => Kind::Delay,
        Say::Free(_) => Kind::Unknown,
    }
}

impl Talk {
    pub fn new(ai: Option<OllamaClient>) -> Self {
        Self::with_config(ai, TalkConfig::default())
    }

    pub fn with_config(ai: Option<OllamaClient>, config: TalkConfig) -> Self {
        Self { ai, config, book: FolkBook::default(), garden: 0, today: 0, sessions: HashMap::new(), dirty: false }
    }

    /// KI nachträglich anschließen oder abhängen (`None`); laufende Gespräche antworten danach aus Vorlagen.
    pub fn set_ai(&mut self, ai: Option<OllamaClient>) {
        self.ai = ai;
    }

    pub fn ai_status(&self) -> Option<AiStatus> {
        self.ai.as_ref().map(OllamaClient::status)
    }

    /// Ist ein Sprachmodell bereit? (Nur dann zeigt die Oberfläche das freie Textfeld.)
    pub fn ai_ready(&self) -> bool {
        self.ai_status() == Some(AiStatus::Ready)
    }

    pub fn set_today(&mut self, day: u32) {
        self.today = day;
    }

    pub fn load_book(&mut self, book: FolkBook) {
        self.book = book;
    }

    pub fn book(&self) -> &FolkBook {
        &self.book
    }

    /// Zählt einen Pfandfund und liefert den neuen Stand.
    pub fn add_deposit(&mut self, what: Deposit) -> DepositCount {
        self.book.deposit.add(what);
        self.dirty = true;
        self.book.deposit
    }

    /// `true`, wenn sich seit dem letzten Aufruf etwas geändert hat, das gespeichert werden sollte.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// Bekannte Identitäten (Rolle, Name, Beschreibung) dieses Gartens, für `Folk::populate_known`.
    pub fn known_for(&self, garden: usize) -> Vec<(Role, String, String)> {
        self.book.gardens.get(&garden).map(|bonds| bonds.iter().map(|b| (b.role, b.name.clone(), b.persona.clone())).collect()).unwrap_or_default()
    }

    /// Macht die Figuren eines Gartens zu Beziehungen (neue werden angelegt, vorhandene bleiben).
    pub fn adopt(&mut self, garden: usize, folk: &Folk) {
        self.garden = garden;
        self.sessions.clear();
        let mut bonds = self.book.gardens.get(&garden).cloned().unwrap_or_default();
        let before = bonds.len();
        // Jeuner fehlt hier absichtlich: Er ist überall derselbe, und Fassungen vor 0.6 könnten die Datei sonst nicht lesen
        for a in folk.agents().iter().filter(|a| a.role != Role::Collector) {
            if !bonds.iter().any(|b| b.role == a.role) {
                bonds.push(Bond::new(a.role, a.name.clone(), a.persona.clone()));
            }
        }
        if bonds.len() != before {
            self.book.set_garden(garden, bonds);
            self.dirty = true;
        }
    }

    fn bond(&mut self, folk: &Folk, id: u32) -> Option<&mut Bond> {
        let agent = folk.agent(id)?;
        if self.book.bond(self.garden, agent.role).is_none() {
            let mut bonds = self.book.gardens.get(&self.garden).cloned().unwrap_or_default();
            bonds.push(Bond::new(agent.role, agent.name.clone(), agent.persona.clone()));
            self.book.set_garden(self.garden, bonds);
            self.dirty = true;
        }
        self.book.bond_mut(self.garden, agent.role)
    }

    /// Etwas ist passiert, das die Figur dieser Rolle mitbekommt.
    pub fn notice(&mut self, role: Role, seen: Seen) {
        let today = self.today;
        if let Some(bond) = self.book.bond_mut(self.garden, role) {
            bond.remember(Memory::Saw { what: seen, day: today });
            self.dirty = true;
        }
    }

    /// Vertrauensstufe der Figur (0 ohne Beziehung).
    pub fn trust(&self, folk: &Folk, id: u32) -> i8 {
        folk.agent(id).and_then(|a| self.book.bond(self.garden, a.role)).map_or(0, |b| b.trust)
    }

    pub fn is_open(&self, id: u32) -> bool {
        self.sessions.contains_key(&id)
    }

    pub fn thinking(&self, id: u32) -> bool {
        self.sessions.get(&id).is_some_and(|s| s.pending.is_some())
    }

    pub fn ended(&self, id: u32) -> bool {
        self.sessions.get(&id).is_some_and(|s| s.ended)
    }

    pub fn transcript(&self, id: u32) -> &[Line] {
        self.sessions.get(&id).map_or(&[], |s| s.lines.as_slice())
    }

    /// Bitten, die die Figur gerade erfüllen kann (höchstens vier, nach Art gemischt): (Kennung, Art, Beschreibung).
    pub fn request_options(&self, folk: &Folk, id: u32) -> Vec<(String, Tag, String)> {
        let choices = folk.choices_of(id);
        REQUEST_TAGS.iter().filter_map(|tag| choices.iter().find(|c| c.tag == *tag && c.id != "wander")).take(MAX_REQUEST_PILLS).map(|c| (c.id.clone(), c.tag, c.text.clone())).collect()
    }

    /// Wie `request_options`, ohne die Art: (Kennung, Beschreibung).
    pub fn requestable(&self, folk: &Folk, id: u32) -> Vec<(String, String)> {
        self.request_options(folk, id).into_iter().map(|(id, _, text)| (id, text)).collect()
    }

    fn seed(&self, folk: &Folk, id: u32) -> u32 {
        let talks = folk.agent(id).and_then(|a| self.book.bond(self.garden, a.role)).map_or(0, |b| b.talks);
        let turns = self.sessions.get(&id).map_or(0, |s| s.player_turns);
        id.wrapping_mul(31).wrapping_add(turns as u32).wrapping_add(talks)
    }

    fn template(&self, folk: &Folk, id: u32, kind: Kind, train: &TrainInfo, request: &str) -> String {
        let Some(agent) = folk.agent(id) else { return String::new() };
        let trust = self.book.bond(self.garden, agent.role).map_or(0, |b| b.trust);
        let train_text = train.describe();
        let vars = Vars { activity: agent.activity.label(), request, train: &train_text };
        line(agent.role, kind, trust, self.seed(folk, id), &vars)
    }

    /// Beginnt ein Gespräch: hält die Figur an und begrüßt (aus einer Vorlage, ohne zu warten).
    pub fn open(&mut self, folk: &mut Folk, id: u32, train: &TrainInfo) -> bool {
        if !folk.hold(id) {
            return false;
        }
        self.bond(folk, id);
        self.sessions.insert(id, Session::default());
        let text = self.template(folk, id, Kind::Greet, train, "");
        self.push_agent(folk, id, text, Source::Template, None, "");
        true
    }

    /// Beendet das Gespräch: die Figur wird freigegeben und erfüllt eine angenommene Bitte.
    pub fn close(&mut self, folk: &mut Folk, id: u32) {
        self.sessions.remove(&id);
        folk.release(id);
    }

    fn context(&mut self, folk: &Folk, id: u32, train: &TrainInfo) -> Option<DialogContext> {
        let agent = folk.agent(id)?;
        let (role, name, persona, activity) = (agent.role, agent.name.clone(), agent.persona.clone(), agent.activity.label().to_string());
        let (trust, memories) = self.book.bond(self.garden, role).map_or((0, vec![]), |b| (b.trust, b.sentences(self.today, 5)));
        Some(DialogContext { name, role, persona, activity, train: train.describe(), trust, memories, options: self.requestable(folk, id), history: self.sessions.get(&id).map(|s| s.history.clone()).unwrap_or_default() })
    }

    /// Fügt eine Antwort der Figur hinzu (Verlauf, Sprechblase, Gesprächsende nach dem Limit).
    fn push_agent(&mut self, folk: &mut Folk, id: u32, text: String, source: Source, action: Option<String>, player: &str) -> Vec<Line> {
        let mut added = Vec::new();
        let Some(session) = self.sessions.get_mut(&id) else { return added };
        let reply = Line { who: Who::Agent, text: text.clone(), source, action };
        session.lines.push(reply.clone());
        added.push(reply);
        if !player.is_empty() || session.player_turns > 0 {
            session.history.push(Turn { player: player.to_string(), reply: text.clone() });
        }
        folk.say(id, text);
        let limit_reached = session.player_turns >= self.config.max_exchanges;
        if limit_reached && !session.ended {
            session.ended = true;
            let kind = Kind::Enough;
            let text = {
                let Some(agent) = folk.agent(id) else { return added };
                let trust = self.book.bond(self.garden, agent.role).map_or(0, |b| b.trust);
                line(agent.role, kind, trust, id, &Vars::default())
            };
            if let Some(session) = self.sessions.get_mut(&id) {
                let enough = Line { who: Who::Agent, text: text.clone(), source: Source::Template, action: None };
                session.lines.push(enough.clone());
                added.push(enough);
            }
            folk.say(id, text);
        }
        added
    }

    /// Der Spieler sagt etwas. Vorlagen-Antworten stehen sofort im Verlauf; auf das Modell wartet `poll`.
    pub fn say(&mut self, folk: &mut Folk, id: u32, input: Say, train: &TrainInfo) -> Result<(), TalkError> {
        let session = self.sessions.get(&id).ok_or(TalkError::NotOpen)?;
        if session.ended {
            return Err(TalkError::Ended);
        }
        if session.pending.is_some() {
            return Err(TalkError::Busy);
        }
        let first = session.player_turns == 0;
        let shown = match &input {
            Say::Request(choice) => folk.choices_of(id).into_iter().find(|c| &c.id == choice).map_or_else(|| "Kannst du mir helfen?".to_string(), |c| format!("Bitte: {}", c.text.to_lowercase())),
            other => player_text(other),
        };
        if let Some(session) = self.sessions.get_mut(&id) {
            session.player_turns += 1;
            session.lines.push(Line { who: Who::Player, text: shown.clone(), source: Source::Player, action: None });
        }
        if first {
            let today = self.today;
            if let Some(bond) = self.bond(folk, id) {
                bond.talked(today);
                self.dirty = true;
            }
        }
        match &input {
            Say::Request(choice) => {
                let known = folk.choices_of(id).into_iter().find(|c| &c.id == choice);
                let accepted = known.is_some() && folk.request(id, choice);
                let (kind, request_text) = match (&known, accepted) {
                    (Some(c), true) => (Kind::Accept, c.text.to_lowercase()),
                    _ => (Kind::CannotDo, String::new()),
                };
                let text = self.template(folk, id, kind, train, &request_text);
                self.push_agent(folk, id, text, Source::Template, accepted.then(|| choice.clone()), &shown);
            }
            Say::Farewell => {
                let text = self.template(folk, id, Kind::Farewell, train, "");
                self.push_agent(folk, id, text, Source::Template, None, &shown);
            }
            _ if self.ai_ready() => self.ask_model(folk, id, input, shown, train),
            _ => {
                let text = self.template(folk, id, template_kind(&input, false), train, "");
                self.push_agent(folk, id, text, Source::Template, None, &shown);
            }
        }
        Ok(())
    }

    fn ask_model(&mut self, folk: &mut Folk, id: u32, input: Say, shown: String, train: &TrainInfo) {
        let (Some(ctx), Some(client)) = (self.context(folk, id, train), self.ai.as_ref()) else { return };
        let mut messages = vec![("system".to_string(), dialog::system_prompt(&ctx))];
        messages.extend(dialog::messages(&ctx, &shown).into_iter().map(|(role, text)| (role.to_string(), text)));
        // JSON-Modus statt Schema: das Schema kostet pro Anfrage ~1,2 s Grammatik-Aufbau; geprüft wird ohnehin hier
        let request = ChatRequest { messages, format: Value::String("json".into()), num_predict: DIALOG_TOKENS };
        let receiver = client.submit(Priority::Dialog, request);
        let allowed = ctx.options.iter().map(|(id, _)| id.clone()).collect();
        if let Some(session) = self.sessions.get_mut(&id) {
            session.pending = Some(Pending { receiver, started: Instant::now(), say: input, player_text: shown, allowed, train: *train });
        }
    }

    /// Nimmt eingetroffene Modellantworten entgegen (oder ersetzt zu späte durch Vorlagen). Liefert die neuen Zeilen der Figuren.
    pub fn poll(&mut self, folk: &mut Folk) -> Vec<(u32, Line)> {
        let mut out = Vec::new();
        let ids: Vec<u32> = self.sessions.iter().filter(|(_, s)| s.pending.is_some()).map(|(id, _)| *id).collect();
        for id in ids {
            let Some(pending) = self.sessions.get_mut(&id).and_then(|s| s.pending.take()) else { continue };
            let timed_out = pending.started.elapsed() >= self.config.dialog_timeout;
            let outcome = match pending.receiver.try_recv() {
                Ok(reply) => Some(reply),
                Err(TryRecvError::Disconnected) => Some(Err("abgebrochen".to_string())),
                Err(TryRecvError::Empty) if timed_out => Some(Err("zu langsam".to_string())),
                Err(TryRecvError::Empty) => None,
            };
            let Some(outcome) = outcome else {
                if let Some(s) = self.sessions.get_mut(&id) {
                    s.pending = Some(pending);
                }
                continue;
            };
            let parsed = outcome.as_ref().ok().and_then(|raw| dialog::parse_dialog(raw, &pending.allowed));
            let (text, source, action) = match parsed {
                Some(reply) => {
                    // Eine Aktion zählt nur nach einer echten Bitte und nur, wenn sie wirklich angeboten wird
                    let accepted = reply.action.filter(|_| dialog::looks_like_request(&pending.player_text)).filter(|a| folk.request(id, a));
                    (reply.text, Source::Model, accepted)
                }
                None => (self.template(folk, id, template_kind(&pending.say, timed_out), &pending.train, ""), Source::Template, None),
            };
            for added in self.push_agent(folk, id, text, source, action, &pending.player_text) {
                out.push((id, added));
            }
        }
        out
    }
}

/// Zur Anzeige: kurzer Wert, wie viele Wortwechsel noch bleiben.
impl Talk {
    pub fn exchanges_left(&self, id: u32) -> usize {
        self.sessions.get(&id).map_or(0, |s| self.config.max_exchanges.saturating_sub(s.player_turns))
    }
}
