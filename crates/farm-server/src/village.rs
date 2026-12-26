//! Dorfplatz im Server: Briefträger für den Ende-zu-Ende-verschlüsselten Chat (MLS) und „wer ist da“.
//!
//! Der Server sieht nur Geheimtext. Er gibt Commits und Nachrichten eine feste Reihenfolge (je Epoche genau ein Commit,
//! wer zuerst kommt), verteilt Schlüsselpakete und Willkommen und löscht alles nach [`RETENTION_SECS`].
//! Ablage in `<daten>/_social/`: `village.json` (Geräte, Epoche) und `log.jsonl` (Einträge, nur anhängen).
//! Der Betreiber steuert über `admin-inbox.jsonl` (schreibt `farm-server village …`), abgearbeitet bei der nächsten Anfrage.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use farm_session::village::{
    unb64, valid_device_id, ClaimRequest, CommitRequest, DeviceRequest, DeviceStatus, Entry, EntryKind, FoundRequest,
    Joiner, MessageRequest, Person, ReportRequest, SyncResponse, Welcome, KEY_PACKAGES_MAX, ONLINE_SECS, RETENTION_SECS,
};
use serde::{Deserialize, Serialize};

/// Größen in Base64-Zeichen. Ein Schlüsselpaket hat etwa 12 000, eine Nachricht etwa 7 000.
const KEY_PACKAGE_MAX_LEN: usize = 48_000;
const SIGNATURE_KEY_MAX_LEN: usize = 4_000;
const MESSAGE_MAX_LEN: usize = 24_000;
const COMMIT_MAX_LEN: usize = 1_500_000;
/// Einträge je Abruf
const PAGE: usize = 100;
/// Für Aufnahmen zuständig ist ein Mitglied, das sich vor höchstens so vielen Sekunden gemeldet hat.
const DUTY_SECS: u64 = 30;
/// Höchstzahl Geräte je Spieler (Schutz vor Überflutung)
const DEVICES_PER_PLAYER: usize = 4;
/// Geräte, die so lange nicht abgerufen haben, werden aus der Gruppe entfernt (Rechner weg, Datei gelöscht).
const STALE_DEVICE_SECS: u64 = 30 * 86_400;

#[derive(Debug, PartialEq, Eq)]
pub enum VillageError {
    /// Passt nicht zum Stand der Gruppe (Epoche veraltet, Gruppe schon da) → 409
    Conflict,
    /// Kein Schlüsselpaket, unbekanntes Ziel → 404
    NotFound,
    /// Gerät gehört einem anderen Spieler oder ist nicht Mitglied → 403
    Forbidden,
    Muted,
    BadRequest(String),
    Io(String),
}

