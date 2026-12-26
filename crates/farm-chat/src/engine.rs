//! Stand eines Geräts im Dorfplatz und der Abgleich mit dem Server.
//!
//! Ablauf je [`Chat::tick`]: abrufen → (anmelden | beitreten | gründen) → Einträge der Reihe nach verarbeiten
//! (Commits anwenden, Nachrichten entschlüsseln) → eigenen offenen Commit klären → Aufgaben als zuständiges Gerät
//! (entfernen, aufnehmen, Schlüssel erneuern) → eine Nachricht aus dem Ausgang senden.
//! Geht etwas Grundsätzliches schief (Einträge verpasst, Commit nicht lesbar), tritt das Gerät mit neuen Schlüsseln
//! neu bei; der Verlauf auf dem Gerät bleibt.

use std::collections::{BTreeMap, HashSet};

use farm_session::village::{
    b64, member_identity, parse_identity, signed_text, unb64, ClaimRequest, CommitRequest, DeviceRequest, DeviceStatus, Entry,
    EntryKind, FoundRequest, MessageRequest, Person, ReportRequest, SyncResponse, Welcome, MESSAGE_MAX_CHARS, RETENTION_SECS,
};
use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _};
use openmls::prelude::*;
use openmls_basic_credential::SignatureKeyPair;
use openmls_traits::crypto::OpenMlsCrypto;
use openmls_traits::signatures::Signer;
use openmls_traits::types::SignatureScheme;
use openmls_traits::OpenMlsProvider;
use serde::{Deserialize, Serialize};

use crate::payload::{clean, Payload};
use crate::provider::Provider;
use crate::safety;
use crate::transport::{NetError, Transport};

/// X25519 + ML-KEM-768 (hybrid), ChaCha20-Poly1305, SHA-384, ML-DSA-44.
pub const CIPHERSUITE: Ciphersuite = Ciphersuite::MLS_128_MLKEM768X25519_CHACHA20POLY1305_SHA384_MLDSA44;
const SIGNATURE: SignatureScheme = SignatureScheme::MLDSA44;
const FILE_VERSION: u32 = 1;
/// So viele Schlüsselpakete legt ein wartendes Gerät auf einmal hin.
const KEY_PACKAGES_UPLOAD: usize = 3;
/// Höchstens so viele Nachrichten warten im Ausgang.
const OUTBOX_MAX: usize = 5;
/// So oft erneuert jedes Gerät seine Schlüssel (Heilung nach Kompromittierung).
const SELF_UPDATE_SECS: u64 = 7 * 86_400;
/// So viele Geräte nimmt das zuständige Gerät mit einem Commit auf.
const ADD_BATCH: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatError {
    Net(NetError),
    /// Fehler in der MLS-Verarbeitung (das Gerät tritt dann neu bei)
    Mls(String),
    /// Eingabe nicht zulässig (leer, Ausgang voll, Datei beschädigt …)
    Input(String),
}

impl std::fmt::Display for ChatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Net(e) => write!(f, "{e}"),
            Self::Mls(e) => write!(f, "Verschlüsselung: {e}"),
            Self::Input(e) => write!(f, "{e}"),
        }
    }
}

impl From<NetError> for ChatError {
    fn from(e: NetError) -> Self {
        Self::Net(e)
    }
}

fn mls(e: impl std::fmt::Debug) -> ChatError {
    ChatError::Mls(format!("{e:?}"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    text.len().is_multiple_of(2).then_some(())?;
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok()).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    /// Nachricht eines Spielers (Ende-zu-Ende)
    Chat,
    /// Dorf-Anzeige vom Server (nicht Ende-zu-Ende, ohne Texte der Spieler)
    Notice,
    /// Hinweis dieses Geräts (Schlüsselwechsel, Beitritt, Fehler)
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    /// Nummer beim Server (0 bei eigenen Hinweisen)
    pub seq: u64,
    /// Serverzeit
    pub at: u64,
    pub kind: LineKind,
    #[serde(default)]
    pub player: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub device: String,
    pub text: String,
    #[serde(default)]
    pub mine: bool,
    #[serde(default)]
    pub cid: String,
    /// Signatur des Absenders über den Text (für Meldungen)
    #[serde(default)]
    pub signature: String,
}

/// Wo das Gerät gerade steht (für die Anzeige).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    /// Noch nicht abgeglichen
    Starting,
    /// Server hat den Chat abgeschaltet
    ChatOff,
    /// Angemeldet, wartet auf Aufnahme durch ein anderes Gerät
    Joining,
    Ready,
    /// Vom Betreiber ausgeschlossen
    Removed,
    Offline(String),
}

/// Ergebnis eines Abgleichs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tick {
    /// Neue Zeilen im Verlauf
    pub new_lines: usize,
    /// Es gibt sofort mehr zu tun (nächsten Abgleich nicht lange aufschieben)
    pub more: bool,
}

