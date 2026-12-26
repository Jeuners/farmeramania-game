//! Dorfplatz im Hintergrund: ein eigener Thread gleicht alle paar Sekunden mit dem Server ab (Ende-zu-Ende-Chat,
//! „wer ist da“). Das Spielbild schickt nur Aufträge und holt den neuesten Stand ab; es wartet nie auf das Netz.
//!
//! Der Chat-Stand liegt verschlüsselt in `online-chat.bin` neben `online.json`; den Schlüssel verwahrt der Schlüsselbund
//! des Betriebssystems. Ohne Schlüsselbund kein Chat (der Hof läuft trotzdem).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use farm_chat::{Chat, ChatError, HttpTransport, Line, LineKind, MemberInfo, Phase};
use farm_session::village::Person;

/// Abstand der Abrufe im Normalfall und wenn sofort mehr zu tun ist.
const INTERVAL: Duration = Duration::from_secs(3);
const QUICK: Duration = Duration::from_millis(400);
/// Nach einem Netzfehler etwas länger warten.
const OFFLINE_INTERVAL: Duration = Duration::from_secs(10);

pub enum Request {
    Send(String),
    Accept,
    Report { seq: u64, reason: String },
    Rejoin,
    /// Eigene Erfolge als Dorf-Anzeige an/aus (geht als Spielkommando an den Server, nicht an den Chat-Thread)
    News(bool),
}

/// Was das Spielbild anzeigt.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub phase: Phase,
    pub lines: Vec<Line>,
    pub members: Vec<MemberInfo>,
    pub people: Vec<Person>,
    pub outbox: Vec<String>,
    pub accepted: bool,
    pub muted_until: Option<u64>,
    pub server_time: u64,
    /// Letzter Fehler zum Anzeigen (Netz, Schlüsselbund, Meldung abgelehnt …)
    pub error: Option<String>,
    /// Bestätigung einer Aktion (z. B. „Meldung verschickt“)
    pub note: Option<String>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            phase: Phase::Starting,
            lines: Vec::new(),
            members: Vec::new(),
            people: Vec::new(),
            outbox: Vec::new(),
            accepted: false,
            muted_until: None,
            server_time: 0,
            error: None,
            note: None,
        }
    }
}

impl Snapshot {
    /// Spieler, die gerade im Dorf sind.
    pub fn online(&self) -> usize {
        self.people.iter().filter(|p| p.online).count()
    }

    /// Höchste Nummer einer Zeile, die als „neu“ zählen kann.
    pub fn last_seq(&self) -> u64 {
        self.lines.iter().filter(|l| l.kind != LineKind::System).map(|l| l.seq).max().unwrap_or(0)
    }

    /// Ungelesen: fremde Nachrichten und Dorf-Anzeigen nach `seen`.
    pub fn unread(&self, seen: u64) -> usize {
        self.lines.iter().filter(|l| l.seq > seen && !l.mine && l.kind != LineKind::System).count()
    }
}

/// Verbindung zum Hintergrund-Thread.
pub struct Social {
    tx: Sender<Request>,
    rx: Receiver<Snapshot>,
    pub snap: Snapshot,
}

impl Social {
    /// Startet den Abgleich für `server` mit dem Spieler-Token.
    pub fn start(server: &str, token: &str, app_dir: &Path) -> Self {
        let (tx, worker_rx) = mpsc::channel();
        let (worker_tx, rx) = mpsc::channel();
        let (server, token, file) = (server.to_string(), token.to_string(), app_dir.join("online-chat.bin"));
        let _ = thread::Builder::new().name("dorfplatz".into()).spawn(move || worker(&server, &token, &file, &worker_rx, &worker_tx));
        Self { tx, rx, snap: Snapshot::default() }
    }

    /// Feste Anzeige ohne Thread und Netz (Screenshots).
    pub fn fixed(snap: Snapshot) -> Self {
        let (tx, _) = mpsc::channel();
        let (_, rx) = mpsc::channel();
        Self { tx, rx, snap }
    }

    /// Neuesten Stand übernehmen (jedes Bild).
    pub fn poll(&mut self) {
        while let Ok(snap) = self.rx.try_recv() {
            self.snap = snap;
        }
    }