impl From<io::Error> for VillageError {
    fn from(e: io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

fn bad(msg: &str) -> VillageError {
    VillageError::BadRequest(msg.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Device {
    player: String,
    status: DeviceStatus,
    signature_key: String,
    #[serde(default)]
    key_packages: VecDeque<String>,
    #[serde(default)]
    welcome: Option<Welcome>,
    /// Zeit des Willkommens (zum Aufräumen)
    #[serde(default)]
    welcome_at: u64,
    since: u64,
    /// Zuletzt abgerufen (auf eine Stunde genau gespeichert)
    #[serde(default)]
    seen: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    group: Option<String>,
    epoch: u64,
    next_seq: u64,
    devices: BTreeMap<String, Device>,
    /// Spieler → stumm bis (Serverzeit)
    #[serde(default)]
    muted: BTreeMap<String, u64>,
}

/// Auftrag des Betreibers (eine Zeile in `admin-inbox.jsonl`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum AdminOp {
    /// Alle Geräte des Spielers aus der Gruppe entfernen; er kann nicht wieder beitreten.
    Remove { player: String },
    /// Spieler darf bis `until` nicht schreiben (0 hebt auf).
    Mute { player: String, until: u64 },
    /// Nachricht löschen (Geheimtext weg, Clients blenden sie aus).
    Delete { seq: u64 },
    /// Gruppe auflösen; das nächste Gerät gründet sie neu (z. B. wenn alle Schlüssel weg sind).
    Reset,
    /// Dorf-Anzeige schreiben (Klartext, ohne Texte der Spieler)
    Notice { text: String },
}

/// Eine Meldung im Ablageordner des Betreibers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub at: u64,
    pub reporter: String,
    pub sender: String,
    pub sender_device: String,
    pub seq: u64,
    pub text: String,
    pub reason: String,
    /// Signatur des Absenders passt zum Text (mit dem beim Anmelden hinterlegten Schlüssel geprüft)
    pub verified: bool,
}

pub struct Village {
    dir: PathBuf,
    saved: Saved,
    entries: VecDeque<Entry>,
    seen_player: HashMap<String, u64>,
    seen_device: HashMap<String, u64>,
    last_prune: u64,
}

fn read_log(path: &Path) -> io::Result<VecDeque<Entry>> {
    match fs::read_to_string(path) {
        // eine halb geschriebene letzte Zeile (Absturz) wird übersprungen
        Ok(text) => Ok(text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(VecDeque::new()),
        Err(e) => Err(e),
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)
}

impl Village {
    pub fn open(data_dir: &Path, now: u64) -> io::Result<Self> {
        let dir = data_dir.join("_social");
        fs::create_dir_all(&dir)?;
        let saved = match fs::read_to_string(dir.join("village.json")) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| io::Error::other(format!("village.json beschädigt: {e}")))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Saved { next_seq: 1, ..Saved::default() },
            Err(e) => return Err(e),
        };
        let entries = read_log(&dir.join("log.jsonl"))?;
        let mut village = Self { dir, saved, entries, seen_player: HashMap::new(), seen_device: HashMap::new(), last_prune: 0 };
        village.saved.next_seq = village.saved.next_seq.max(village.entries.back().map_or(1, |e| e.seq + 1));
        village.prune(now)?;
        Ok(village)
    }

    /// Nur lesen (Verwaltungsbefehle neben dem laufenden Server): nichts wird aufgeräumt oder geschrieben.
    pub fn peek(data_dir: &Path) -> io::Result<Self> {
        let dir = data_dir.join("_social");
        let saved = match fs::read_to_string(dir.join("village.json")) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| io::Error::other(format!("village.json beschädigt: {e}")))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Saved { next_seq: 1, ..Saved::default() },
            Err(e) => return Err(e),
        };
        let entries = read_log(&dir.join("log.jsonl"))?;
        Ok(Self { dir, saved, entries, seen_player: HashMap::new(), seen_device: HashMap::new(), last_prune: 0 })
    }

    fn save(&self) -> io::Result<()> {
        write_atomic(&self.dir.join("village.json"), &serde_json::to_vec(&self.saved).map_err(io::Error::other)?)
    }

    fn append(&mut self, mut entry: Entry) -> io::Result<u64> {
        entry.seq = self.saved.next_seq;
        let mut line = serde_json::to_vec(&entry).map_err(io::Error::other)?;
        line.push(b'\n');
        OpenOptions::new().create(true).append(true).open(self.dir.join("log.jsonl"))?.write_all(&line)?;
        self.saved.next_seq += 1;
        self.entries.push_back(entry);
        Ok(self.saved.next_seq - 1)
    }

    fn rewrite_log(&self) -> io::Result<()> {
        let mut out = Vec::new();
        for e in &self.entries {
            out.extend(serde_json::to_vec(e).map_err(io::Error::other)?);
            out.push(b'\n');
        }
        write_atomic(&self.dir.join("log.jsonl"), &out)
    }

    /// Löscht Einträge und Willkommen, die älter als die Aufbewahrungsfrist sind (höchstens einmal je Stunde).
    pub fn prune(&mut self, now: u64) -> io::Result<()> {
        if now.saturating_sub(self.last_prune) < 3_600 && self.last_prune != 0 {
            return Ok(());
        }
        self.last_prune = now.max(1);
        let cutoff = now.saturating_sub(RETENTION_SECS);
        let before = self.entries.len();
        self.entries.retain(|e| e.at >= cutoff);
        let mut changed = false;
        for d in self.saved.devices.values_mut() {
            if d.welcome.is_some() && d.welcome_at < cutoff {
                d.welcome = None;
                changed = true;
            }
        }
        self.saved.muted.retain(|_, until| *until > now);
        // Verwaiste Geräte: Mitglieder entfernen lassen, wartende vergessen
        let stale = now.saturating_sub(STALE_DEVICE_SECS);
        for d in self.saved.devices.values_mut().filter(|d| d.seen.max(d.since) < stale) {
            if d.status == DeviceStatus::Member {
                d.status = DeviceStatus::Removing;
                changed = true;
            }
        }
        let count = self.saved.devices.len();
        self.saved.devices.retain(|_, d| !(d.status == DeviceStatus::Pending && d.seen.max(d.since) < stale));
        changed |= count != self.saved.devices.len();
        if changed {
            self.dissolve_if_orphaned()?;
        }
        if self.entries.len() != before {
            self.rewrite_log()?;
        }
        if changed {
            self.save()?;
        }
        Ok(())
    }

    /// Merkt, dass der Spieler (und ggf. sein Gerät) gerade aktiv ist.
    pub fn touch(&mut self, player: &str, device: Option<&str>, now: u64) {
        self.seen_player.insert(player.to_string(), now);
        if let Some(d) = device {
            if self.saved.devices.get(d).is_some_and(|dev| dev.player == player) {
                self.seen_device.insert(d.to_string(), now);
            }
        }
    }

    fn own_device(&self, player: &str, device: &str) -> Result<&Device, VillageError> {
        match self.saved.devices.get(device) {
            Some(d) if d.player == player => Ok(d),
            _ => Err(VillageError::Forbidden),
        }
    }

    fn member(&self, player: &str, device: &str) -> Result<&Device, VillageError> {
        let d = self.own_device(player, device)?;
        if d.status == DeviceStatus::Member { Ok(d) } else { Err(VillageError::Forbidden) }
    }

    pub fn register_device(&mut self, player: &str, request: DeviceRequest, now: u64) -> Result<DeviceStatus, VillageError> {
        if !valid_device_id(&request.device) {
            return Err(bad("Gerätekennung ungültig"));
        }
        if request.signature_key.len() > SIGNATURE_KEY_MAX_LEN || unb64(&request.signature_key).is_none_or(|k| k.is_empty()) {
            return Err(bad("Signaturschlüssel ungültig"));
        }
        if request.key_packages.len() > KEY_PACKAGES_MAX
            || request.key_packages.iter().any(|k| k.len() > KEY_PACKAGE_MAX_LEN || unb64(k).is_none_or(|b| b.is_empty()))
        {
            return Err(bad("Schlüsselpakete ungültig"));
        }
        let status = match self.saved.devices.get_mut(&request.device) {
            Some(d) if d.player != player => return Err(VillageError::Forbidden),
            Some(d) => {
                if request.reset {
                    // Schlüssel verloren: alte Pakete und das alte Willkommen taugen nichts mehr.
                    d.status = match d.status {
                        DeviceStatus::Member => DeviceStatus::Rejoin,
                        other => other,
                    };
                    d.key_packages.clear();
                    d.welcome = None;
                    d.signature_key = request.signature_key;
                } else if d.signature_key != request.signature_key {
                    return Err(bad("Signaturschlüssel geändert; Gerät muss neu beitreten (reset)"));
                }
                for k in request.key_packages {
                    d.key_packages.push_back(k);
                }
                while d.key_packages.len() > KEY_PACKAGES_MAX {
                    d.key_packages.pop_front();
                }
                d.status
            }
            None => {
                let mine = self.saved.devices.values().filter(|d| d.player == player && d.status != DeviceStatus::Removed).count();
                if mine >= DEVICES_PER_PLAYER {
                    return Err(bad("Zu viele Geräte für diesen Spieler"));
                }
                // Wer ausgeschlossen wurde, kommt auch mit einem neuen Gerät nicht wieder hinein.
                let excluded = self.saved.devices.values().any(|d| d.player == player && matches!(d.status, DeviceStatus::Removing | DeviceStatus::Removed))
                    && !self.saved.devices.values().any(|d| d.player == player && d.status == DeviceStatus::Member);
                let status = if excluded { DeviceStatus::Removed } else { DeviceStatus::Pending };
                let device = Device {
                    player: player.to_string(),
                    status,
                    signature_key: request.signature_key,
                    key_packages: request.key_packages.into_iter().take(KEY_PACKAGES_MAX).collect(),
                    welcome: None,
                    welcome_at: 0,
                    since: now,
                    seen: now,
                };
                self.saved.devices.insert(request.device.clone(), device);
                status
            }
        };
        self.dissolve_if_orphaned()?;
        self.save()?;
        Ok(self.saved.devices.get(&request.device).map_or(status, |d| d.status))
    }

    /// Ohne ein einziges Mitglied kann niemand mehr aufnehmen: Gruppe auflösen, das nächste Gerät gründet neu.
    fn dissolve_if_orphaned(&mut self) -> io::Result<()> {
        if self.saved.group.is_some() && !self.saved.devices.values().any(|d| d.status == DeviceStatus::Member) {
            self.dissolve()?;
        }
        Ok(())
    }

    fn dissolve(&mut self) -> io::Result<()> {
        self.saved.group = None;
        self.saved.epoch = 0;
        for d in self.saved.devices.values_mut() {
            d.welcome = None;
            if matches!(d.status, DeviceStatus::Member | DeviceStatus::Rejoin) {
                d.status = DeviceStatus::Pending;
            }
            if d.status == DeviceStatus::Removing {
                d.status = DeviceStatus::Removed;
            }
        }
        // Alte Einträge kann ohnehin niemand mehr lesen.
        self.entries.retain(|e| e.kind == EntryKind::Notice);
        self.rewrite_log()
    }

    pub fn found(&mut self, player: &str, request: &FoundRequest) -> Result<u64, VillageError> {
        let device = self.own_device(player, &request.device)?;
        if request.group.is_empty() || request.group.len() > 64 || !request.group.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(bad("Gruppen-ID ungültig"));
        }
        if self.saved.group.is_some() || device.status != DeviceStatus::Pending {
            return Err(VillageError::Conflict);
        }
        self.saved.group = Some(request.group.clone());
        self.saved.epoch = 0;
        if let Some(d) = self.saved.devices.get_mut(&request.device) {
            d.status = DeviceStatus::Member;
            d.key_packages.clear();
        }
        self.save()?;
        Ok(self.saved.next_seq - 1)
    }

    pub fn claim(&mut self, player: &str, request: &ClaimRequest) -> Result<String, VillageError> {
        self.member(player, &request.device)?;
        let target = self.saved.devices.get_mut(&request.target).ok_or(VillageError::NotFound)?;
        if target.status != DeviceStatus::Pending {
            return Err(VillageError::NotFound);
        }
        let key_package = target.key_packages.pop_front().ok_or(VillageError::NotFound)?;
        self.save()?;
        Ok(key_package)
    }

    pub fn commit(&mut self, player: &str, request: CommitRequest, now: u64) -> Result<u64, VillageError> {
        self.member(player, &request.device)?;
        if self.saved.group.is_none() || request.epoch != self.saved.epoch {
            return Err(VillageError::Conflict);
        }
        if request.commit.len() > COMMIT_MAX_LEN || unb64(&request.commit).is_none() {
            return Err(bad("Commit ungültig"));
        }
        if request.welcome.as_ref().is_some_and(|w| w.len() > COMMIT_MAX_LEN || unb64(w).is_none()) {
            return Err(bad("Willkommen ungültig"));
        }
        if !request.added.is_empty() && request.welcome.is_none() {
            return Err(bad("Aufnahme ohne Willkommen"));
        }
        for added in &request.added {
            if self.saved.devices.get(added).is_none_or(|d| d.status != DeviceStatus::Pending) {
                return Err(VillageError::Conflict);
            }
        }
        // Entfernen darf man nur, wen der Server dafür vorgesehen hat; unbekannte Geräte (alte Blätter) sind erlaubt.
        for removed in &request.removed {
            if self.saved.devices.get(removed).is_some_and(|d| d.status == DeviceStatus::Member) {
                return Err(VillageError::Conflict);
            }
        }
        let seq = self.append(Entry {
            seq: 0,
            at: now,
            kind: EntryKind::Commit,
            device: request.device.clone(),
            player: player.to_string(),
            epoch: request.epoch,
            data: request.commit,
            cid: String::new(),
            text: String::new(),
            target: 0,
        })?;
        self.saved.epoch += 1;
        for removed in &request.removed {
            if let Some(d) = self.saved.devices.get_mut(removed) {
                d.status = match d.status {
                    DeviceStatus::Rejoin | DeviceStatus::Pending => DeviceStatus::Pending,
                    _ => DeviceStatus::Removed,
                };
            }
        }
        for added in &request.added {
            if let Some(d) = self.saved.devices.get_mut(added) {
                d.status = DeviceStatus::Member;
                d.welcome = request.welcome.clone().map(|data| Welcome { after_seq: seq, data });
                d.welcome_at = now;
            }
        }
        self.save()?;
        Ok(seq)
    }

    pub fn message(&mut self, player: &str, request: MessageRequest, now: u64) -> Result<u64, VillageError> {
        self.member(player, &request.device)?;
        if self.saved.muted.get(player).is_some_and(|&until| until > now) {
            return Err(VillageError::Muted);
        }
        if request.cid.is_empty() || request.cid.len() > 64 || !request.cid.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(bad("Nachrichtenkennung ungültig"));
        }
        if let Some(existing) = self.entries.iter().find(|e| e.kind == EntryKind::Message && e.device == request.device && e.cid == request.cid) {
            return Ok(existing.seq); // schon angekommen (Antwort ging verloren)
        }
        if request.epoch != self.saved.epoch {
            return Err(VillageError::Conflict);
        }
        if request.data.len() > MESSAGE_MAX_LEN || unb64(&request.data).is_none() {
            return Err(bad("Nachricht zu groß oder ungültig"));
        }
        Ok(self.append(Entry {
            seq: 0,
            at: now,
            kind: EntryKind::Message,
            device: request.device,
            player: player.to_string(),
            epoch: request.epoch,
            data: request.data,
            cid: request.cid,
            text: String::new(),
            target: 0,
        })?)
    }

    /// Dorf-Anzeige (Klartext vom Server).
    pub fn notice(&mut self, text: &str, now: u64) -> io::Result<u64> {
        let text: String = text.chars().filter(|c| !c.is_control()).take(200).collect();
        self.append(Entry { seq: 0, at: now, kind: EntryKind::Notice, device: String::new(), player: String::new(), epoch: self.saved.epoch, data: String::new(), cid: String::new(), text, target: 0 })
    }

    pub fn report(&mut self, player: &str, request: ReportRequest, now: u64) -> Result<u64, VillageError> {
        self.own_device(player, &request.device)?;
        let entry = self.entries.iter().find(|e| e.seq == request.seq && e.kind == EntryKind::Message).ok_or(VillageError::NotFound)?;
        if entry.device != request.sender_device || entry.cid != request.cid {
            return Err(bad("Meldung passt nicht zur Nachricht"));
        }
        let sender = entry.player.clone();
        let group = self.saved.group.clone().unwrap_or_default();
        let text: String = request.text.chars().take(400).collect();
        let verified = self.saved.devices.get(&request.sender_device).is_some_and(|d| {
            crate::verify::ml_dsa44(&d.signature_key, &farm_session::village::signed_text(&group, &request.cid, &text), &request.signature)
        });
        let report = Report {
            at: now,
            reporter: player.to_string(),
            sender,
            sender_device: request.sender_device,
            seq: request.seq,
            text,
            reason: request.reason.chars().filter(|c| !c.is_control()).take(200).collect(),
            verified,
        };
        let mut line = serde_json::to_vec(&report).map_err(io::Error::other)?;
        line.push(b'\n');
        OpenOptions::new().create(true).append(true).open(self.dir.join("reports.jsonl"))?.write_all(&line)?;
        Ok(request.seq)
    }

    fn delete(&mut self, seq: u64, now: u64) -> io::Result<()> {
        let mut found = false;
        for e in self.entries.iter_mut().filter(|e| e.seq == seq && e.kind == EntryKind::Message) {
            e.data.clear();
            found = true;
        }
        if found {
            self.rewrite_log()?;
            let epoch = self.saved.epoch;
            self.append(Entry { seq: 0, at: now, kind: EntryKind::Delete, device: String::new(), player: String::new(), epoch, data: String::new(), cid: String::new(), text: String::new(), target: seq })?;
        }
        Ok(())
    }

    pub fn apply_admin(&mut self, op: AdminOp, now: u64) -> io::Result<()> {
        match op {
            AdminOp::Remove { player } => {
                for d in self.saved.devices.values_mut().filter(|d| d.player == player) {
                    d.status = match d.status {
                        DeviceStatus::Member | DeviceStatus::Rejoin => DeviceStatus::Removing,
                        _ => DeviceStatus::Removed,
                    };
                    d.key_packages.clear();
                    d.welcome = None;
                }
                self.dissolve_if_orphaned()?;
                self.save()
            }
            AdminOp::Mute { player, until } => {
                if until > now {
                    self.saved.muted.insert(player, until);
                } else {
                    self.saved.muted.remove(&player);
                }
                self.save()
            }
            AdminOp::Delete { seq } => self.delete(seq, now),
            AdminOp::Reset => {
                self.dissolve()?;
                self.save()
            }
            AdminOp::Notice { text } => self.notice(&text, now).map(|_| ()),
        }
    }

    /// Arbeitet Aufträge des Betreibers ab (`admin-inbox.jsonl`), falls welche da sind.
    pub fn process_inbox(&mut self, now: u64) -> io::Result<()> {
        let inbox = self.dir.join("admin-inbox.jsonl");
        if !inbox.exists() {
            return Ok(());
        }
        let work = self.dir.join("admin-inbox.processing");
        fs::rename(&inbox, &work)?;
        let text = fs::read_to_string(&work)?;
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            match serde_json::from_str::<AdminOp>(line) {
                Ok(op) => self.apply_admin(op, now)?,
                Err(e) => eprintln!("Dorfplatz: Auftrag nicht lesbar ({e}): {line}"),
            }
        }
        fs::remove_file(&work)
    }

    /// Stand für ein Gerät: neue Einträge ab `since`, wer da ist, was zu tun ist. `names` sind alle Spieler (ID, Name).
    pub fn sync(&mut self, player: &str, device: &str, since: u64, now: u64, chat: bool, names: &[(String, String)]) -> SyncResponse {
        self.touch(player, Some(device), now);
        let status = self.saved.devices.get(device).filter(|d| d.player == player).map(|d| d.status);
        if let Some(d) = self.saved.devices.get_mut(device).filter(|d| d.player == player && now.saturating_sub(d.seen) >= 3_600) {
            d.seen = now;
            let _ = self.save();
        }
        // Willkommen ist angekommen, sobald das Gerät dahinter weiterliest.
        if let Some(d) = self.saved.devices.get_mut(device).filter(|d| d.player == player) {
            if d.welcome.as_ref().is_some_and(|w| since >= w.after_seq) {
                d.welcome = None;
                let _ = self.save();
            }
        }
        let welcome = self.saved.devices.get(device).filter(|d| d.player == player).and_then(|d| d.welcome.clone());
        let entries: Vec<Entry> = if chat { self.entries.iter().filter(|e| e.seq > since).take(PAGE + 1).cloned().collect() } else { Vec::new() };
        let more = entries.len() > PAGE;
        let entries = entries.into_iter().take(PAGE).collect();
        let duty = status == Some(DeviceStatus::Member)
            && self
                .saved
                .devices
                .iter()
                .filter(|(id, d)| d.status == DeviceStatus::Member && self.seen_device.get(*id).is_some_and(|&t| now.saturating_sub(t) <= DUTY_SECS))
                .map(|(id, _)| id)
                .min()
                .is_some_and(|first| first == device);
        let people = names
            .iter()
            .map(|(id, name)| Person {
                player: id.clone(),
                name: name.clone(),
                online: self.seen_player.get(id).is_some_and(|&t| now.saturating_sub(t) <= ONLINE_SECS),
                devices: self.saved.devices.iter().filter(|(_, d)| &d.player == id && d.status == DeviceStatus::Member).map(|(k, _)| k.clone()).collect(),
            })
            .collect();
        SyncResponse {
            server_time: now,
            player: player.to_string(),
            chat,
            group: self.saved.group.clone(),
            epoch: self.saved.epoch,
            status,
            welcome,
            entries,
            more,
            first_seq: self.entries.front().map_or(self.saved.next_seq, |e| e.seq),
            last_seq: self.saved.next_seq - 1,
            duty,
            to_add: self
                .saved
                .devices
                .iter()
                .filter(|(_, d)| d.status == DeviceStatus::Pending && !d.key_packages.is_empty())
                .map(|(k, d)| Joiner { device: k.clone(), player: d.player.clone() })
                .collect(),
            to_remove: self.saved.devices.iter().filter(|(_, d)| matches!(d.status, DeviceStatus::Rejoin | DeviceStatus::Removing)).map(|(k, _)| k.clone()).collect(),
            people,
            key_packages_left: self.saved.devices.get(device).filter(|d| d.player == player).map_or(0, |d| d.key_packages.len()),
            muted_until: self.saved.muted.get(player).copied().filter(|&t| t > now),
        }
    }

    /// Für `farm-server village status`.
    pub fn summary(&self) -> String {
        let count = |s: DeviceStatus| self.saved.devices.values().filter(|d| d.status == s).count();
        format!(
            "Gruppe: {}\nEpoche: {}\nGeräte: {} Mitglied, {} wartend, {} Neuaufnahme, {} wird entfernt, {} entfernt\nEinträge: {} (Nr. {} bis {})\nStumm: {}",
            self.saved.group.as_deref().unwrap_or("noch nicht gegründet"),
            self.saved.epoch,
            count(DeviceStatus::Member),
            count(DeviceStatus::Pending),
            count(DeviceStatus::Rejoin),
            count(DeviceStatus::Removing),
            count(DeviceStatus::Removed),
            self.entries.len(),
            self.entries.front().map_or(0, |e| e.seq),
            self.entries.back().map_or(0, |e| e.seq),
            self.saved.muted.len(),
        )
    }

    /// Einträge für `farm-server chat list` (nur Metadaten, Inhalte sind verschlüsselt).
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }
}