/// Mitglied für die Anzeige „Dorfplatz → Mitglieder“.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberInfo {
    pub player: String,
    pub name: String,
    pub devices: usize,
    pub safety_number: String,
    pub online: bool,
    pub me: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Outgoing {
    cid: String,
    text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PendingCommit {
    epoch: u64,
    commit: String,
    #[serde(default)]
    welcome: Option<String>,
    #[serde(default)]
    added: Vec<String>,
    #[serde(default)]
    removed: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Saved {
    version: u32,
    device: String,
    #[serde(default)]
    player: String,
    signature_public: String,
    #[serde(default)]
    storage: BTreeMap<String, String>,
    #[serde(default)]
    group: Option<String>,
    #[serde(default)]
    cursor: u64,
    #[serde(default)]
    pending: Option<PendingCommit>,
    #[serde(default)]
    outbox: Vec<Outgoing>,
    #[serde(default)]
    lines: Vec<Line>,
    /// Bekannte Schlüssel je „Spieler:Gerät“ (Fingerabdruck), für Warnungen bei Wechseln
    #[serde(default)]
    known_keys: BTreeMap<String, String>,
    /// Beim nächsten Anmelden „reset“ schicken (Schlüssel neu)
    #[serde(default)]
    needs_reset: bool,
    #[serde(default)]
    last_update: u64,
    /// Hinweis „Alle sehen, was du schreibst …“ bestätigt
    #[serde(default)]
    accepted: bool,
}

pub struct Chat {
    provider: Provider,
    signer: SignatureKeyPair,
    group: Option<MlsGroup>,
    saved: Saved,
    people: Vec<Person>,
    phase: Phase,
    muted_until: Option<u64>,
    server_time: u64,
    dirty: bool,
}

fn create_config() -> MlsGroupCreateConfig {
    MlsGroupCreateConfig::builder()
        .ciphersuite(CIPHERSUITE)
        .use_ratchet_tree_extension(true)
        .wire_format_policy(PURE_CIPHERTEXT_WIRE_FORMAT_POLICY)
        .max_past_epochs(2)
        .sender_ratchet_configuration(SenderRatchetConfiguration::new(20, 2_000))
        .build()
}

fn join_config() -> MlsGroupJoinConfig {
    MlsGroupJoinConfig::builder()
        .use_ratchet_tree_extension(true)
        .wire_format_policy(PURE_CIPHERTEXT_WIRE_FORMAT_POLICY)
        .max_past_epochs(2)
        .sender_ratchet_configuration(SenderRatchetConfiguration::new(20, 2_000))
        .build()
}

fn new_signer(provider: &Provider) -> Result<SignatureKeyPair, ChatError> {
    let signer = SignatureKeyPair::new(SIGNATURE).map_err(mls)?;
    signer.store(provider.storage()).map_err(mls)?;
    Ok(signer)
}

fn decode_message(data: &str) -> Result<ProtocolMessage, ChatError> {
    let bytes = unb64(data).ok_or_else(|| ChatError::Mls("Base64".into()))?;
    let message = MlsMessageIn::tls_deserialize_exact(bytes.as_slice()).map_err(mls)?;
    message.try_into_protocol_message().map_err(mls)
}

impl Chat {
    /// Neues Gerät mit frischen Schlüsseln.
    pub fn new() -> Result<Self, ChatError> {
        let provider = Provider::default();
        let signer = new_signer(&provider)?;
        let device = hex(&provider.random::<8>());
        let saved = Saved {
            version: FILE_VERSION,
            device,
            player: String::new(),
            signature_public: b64(signer.public()),
            storage: BTreeMap::new(),
            group: None,
            cursor: 0,
            pending: None,
            outbox: Vec::new(),
            lines: Vec::new(),
            known_keys: BTreeMap::new(),
            needs_reset: false,
            last_update: 0,
            accepted: false,
        };
        Ok(Self { provider, signer, group: None, saved, people: Vec::new(), phase: Phase::Starting, muted_until: None, server_time: 0, dirty: true })
    }

    /// Stand aus der (entschlüsselten) Datei.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ChatError> {
        let mut saved: Saved = serde_json::from_slice(bytes).map_err(|e| ChatError::Input(format!("Chat-Datei unlesbar: {e}")))?;
        if saved.version != FILE_VERSION {
            return Err(ChatError::Input(format!("Chat-Datei hat Version {}", saved.version)));
        }
        let provider = Provider::import(&std::mem::take(&mut saved.storage)).ok_or_else(|| ChatError::Input("Schlüsselspeicher beschädigt".into()))?;
        let public = unb64(&saved.signature_public).ok_or_else(|| ChatError::Input("Signaturschlüssel beschädigt".into()))?;
        let signer = SignatureKeyPair::read(provider.storage(), &public, SIGNATURE).ok_or_else(|| ChatError::Input("Signaturschlüssel fehlt".into()))?;
        let group = match saved.group.as_deref().and_then(unhex) {
            Some(id) => MlsGroup::load(provider.storage(), &GroupId::from_slice(&id)).map_err(mls)?,
            None => None,
        };
        if group.is_none() {
            saved.group = None;
        }
        Ok(Self { provider, signer, group, saved, people: Vec::new(), phase: Phase::Starting, muted_until: None, server_time: 0, dirty: false })
    }

    /// Ganzer Stand zum Sichern (vor dem Schreiben verschlüsseln, siehe [`crate::seal`]).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut saved = self.saved.clone();
        saved.storage = self.provider.export();
        serde_json::to_vec(&saved).unwrap_or_default()
    }

    /// Hat sich seit dem letzten [`Chat::mark_saved`] etwas geändert?
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn mark_saved(&mut self) {
        self.dirty = false;
    }

    pub fn device(&self) -> &str {
        &self.saved.device
    }

    pub fn player(&self) -> &str {
        &self.saved.player
    }

    pub fn lines(&self) -> &[Line] {
        &self.saved.lines
    }

    pub fn people(&self) -> &[Person] {
        &self.people
    }

    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    pub fn muted_until(&self) -> Option<u64> {
        self.muted_until
    }

    pub fn server_time(&self) -> u64 {
        self.server_time
    }

    /// Nachrichten, die noch auf den Versand warten (Text).
    pub fn outbox(&self) -> Vec<String> {
        self.saved.outbox.iter().map(|o| o.text.clone()).collect()
    }

    pub fn accepted(&self) -> bool {
        self.saved.accepted
    }

    /// Hinweis zum ersten Öffnen bestätigt („Verstanden“).
    pub fn accept(&mut self) {
        self.saved.accepted = true;
        self.dirty = true;
    }

    /// „Neu beitreten“ (Reparatur): neue Schlüssel, Aufnahme durch ein anderes Gerät; der Verlauf bleibt.
    pub fn rejoin(&mut self) -> Result<(), ChatError> {
        self.reset("auf Wunsch")
    }

    /// Epoche der Gruppe (Zahl der Gruppenwechsel), ohne Gruppe 0.
    pub fn epoch(&self) -> u64 {
        self.group.as_ref().map_or(0, |g| g.epoch().as_u64())
    }

    /// Nachricht in den Ausgang legen; verschickt wird beim nächsten Abgleich.
    pub fn send(&mut self, text: &str) -> Result<(), ChatError> {
        if !self.saved.accepted {
            return Err(ChatError::Input("Bitte erst den Hinweis bestätigen".into()));
        }
        let text = clean(text, MESSAGE_MAX_CHARS);
        if text.is_empty() {
            return Err(ChatError::Input("Leere Nachricht".into()));
        }
        if self.saved.outbox.len() >= OUTBOX_MAX {
            return Err(ChatError::Input("Langsam – es warten noch Nachrichten auf den Versand".into()));
        }
        let cid = hex(&self.provider.random::<8>());
        self.saved.outbox.push(Outgoing { cid, text });
        self.dirty = true;
        Ok(())
    }

    /// Mitglieder der Gruppe mit Sicherheitsnummer (aus den Schlüsseln, mit denen dieses Gerät tatsächlich verschlüsselt).
    pub fn members(&self) -> Vec<MemberInfo> {
        let Some(group) = &self.group else { return Vec::new() };
        let mut by_player: BTreeMap<String, Vec<(String, Vec<u8>)>> = BTreeMap::new();
        for m in group.members() {
            if let Some((player, device)) = parse_identity(m.credential.serialized_content()) {
                by_player.entry(player).or_default().push((device, m.signature_key.clone()));
            }
        }
        let mut out: Vec<MemberInfo> = by_player
            .into_iter()
            .map(|(player, devices)| {
                let person = self.people.iter().find(|p| p.player == player);
                MemberInfo {
                    name: person.map_or_else(|| "Unbekannt".to_string(), |p| p.name.clone()),
                    online: person.is_some_and(|p| p.online),
                    devices: devices.len(),
                    safety_number: safety::safety_number(&player, &devices),
                    me: player == self.saved.player,
                    player,
                }
            })
            .collect();
        out.sort_by_key(|m| (!m.me, m.name.to_lowercase()));
        out
    }

    /// Meldet eine empfangene Nachricht an den Betreiber (gibt deren Klartext und die Absender-Signatur heraus).
    pub fn report(&self, transport: &dyn Transport, seq: u64, reason: &str) -> Result<(), ChatError> {
        let line = self
            .saved
            .lines
            .iter()
            .find(|l| l.seq == seq && l.kind == LineKind::Chat && !l.mine)
            .ok_or_else(|| ChatError::Input("Nachricht nicht gefunden".into()))?;
        transport.report(&ReportRequest {
            device: self.saved.device.clone(),
            seq,
            sender_device: line.device.clone(),
            cid: line.cid.clone(),
            text: line.text.clone(),
            signature: line.signature.clone(),
            reason: clean(reason, 200),
        })?;
        Ok(())
    }

    fn system(&mut self, text: String) {
        self.saved.lines.push(Line {
            seq: 0,
            at: self.server_time,
            kind: LineKind::System,
            player: String::new(),
            name: String::new(),
            device: String::new(),
            text,
            mine: false,
            cid: String::new(),
            signature: String::new(),
        });
        self.dirty = true;
    }

    fn name_of(&self, player: &str) -> String {
        self.people.iter().find(|p| p.player == player).map_or_else(|| "Jemand".to_string(), |p| p.name.clone())
    }

    fn credential(&self) -> CredentialWithKey {
        CredentialWithKey {
            credential: BasicCredential::new(member_identity(&self.saved.player, &self.saved.device).into_bytes()).into(),
            signature_key: self.signer.public().into(),
        }
    }

    /// Gruppe vergessen und mit neuen Schlüsseln neu beitreten (Verlauf bleibt).
    fn reset(&mut self, why: &str) -> Result<(), ChatError> {
        self.provider = Provider::default();
        self.signer = new_signer(&self.provider)?;
        self.saved.signature_public = b64(self.signer.public());
        self.group = None;
        self.saved.group = None;
        self.saved.cursor = 0;
        self.saved.pending = None;
        self.saved.needs_reset = true;
        self.dirty = true;
        self.system(format!("Dieses Gerät tritt dem Dorfplatz neu bei ({why})."));
        Ok(())
    }

    fn drop_group(&mut self) {
        if let Some(mut group) = self.group.take() {
            let _ = group.delete(self.provider.storage());
        }
        self.saved.group = None;
        self.saved.pending = None;
        self.dirty = true;
    }

    fn key_packages(&self, count: usize) -> Result<Vec<String>, ChatError> {
        (0..count)
            .map(|_| {
                let bundle = KeyPackage::builder().build(CIPHERSUITE, &self.provider, &self.signer, self.credential()).map_err(mls)?;
                Ok(b64(&bundle.key_package().tls_serialize_detached().map_err(mls)?))
            })
            .collect()
    }

    fn register(&mut self, transport: &dyn Transport, reset: bool) -> Result<DeviceStatus, ChatError> {
        let request = DeviceRequest {
            device: self.saved.device.clone(),
            signature_key: self.saved.signature_public.clone(),
            key_packages: self.key_packages(KEY_PACKAGES_UPLOAD)?,
            reset,
        };
        let status = transport.device(&request)?.status;
        self.saved.needs_reset = false;
        self.dirty = true;
        Ok(status)
    }

    fn found(&mut self, transport: &dyn Transport, now: u64) -> Result<(), ChatError> {
        let id = self.provider.random::<16>();
        let group = MlsGroup::new_with_group_id(&self.provider, &self.signer, &create_config(), GroupId::from_slice(&id), self.credential()).map_err(mls)?;
        self.group = Some(group);
        match transport.found(&FoundRequest { device: self.saved.device.clone(), group: hex(&id) }) {
            Ok(response) => {
                self.saved.group = Some(hex(&id));
                self.saved.cursor = response.seq;
                self.saved.last_update = now;
                self.dirty = true;
                self.check_keys();
                self.system("Du hast den Dorfplatz eröffnet. Nachrichten sind Ende-zu-Ende verschlüsselt.".into());
                Ok(())
            }
            Err(e) => {
                self.drop_group();
                match e {
                    NetError::Conflict => Ok(()), // jemand anderes war schneller
                    other => Err(other.into()),
                }
            }
        }
    }

    fn join(&mut self, welcome: &Welcome, now: u64) -> Result<(), ChatError> {
        let bytes = unb64(&welcome.data).ok_or_else(|| ChatError::Mls("Base64".into()))?;
        let MlsMessageBodyIn::Welcome(w) = MlsMessageIn::tls_deserialize_exact(bytes.as_slice()).map_err(mls)?.extract() else {
            return Err(ChatError::Mls("kein Willkommen".into()));
        };
        // Lange nicht erneuerte Blätter anderer Geräte sollen den Beitritt nicht verhindern.
        let group = StagedWelcome::build_from_welcome(&self.provider, &join_config(), w)
            .map_err(mls)?
            .skip_lifetime_validation()
            .build()
            .map_err(mls)?
            .into_group(&self.provider)
            .map_err(mls)?;
        if group.ciphersuite() != CIPHERSUITE {
            return Err(ChatError::Mls("falsche Suite".into()));
        }
        self.saved.group = Some(hex(group.group_id().as_slice()));
        self.group = Some(group);
        self.saved.cursor = welcome.after_seq;
        self.saved.last_update = now;
        self.dirty = true;
        self.check_keys();
        self.system("Du bist im Dorfplatz. Nachrichten sind Ende-zu-Ende verschlüsselt.".into());
        Ok(())
    }

    /// Vergleicht die Schlüssel der Mitglieder mit den bekannten; neue Geräte und Wechsel werden gemeldet.
    fn check_keys(&mut self) {
        let Some(group) = &self.group else { return };
        let mut notes = Vec::new();
        for m in group.members() {
            let Some((player, device)) = parse_identity(m.credential.serialized_content()) else { continue };
            if player == self.saved.player {
                continue;
            }
            let key = format!("{player}:{device}");
            let fp = safety::fingerprint(&m.signature_key);
            let known_player = self.saved.known_keys.keys().any(|k| k.starts_with(&format!("{player}:")));
            match self.saved.known_keys.insert(key, fp.clone()) {
                Some(old) if old != fp => notes.push((player, true)),
                None if known_player => notes.push((player, false)),
                _ => {}
            }
        }
        for (player, changed) in notes {
            let name = self.name_of(&player);
            self.system(if changed {
                format!("Achtung: Die Schlüssel von {name} haben sich geändert (z. B. neu installiert). Vergleicht die Sicherheitsnummer unter „Mitglieder“.")
            } else {
                format!("{name} nutzt jetzt ein weiteres Gerät. Die Sicherheitsnummer hat sich geändert.")
            });
        }
        self.dirty = true;
    }

    /// Verarbeitet einen Eintrag; `Ok(true)` bei einer neuen Zeile. Fehler bei Commits führen zum Neubeitritt.
    fn process(&mut self, entry: &Entry) -> Result<bool, ChatError> {
        match entry.kind {
            EntryKind::Commit => self.process_commit(entry).map(|()| false),
            EntryKind::Message => Ok(self.process_message(entry)),
            EntryKind::Notice => {
                self.saved.lines.push(Line {
                    seq: entry.seq,
                    at: entry.at,
                    kind: LineKind::Notice,
                    player: String::new(),
                    name: String::new(),
                    device: String::new(),
                    text: clean(&entry.text, 200),
                    mine: false,
                    cid: String::new(),
                    signature: String::new(),
                });
                Ok(true)
            }
            EntryKind::Delete => {
                self.saved.lines.retain(|l| l.seq != entry.target || l.kind != LineKind::Chat);
                Ok(false)
            }
        }
    }

    fn process_commit(&mut self, entry: &Entry) -> Result<(), ChatError> {
        let group = self.group.as_mut().ok_or_else(|| ChatError::Mls("keine Gruppe".into()))?;
        let epoch = group.epoch().as_u64();
        if entry.epoch < epoch {
            return Ok(()); // schon angewendet
        }
        if entry.epoch > epoch {
            return Err(ChatError::Mls("Gruppenwechsel verpasst".into()));
        }
        if entry.device == self.saved.device && group.pending_commit().is_some() {
            group.merge_pending_commit(&self.provider).map_err(mls)?;
            self.saved.pending = None;
            self.dirty = true;
            self.check_keys();
            return Ok(());
        }
        if group.pending_commit().is_some() {
            // Ein anderes Gerät war schneller; unseren Commit verwerfen.
            group.clear_pending_commit(self.provider.storage()).map_err(mls)?;
            self.saved.pending = None;
        }
        let processed = group.process_message(&self.provider, decode_message(&entry.data)?).map_err(mls)?;
        if let ProcessedMessageContent::StagedCommitMessage(staged) = processed.into_content() {
            // Jede Aufnahme muss eine Farmeramania-Identität tragen.
            if staged.add_proposals().any(|a| parse_identity(a.add_proposal().key_package().leaf_node().credential().serialized_content()).is_none()) {
                return Err(ChatError::Mls("fremde Identität in der Gruppe".into()));
            }
            group.merge_staged_commit(&self.provider, *staged).map_err(mls)?;
        }
        self.dirty = true;
        self.check_keys();
        Ok(())
    }

    fn process_message(&mut self, entry: &Entry) -> bool {
        if entry.device == self.saved.device {
            // eigene Nachricht: MLS kann sie nicht entschlüsseln, der Text liegt im Ausgang (Antwort ging verloren)
            if let Some(pos) = self.saved.outbox.iter().position(|o| o.cid == entry.cid) {
                let out = self.saved.outbox.remove(pos);
                self.push_own(entry.seq, entry.at, out);
                return true;
            }
            return false;
        }
        if entry.data.is_empty() {
            return false; // vom Betreiber gelöscht
        }
        match self.decrypt(entry) {
            Ok(line) => {
                self.saved.lines.push(line);
                self.dirty = true;
                true
            }
            Err(_) => {
                let name = self.name_of(&entry.player);
                self.system(format!("Eine Nachricht von {name} ließ sich nicht entschlüsseln oder war verändert."));
                true
            }
        }
    }

    fn decrypt(&mut self, entry: &Entry) -> Result<Line, ChatError> {
        let group = self.group.as_mut().ok_or_else(|| ChatError::Mls("keine Gruppe".into()))?;
        let processed = group.process_message(&self.provider, decode_message(&entry.data)?).map_err(mls)?;
        let identity = processed.credential().serialized_content().to_vec();
        let ProcessedMessageContent::ApplicationMessage(app) = processed.into_content() else {
            return Err(ChatError::Mls("keine Nachricht".into()));
        };
        // Absender laut MLS muss der Absender laut Server sein.
        let (player, device) = parse_identity(&identity).ok_or_else(|| ChatError::Mls("Identität".into()))?;
        if player != entry.player || device != entry.device {
            return Err(ChatError::Mls("Absender passt nicht".into()));
        }
        let payload: Payload = serde_json::from_slice(&app.into_bytes()).map_err(mls)?;
        if payload.v != 1 || payload.c != entry.cid || payload.t.chars().count() > MESSAGE_MAX_CHARS {
            return Err(ChatError::Mls("Inhalt".into()));
        }
        let key = group
            .members()
            .find(|m| m.credential.serialized_content() == identity.as_slice())
            .map(|m| m.signature_key)
            .ok_or_else(|| ChatError::Mls("Absender unbekannt".into()))?;
        let group_hex = self.saved.group.clone().unwrap_or_default();
        let signature = unb64(&payload.s).ok_or_else(|| ChatError::Mls("Signatur".into()))?;
        self.provider.crypto().verify_signature(SIGNATURE, &signed_text(&group_hex, &payload.c, &payload.t), &key, &signature).map_err(mls)?;
        Ok(Line {
            seq: entry.seq,
            at: entry.at,
            kind: LineKind::Chat,
            name: self.name_of(&player),
            player,
            device,
            text: clean(&payload.t, MESSAGE_MAX_CHARS),
            mine: false,
            cid: payload.c,
            signature: payload.s,
        })
    }

    fn push_own(&mut self, seq: u64, at: u64, out: Outgoing) {
        let name = self.name_of(&self.saved.player.clone());
        self.saved.lines.push(Line {
            seq,
            at,
            kind: LineKind::Chat,
            player: self.saved.player.clone(),
            name,
            device: self.saved.device.clone(),
            text: out.text,
            mine: true,
            cid: out.cid,
            signature: String::new(),
        });
        self.dirty = true;
    }

    /// Commit merken und zum Server schicken. Angewendet wird er erst, wenn er im Verlauf auftaucht.
    fn post_commit(&mut self, transport: &dyn Transport, pending: PendingCommit) -> Result<(), ChatError> {
        self.saved.pending = Some(pending.clone());
        self.dirty = true;
        let request = CommitRequest {
            device: self.saved.device.clone(),
            epoch: pending.epoch,
            commit: pending.commit,
            welcome: pending.welcome,
            added: pending.added,
            removed: pending.removed,
        };
        match transport.commit(&request) {
            Ok(_) => Ok(()),
            Err(NetError::Conflict) => {
                self.abandon_commit();
                Ok(())
            }
            Err(e) => Err(e.into()),
        }
    }

    fn abandon_commit(&mut self) {
        if let Some(group) = self.group.as_mut() {
            let _ = group.clear_pending_commit(self.provider.storage());
        }
        self.saved.pending = None;
        self.dirty = true;
    }

    /// Aufgaben des zuständigen Geräts. `Ok(true)`, wenn ein Commit unterwegs ist.
    fn duty(&mut self, transport: &dyn Transport, sync: &SyncResponse) -> Result<bool, ChatError> {
        let Some(group) = self.group.as_mut() else { return Ok(false) };
        let epoch = group.epoch().as_u64();
        let own = group.own_leaf_index();
        let members: HashSet<&str> = sync.people.iter().flat_map(|p| p.devices.iter().map(String::as_str)).collect();
        // 1. Blätter entfernen: Ausgeschlossene, Neuaufnahmen und alles, was der Server nicht als Mitglied führt
        let mut indices = Vec::new();
        let mut removed = Vec::new();
        for m in group.members().filter(|m| m.index != own) {
            match parse_identity(m.credential.serialized_content()) {
                Some((_, device)) if sync.to_remove.contains(&device) || !members.contains(device.as_str()) => {
                    indices.push(m.index);
                    removed.push(device);
                }
                Some(_) => {}
                None => indices.push(m.index),
            }
        }
        if !indices.is_empty() {
            let (commit, _, _) = group.remove_members(&self.provider, &self.signer, &indices).map_err(mls)?;
            let pending = PendingCommit { epoch, commit: b64(&commit.to_bytes().map_err(mls)?), welcome: None, added: Vec::new(), removed };
            self.post_commit(transport, pending)?;
            return Ok(true);
        }
        // 2. Wartende Geräte aufnehmen (Schlüsselpaket muss zur angekündigten Identität passen)
        let in_tree: HashSet<String> = group.members().filter_map(|m| parse_identity(m.credential.serialized_content()).map(|(_, d)| d)).collect();
        let mut packages = Vec::new();
        let mut added = Vec::new();
        for joiner in sync.to_add.iter().filter(|j| !in_tree.contains(&j.device)).take(ADD_BATCH) {
            let Ok(claimed) = transport.claim(&ClaimRequest { device: self.saved.device.clone(), target: joiner.device.clone() }) else { continue };
            let Some(bytes) = unb64(&claimed.key_package) else { continue };
            let Ok(package) = KeyPackageIn::tls_deserialize_exact(bytes.as_slice()) else { continue };
            let Ok(package) = package.validate(self.provider.crypto(), ProtocolVersion::Mls10) else { continue };
            let expected = member_identity(&joiner.player, &joiner.device);
            if package.ciphersuite() != CIPHERSUITE || package.leaf_node().credential().serialized_content() != expected.as_bytes() {
                continue; // passt nicht: nicht aufnehmen
            }
            packages.push(package);
            added.push(joiner.device.clone());
        }
        if packages.is_empty() {
            return Ok(false);
        }
        let group = self.group.as_mut().ok_or_else(|| ChatError::Mls("keine Gruppe".into()))?;
        let (commit, welcome, _) = group.add_members(&self.provider, &self.signer, &packages).map_err(mls)?;
        let pending = PendingCommit {
            epoch,
            commit: b64(&commit.to_bytes().map_err(mls)?),
            welcome: Some(b64(&welcome.to_bytes().map_err(mls)?)),
            added,
            removed: Vec::new(),
        };
        self.post_commit(transport, pending)?;
        Ok(true)
    }

    /// Eigene Schlüssel erneuern (wöchentlich): alte Schlüssel taugen danach nichts mehr für neue Nachrichten.
    fn self_update(&mut self, transport: &dyn Transport, now: u64) -> Result<bool, ChatError> {
        if now.saturating_sub(self.saved.last_update) < SELF_UPDATE_SECS {
            return Ok(false);
        }
        let Some(group) = self.group.as_mut() else { return Ok(false) };
        let epoch = group.epoch().as_u64();
        let bundle = group.self_update(&self.provider, &self.signer, LeafNodeParameters::default()).map_err(mls)?;
        let pending = PendingCommit { epoch, commit: b64(&bundle.commit().to_bytes().map_err(mls)?), welcome: None, added: Vec::new(), removed: Vec::new() };
        self.saved.last_update = now;
        self.post_commit(transport, pending)?;
        Ok(true)
    }

    /// Schickt die nächste Nachricht aus dem Ausgang. `Ok(true)`, wenn eine Zeile dazukam.
    fn flush_outbox(&mut self, transport: &dyn Transport) -> Result<bool, ChatError> {
        let Some(out) = self.saved.outbox.first().cloned() else { return Ok(false) };
        let group_hex = self.saved.group.clone().unwrap_or_default();
        let signature = self.signer.sign(&signed_text(&group_hex, &out.cid, &out.text)).map_err(mls)?;
        let payload = serde_json::to_vec(&Payload { v: 1, c: out.cid.clone(), t: out.text.clone(), s: b64(&signature) }).map_err(mls)?;
        let group = self.group.as_mut().ok_or_else(|| ChatError::Mls("keine Gruppe".into()))?;
        let epoch = group.epoch().as_u64();
        let message = group.create_message(&self.provider, &self.signer, &payload).map_err(mls)?;
        let request = MessageRequest { device: self.saved.device.clone(), epoch, cid: out.cid.clone(), data: b64(&message.to_bytes().map_err(mls)?) };
        self.dirty = true;
        match transport.message(&request) {
            Ok(response) => {
                self.saved.outbox.remove(0);
                let at = self.server_time;
                self.push_own(response.seq, at, out);
                Ok(true)
            }
            // später noch einmal (nach dem nächsten Abgleich bzw. kurzer Pause)
            Err(NetError::Conflict | NetError::RateLimited | NetError::Offline(_)) => Ok(false),
            Err(NetError::Muted) => {
                self.saved.outbox.clear();
                self.system("Du bist gerade stummgeschaltet; deine Nachricht wurde nicht verschickt.".into());
                Ok(true)
            }
            Err(e) => {
                self.saved.outbox.remove(0);
                self.system(format!("Nachricht nicht verschickt: {e}"));
                Ok(true)
            }
        }
    }

    /// Verlauf auf dem Gerät nach 7 Tagen löschen, wie auf dem Server.
    fn prune(&mut self, now: u64) {
        let cutoff = now.saturating_sub(RETENTION_SECS);
        let before = self.saved.lines.len();
        self.saved.lines.retain(|l| l.at >= cutoff);
        if self.saved.lines.len() != before {
            self.dirty = true;
        }
    }

    /// Ein Abgleich mit dem Server. `now` ist die Serverzeit, soweit bekannt (für das Aufräumen).
    pub fn tick(&mut self, transport: &dyn Transport, now: u64) -> Result<Tick, ChatError> {
        let sync = match transport.sync(&self.saved.device, self.saved.cursor) {
            Ok(s) => s,
            Err(e) => {
                self.phase = Phase::Offline(e.to_string());
                return Err(e.into());
            }
        };
        self.server_time = sync.server_time;
        self.people = sync.people.clone();
        self.muted_until = sync.muted_until;
        if self.saved.player.is_empty() {
            self.saved.player = sync.player.clone();
            self.dirty = true;
        } else if self.saved.player != sync.player {
            return Err(ChatError::Input("Chat-Stand gehört zu einem anderen Hof".into()));
        }
        if !sync.chat {
            self.phase = Phase::ChatOff;
            return Ok(Tick::default());
        }
        self.prune(sync.server_time.max(now));
        let more = Tick { new_lines: 0, more: true };

        // Anmelden (neu oder mit neuen Schlüsseln)
        let Some(status) = sync.status.filter(|_| !self.saved.needs_reset) else {
            let reset = self.saved.needs_reset && sync.status.is_some();
            let status = self.register(transport, reset)?;
            self.phase = if status == DeviceStatus::Removed { Phase::Removed } else { Phase::Joining };
            return Ok(more);
        };
        if status == DeviceStatus::Removed {
            if self.group.is_some() || self.phase != Phase::Removed {
                self.drop_group();
                self.system("Du wurdest vom Betreiber aus dem Dorfplatz ausgeschlossen.".into());
            }
            self.phase = Phase::Removed;
            return Ok(Tick::default());
        }
        if status == DeviceStatus::Pending && self.group.is_some() {
            self.drop_group(); // Server führt uns nicht mehr als Mitglied: auf ein neues Willkommen warten
        }

        // Ohne Gruppe: beitreten, gründen oder warten
        if self.group.is_none() {
            if let Some(welcome) = &sync.welcome {
                if let Err(e) = self.join(welcome, sync.server_time) {
                    self.reset(&format!("Willkommen nicht lesbar: {e}"))?;
                }
                return Ok(more);
            }
            if sync.group.is_none() && status == DeviceStatus::Pending {
                self.found(transport, sync.server_time)?;
                return Ok(more);
            }
            if status == DeviceStatus::Member {
                self.reset("Gruppenstand fehlt auf diesem Gerät")?;
                return Ok(more);
            }
            if sync.key_packages_left < 2 && status == DeviceStatus::Pending {
                let request = DeviceRequest {
                    device: self.saved.device.clone(),
                    signature_key: self.saved.signature_public.clone(),
                    key_packages: self.key_packages(KEY_PACKAGES_UPLOAD)?,
                    reset: false,
                };
                transport.device(&request)?;
            }
            self.phase = Phase::Joining;
            return Ok(Tick::default());
        }

        // Mit Gruppe: Verlauf verarbeiten
        if sync.group.as_deref() != self.saved.group.as_deref() {
            self.reset("Dorfplatz wurde neu eröffnet")?;
            return Ok(more);
        }
        if self.saved.cursor + 1 < sync.first_seq {
            self.reset("zu lange offline, ältere Einträge sind gelöscht")?;
            return Ok(more);
        }
        let mut new_lines = 0;
        for entry in &sync.entries {
            match self.process(entry) {
                Ok(true) => new_lines += 1,
                Ok(false) => {}
                Err(e) => {
                    self.reset(&format!("Gruppenwechsel nicht lesbar: {e}"))?;
                    return Ok(more);
                }
            }
            self.saved.cursor = entry.seq;
            self.dirty = true;
        }
        self.phase = Phase::Ready;
        if sync.more {
            return Ok(Tick { new_lines, more: true });
        }

        // Eigener Commit unterwegs? Erneut schicken, bis er im Verlauf auftaucht oder abgelehnt wird.
        if let Some(pending) = self.saved.pending.clone() {
            if self.epoch() > pending.epoch || self.group.as_ref().is_none_or(|g| g.pending_commit().is_none()) {
                self.saved.pending = None;
                self.dirty = true;
            } else {
                self.post_commit(transport, pending)?;
                return Ok(Tick { new_lines, more: true });
            }
        }
        let caught_up = self.saved.cursor >= sync.last_seq;
        if status != DeviceStatus::Member || !caught_up {
            return Ok(Tick { new_lines, more: !caught_up });
        }
        if sync.duty && self.duty(transport, &sync)? {
            return Ok(Tick { new_lines, more: true });
        }
        if self.self_update(transport, sync.server_time)? {
            return Ok(Tick { new_lines, more: true });
        }
        if self.flush_outbox(transport)? {
            new_lines += 1;
        }
        Ok(Tick { new_lines, more: !self.saved.outbox.is_empty() })
    }
}