    pub fn request(&self, request: Request) {
        let _ = self.tx.send(request);
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Schlüsselbund-Eintrag je Server (verschiedene Server, verschiedene Schlüssel).
fn key_account(server: &str) -> String {
    let host = server.split("://").nth(1).unwrap_or(server).split('/').next().unwrap_or(server);
    format!("chat:{host}")
}

fn load(file: &Path, key: &[u8; 32]) -> Option<Chat> {
    let sealed = std::fs::read(file).ok()?;
    let plain = farm_chat::seal::open(key, &sealed)?;
    Chat::from_bytes(&plain).ok()
}

fn save(file: &Path, key: &[u8; 32], chat: &Chat, nonce: [u8; 12]) -> std::io::Result<()> {
    let sealed = farm_chat::seal::seal(key, nonce, &chat.to_bytes());
    let tmp: PathBuf = file.with_extension("tmp");
    std::fs::write(&tmp, sealed)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&tmp, file)
}

/// Zufall fürs Verschlüsseln der Datei (Nonce, neuer Schlüssel), vom Betriebssystem.
fn random<const N: usize>() -> [u8; N] {
    farm_chat::random::<N>()
}

fn snapshot(chat: &Chat, error: Option<String>, note: Option<String>) -> Snapshot {
    Snapshot {
        phase: chat.phase().clone(),
        lines: chat.lines().to_vec(),
        members: chat.members(),
        people: chat.people().to_vec(),
        outbox: chat.outbox(),
        accepted: chat.accepted(),
        muted_until: chat.muted_until(),
        server_time: chat.server_time(),
        error,
        note,
    }
}

fn worker(server: &str, token: &str, file: &Path, rx: &Receiver<Request>, tx: &Sender<Snapshot>) {
    let key = match keychain_key(&key_account(server)) {
        Ok(key) => key,
        Err(e) => {
            let _ = tx.send(Snapshot { error: Some(format!("Schlüsselbund nicht verfügbar ({e}). Der Dorfplatz bleibt aus.")), ..Snapshot::default() });
            return;
        }
    };
    let net = HttpTransport::new(server, token);
    let mut chat = match load(file, &key).map(Ok).unwrap_or_else(Chat::new) {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(Snapshot { error: Some(e.to_string()), ..Snapshot::default() });
            return;
        }
    };
    let mut wait = Duration::ZERO;
    loop {
        let mut note = None;
        let mut error = None;
        match rx.recv_timeout(wait) {
            Ok(request) => {
                let mut requests = vec![request];
                requests.extend(rx.try_iter());
                for request in requests {
                    let result = match request {
                        Request::Send(text) => chat.send(&text),
                        Request::Accept => {
                            chat.accept();
                            Ok(())
                        }
                        Request::Report { seq, reason } => chat.report(&net, seq, &reason).map(|()| note = Some("Meldung verschickt. Danke!".to_string())),
                        Request::Rejoin => chat.rejoin(),
                        Request::News(_) => Ok(()),
                    };
                    if let Err(e) = result {
                        error = Some(e.to_string());
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                if chat.is_dirty() {
                    let _ = save(file, &key, &chat, random());
                }
                return; // Spiel beendet oder zurück ins Menü
            }
        }
        wait = match chat.tick(&net, now()) {
            Ok(tick) if tick.more => QUICK,
            Ok(_) => INTERVAL,
            Err(ChatError::Input(msg)) if msg.contains("anderen Hof") => {
                // Datei gehört zu einem anderen Hof (anderes Token): neu anfangen
                chat = Chat::new().unwrap_or(chat);
                QUICK
            }
            Err(ChatError::Net(_)) => OFFLINE_INTERVAL,
            Err(e) => {
                error = Some(e.to_string());
                OFFLINE_INTERVAL
            }
        };
        if chat.is_dirty() {
            match save(file, &key, &chat, random()) {
                Ok(()) => chat.mark_saved(),
                Err(e) => error = Some(format!("Chat-Stand nicht gespeichert: {e}")),
            }
        }
        if tx.send(snapshot(&chat, error, note)).is_err() {
            return;
        }
    }
}

/// Schlüssel aus dem Schlüsselbund. Für Tests und Entwicklung ohne Schlüsselbund: `FARM_CHAT_KEYFILE` (Datei mit
/// 32 Bytes, wird angelegt) – nur für die eigene Maschine gedacht.
fn keychain_key(account: &str) -> Result<[u8; 32], String> {
    if let Some(path) = std::env::var_os("FARM_CHAT_KEYFILE") {
        let path = PathBuf::from(path);
        if let Ok(bytes) = std::fs::read(&path) {
            return <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| "Schlüsseldatei hat nicht 32 Bytes".to_string());
        }
        let key = random::<32>();
        std::fs::write(&path, key).map_err(|e| e.to_string())?;
        return Ok(key);
    }
    farm_chat::keychain::key(account, random::<32>)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(seq: u64, kind: LineKind, mine: bool) -> Line {
        Line { seq, at: 0, kind, player: String::new(), name: String::new(), device: String::new(), text: "x".into(), mine, cid: String::new(), signature: String::new() }
    }

    #[test]
    fn unread_counts_only_foreign_messages_and_notices_after_the_mark() {
        let snap = Snapshot {
            lines: vec![line(3, LineKind::Chat, false), line(4, LineKind::Chat, true), line(5, LineKind::Notice, false), line(0, LineKind::System, false), line(6, LineKind::Chat, false)],
            ..Snapshot::default()
        };
        assert_eq!(snap.unread(0), 3);
        assert_eq!(snap.unread(5), 1);
        assert_eq!(snap.last_seq(), 6);
        assert_eq!(snap.unread(snap.last_seq()), 0);
    }

    #[test]
    fn each_server_gets_its_own_keychain_entry() {
        assert_eq!(key_account("https://play.farmeramania.de"), "chat:play.farmeramania.de");
        assert_eq!(key_account("http://127.0.0.1:8787/"), "chat:127.0.0.1:8787");
    }

    #[test]
    fn the_chat_file_is_encrypted_and_private() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("online-chat.bin");
        let key = random::<32>();
        let mut chat = Chat::new().unwrap();
        chat.accept();
        save(&file, &key, &chat, random()).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains(chat.device()), "Gerätekennung nicht im Klartext");
        let loaded = load(&file, &key).expect("mit dem Schlüssel lesbar");
        assert_eq!(loaded.device(), chat.device());
        assert!(loaded.accepted());
        assert!(load(&file, &random::<32>()).is_none(), "fremder Schlüssel");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn randomness_differs_between_calls() {
        assert_ne!(random::<32>(), random::<32>());
    }
}