/// Schreibt einen Auftrag in den Eingang (Verwaltungsbefehl; der laufende Server arbeitet ihn ab).
pub fn queue_admin(data_dir: &Path, op: &AdminOp) -> io::Result<()> {
    let dir = data_dir.join("_social");
    fs::create_dir_all(&dir)?;
    let mut line = serde_json::to_vec(op).map_err(io::Error::other)?;
    line.push(b'\n');
    OpenOptions::new().create(true).append(true).open(dir.join("admin-inbox.jsonl"))?.write_all(&line)
}

/// Gespeicherte Meldungen (für `farm-server village reports`).
pub fn reports(data_dir: &Path) -> io::Result<Vec<Report>> {
    match fs::read_to_string(data_dir.join("_social").join("reports.jsonl")) {
        Ok(text) => Ok(text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use farm_session::village::b64;

    const A: &str = "aaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbb";
    const C: &str = "cccccccccccccccc";

    fn device(id: &str, kps: usize) -> DeviceRequest {
        DeviceRequest { device: id.into(), signature_key: b64(id.as_bytes()), key_packages: (0..kps).map(|i| b64(&[i as u8 + 1])).collect(), reset: false }
    }

    fn names() -> Vec<(String, String)> {
        vec![("p1".into(), "Erna".into()), ("p2".into(), "Ida".into()), ("p3".into(), "Frieda".into())]
    }

    fn commit(device: &str, epoch: u64, added: &[&str], removed: &[&str]) -> CommitRequest {
        CommitRequest {
            device: device.into(),
            epoch,
            commit: b64(b"commit"),
            welcome: (!added.is_empty()).then(|| b64(b"welcome")),
            added: added.iter().map(|s| s.to_string()).collect(),
            removed: removed.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn msg(device: &str, epoch: u64, cid: &str) -> MessageRequest {
        MessageRequest { device: device.into(), epoch, cid: cid.into(), data: b64(b"geheim") }
    }

    /// Erna gründet, Ida wird aufgenommen.
    fn two_members(dir: &Path) -> Village {
        let mut v = Village::open(dir, 1_000).unwrap();
        assert_eq!(v.register_device("p1", device(A, 2), 1_000).unwrap(), DeviceStatus::Pending);
        v.found("p1", &FoundRequest { device: A.into(), group: "abcd".into() }).unwrap();
        v.register_device("p2", device(B, 2), 1_000).unwrap();
        v.claim("p1", &ClaimRequest { device: A.into(), target: B.into() }).unwrap();
        v.commit("p1", commit(A, 0, &[B], &[]), 1_001).unwrap();
        v
    }

    #[test]
    fn the_first_device_founds_the_group_and_adds_the_next() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = two_members(dir.path());
        let s = v.sync("p2", B, 0, 1_002, true, &names());
        assert_eq!(s.status, Some(DeviceStatus::Member));
        assert_eq!(s.group.as_deref(), Some("abcd"));
        assert_eq!(s.epoch, 1);
        let welcome = s.welcome.expect("Willkommen für Ida");
        assert_eq!(welcome.after_seq, 1);
        // Sobald Ida hinter dem Willkommen weiterliest, ist es weg.
        assert!(v.sync("p2", B, 1, 1_003, true, &names()).welcome.is_none());
    }

    #[test]
    fn only_one_founder_and_only_commits_on_the_current_epoch() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = two_members(dir.path());
        v.register_device("p3", device(C, 1), 1_000).unwrap();
        assert_eq!(v.found("p3", &FoundRequest { device: C.into(), group: "ffff".into() }), Err(VillageError::Conflict));
        assert_eq!(v.commit("p2", commit(B, 0, &[], &[]), 1_005), Err(VillageError::Conflict), "Epoche 0 ist vorbei");
        assert!(v.commit("p2", commit(B, 1, &[], &[]), 1_005).is_ok());
        assert_eq!(v.commit("p1", commit(A, 1, &[], &[]), 1_005), Err(VillageError::Conflict), "zweiter Commit auf dieselbe Epoche");
    }

    #[test]
    fn messages_need_membership_the_current_epoch_and_are_deduplicated() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = two_members(dir.path());
        v.register_device("p3", device(C, 1), 1_000).unwrap();
        assert_eq!(v.message("p3", msg(C, 1, "x1"), 1_010), Err(VillageError::Forbidden), "noch nicht aufgenommen");
        assert_eq!(v.message("p1", msg(B, 1, "x1"), 1_010), Err(VillageError::Forbidden), "fremdes Gerät");
        assert_eq!(v.message("p1", msg(A, 0, "x1"), 1_010), Err(VillageError::Conflict));
        let seq = v.message("p1", msg(A, 1, "x1"), 1_010).unwrap();
        assert_eq!(v.message("p1", msg(A, 1, "x1"), 1_011).unwrap(), seq, "doppelt geschickt zählt einmal");
        let s = v.sync("p2", B, 1, 1_012, true, &names());
        assert_eq!(s.entries.len(), 1);
        assert_eq!(s.entries[0].kind, EntryKind::Message);
    }

    #[test]
    fn key_packages_are_handed_out_once_and_only_to_members() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = two_members(dir.path());
        v.register_device("p3", device(C, 2), 1_000).unwrap();
        assert_eq!(v.claim("p3", &ClaimRequest { device: C.into(), target: C.into() }), Err(VillageError::Forbidden));
        assert!(v.claim("p2", &ClaimRequest { device: B.into(), target: C.into() }).is_ok());
        assert!(v.claim("p2", &ClaimRequest { device: B.into(), target: C.into() }).is_ok());
        assert_eq!(v.claim("p2", &ClaimRequest { device: B.into(), target: C.into() }), Err(VillageError::NotFound));
        assert_eq!(v.sync("p3", C, 0, 1_003, true, &names()).key_packages_left, 0);
    }

    #[test]
    fn a_device_cannot_be_taken_over_by_another_player() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = two_members(dir.path());
        assert_eq!(v.register_device("p3", device(A, 1), 1_000), Err(VillageError::Forbidden));
        assert_eq!(v.sync("p3", A, 0, 1_000, true, &names()).status, None);
    }

    #[test]
    fn a_device_that_lost_its_keys_is_removed_and_added_again() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = two_members(dir.path());
        let mut again = device(B, 1);
        again.reset = true;
        again.signature_key = b64(b"neu");
        assert_eq!(v.register_device("p2", again, 1_100).unwrap(), DeviceStatus::Rejoin);
        let s = v.sync("p1", A, 0, 1_100, true, &names());
        assert_eq!(s.to_remove, vec![B.to_string()]);
        assert!(s.duty);
        v.commit("p1", commit(A, 1, &[], &[B]), 1_101).unwrap();
        let s = v.sync("p1", A, 0, 1_102, true, &names());
        assert_eq!(s.to_add, vec![Joiner { device: B.into(), player: "p2".into() }], "danach wartet Ida auf die Aufnahme");
        v.claim("p1", &ClaimRequest { device: A.into(), target: B.into() }).unwrap();
        v.commit("p1", commit(A, 2, &[B], &[]), 1_103).unwrap();
        assert_eq!(v.sync("p2", B, 0, 1_104, true, &names()).status, Some(DeviceStatus::Member));
    }

    #[test]
    fn members_may_only_remove_whom_the_server_named() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = two_members(dir.path());
        assert_eq!(v.commit("p1", commit(A, 1, &[], &[B]), 1_100), Err(VillageError::Conflict));
        assert!(v.commit("p1", commit(A, 1, &[], &["0000000000000000"]), 1_100).is_ok(), "altes unbekanntes Blatt");
    }

    #[test]
    fn removal_by_the_operator_mutes_and_excludes_for_good() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = two_members(dir.path());
        queue_admin(dir.path(), &AdminOp::Remove { player: "p2".into() }).unwrap();
        v.process_inbox(1_100).unwrap();
        assert_eq!(v.sync("p1", A, 0, 1_100, true, &names()).to_remove, vec![B.to_string()]);
        v.commit("p1", commit(A, 1, &[], &[B]), 1_101).unwrap();
        assert_eq!(v.sync("p2", B, 0, 1_102, true, &names()).status, Some(DeviceStatus::Removed));
        assert_eq!(v.message("p2", msg(B, 2, "x"), 1_103), Err(VillageError::Forbidden));
        // Auch ein neues Gerät hilft nicht.
        assert_eq!(v.register_device("p2", device("dddddddddddddddd", 1), 1_104).unwrap(), DeviceStatus::Removed);
    }

    #[test]
    fn muted_players_cannot_write_until_the_time_is_over() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = two_members(dir.path());
        v.apply_admin(AdminOp::Mute { player: "p1".into(), until: 2_000 }, 1_100).unwrap();
        assert_eq!(v.message("p1", msg(A, 1, "x"), 1_500), Err(VillageError::Muted));
        assert_eq!(v.sync("p1", A, 0, 1_500, true, &names()).muted_until, Some(2_000));
        assert!(v.message("p1", msg(A, 1, "x"), 2_001).is_ok());
    }

    #[test]
    fn everything_is_deleted_after_seven_days_and_survives_a_restart_until_then() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = two_members(dir.path());
        v.message("p1", msg(A, 1, "x"), 2_000).unwrap();
        drop(v);
        let mut v = Village::open(dir.path(), 1_001 + RETENTION_SECS - 10).unwrap();
        assert_eq!(v.sync("p2", B, 0, 2_100, true, &names()).entries.len(), 2, "Neustart: alles noch da");
        drop(v);
        let mut v = Village::open(dir.path(), 2_000 + RETENTION_SECS + 10).unwrap();
        let s = v.sync("p2", B, 0, 2_000 + RETENTION_SECS + 10, true, &names());
        assert!(s.entries.is_empty(), "nach 7 Tagen gelöscht");
        assert_eq!(s.first_seq, 3, "die Nummern laufen weiter");
        assert!(!fs::read_to_string(dir.path().join("_social/log.jsonl")).unwrap().contains("Z2VoZWlt"), "auch aus der Datei");
    }

    #[test]
    fn devices_that_never_come_back_are_removed_after_thirty_days() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = two_members(dir.path());
        v.register_device("p3", device(C, 1), 1_000).unwrap();
        let later = 1_000 + STALE_DEVICE_SECS - 100;
        v.sync("p1", A, 0, later, true, &names());
        v.prune(later + 3_600 * 2).unwrap();
        let s = v.sync("p1", A, 0, later + 7_300, true, &names());
        assert_eq!(s.to_remove, vec![B.to_string()], "Idas Gerät war 30 Tage still");
        assert!(s.to_add.is_empty(), "Friedas wartendes Gerät ist vergessen");
    }

    #[test]
    fn deleting_removes_the_ciphertext_and_tells_the_clients() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = two_members(dir.path());
        let seq = v.message("p1", msg(A, 1, "x"), 1_100).unwrap();
        v.apply_admin(AdminOp::Delete { seq }, 1_200).unwrap();
        let s = v.sync("p2", B, 1, 1_201, true, &names());
        assert!(s.entries[0].data.is_empty());
        assert_eq!(s.entries[1].kind, EntryKind::Delete);
        assert_eq!(s.entries[1].target, seq);
    }

    #[test]
    fn duty_goes_to_one_recently_seen_member() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = two_members(dir.path());
        assert!(v.sync("p1", A, 0, 1_100, true, &names()).duty);
        assert!(!v.sync("p2", B, 0, 1_100, true, &names()).duty, "A kommt zuerst");
        assert!(v.sync("p2", B, 0, 1_200, true, &names()).duty, "A war zu lange still");
    }

    #[test]
    fn presence_lists_who_was_active_in_the_last_minutes() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = two_members(dir.path());
        v.touch("p3", None, 1_000);
        let s = v.sync("p1", A, 0, 1_000 + ONLINE_SECS + 1, true, &names());
        let online: Vec<&str> = s.people.iter().filter(|p| p.online).map(|p| p.name.as_str()).collect();
        assert_eq!(online, vec!["Erna"], "Frieda war zu lange weg");
        assert_eq!(s.people[1].devices, vec![B.to_string()]);
    }

    #[test]
    fn without_any_member_the_group_dissolves_and_can_be_founded_again() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = two_members(dir.path());
        for (p, d) in [("p1", A), ("p2", B)] {
            let mut r = device(d, 1);
            r.reset = true;
            v.register_device(p, r, 1_100).unwrap();
        }
        let s = v.sync("p1", A, 0, 1_101, true, &names());
        assert_eq!(s.group, None);
        assert_eq!(s.status, Some(DeviceStatus::Pending));
        assert!(v.found("p1", &FoundRequest { device: A.into(), group: "beef".into() }).is_ok());
    }

    #[test]
    fn with_chat_off_presence_still_works_but_no_entries_flow() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = two_members(dir.path());
        v.message("p1", msg(A, 1, "x"), 1_100).unwrap();
        let s = v.sync("p2", B, 0, 1_101, false, &names());
        assert!(!s.chat);
        assert!(s.entries.is_empty());
        assert!(s.people[1].online, "Ida hat gerade abgerufen");
    }

    #[test]
    fn bad_input_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = Village::open(dir.path(), 0).unwrap();
        assert!(matches!(v.register_device("p1", device("kurz", 1), 0), Err(VillageError::BadRequest(_))));
        let mut d = device(A, 1);
        d.key_packages = vec!["%%%".into()];
        assert!(matches!(v.register_device("p1", d, 0), Err(VillageError::BadRequest(_))));
        let mut d = device(A, 0);
        d.key_packages = vec![b64(&[1]); KEY_PACKAGES_MAX + 1];
        assert!(matches!(v.register_device("p1", d, 0), Err(VillageError::BadRequest(_))));
        v.register_device("p1", device(A, 1), 0).unwrap();
        assert!(matches!(v.found("p1", &FoundRequest { device: A.into(), group: "../x".into() }), Err(VillageError::BadRequest(_))));
    }
}
