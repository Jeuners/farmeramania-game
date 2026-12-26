//! Dorfplatz Ende-zu-Ende: mehrere Geräte gegen einen echten Server auf einem freien Port.

use std::sync::mpsc;
use std::thread;

use farm_chat::{Chat, HttpTransport, LineKind, Phase, Transport};
use farm_server::village::{queue_admin, AdminOp};
use farm_session::RemoteBackend;

fn spawn_server(dir: std::path::PathBuf) -> String {
    let limits = farm_server::Limits { requests_per_window: 10_000, chat_burst: (1_000, 1), chat_sustained: (1_000, 1), ..farm_server::Limits::default() };
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let app = farm_server::app_with(dir, limits).unwrap();
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(listener.local_addr().unwrap()).unwrap();
            axum::serve(listener, app).await.unwrap();
        });
    });
    format!("http://{}", rx.recv().unwrap())
}

struct Device {
    name: &'static str,
    chat: Chat,
    net: HttpTransport,
}

fn player(url: &str, name: &'static str) -> (String, Device) {
    let (token, _) = RemoteBackend::register(url, name, None).unwrap();
    let mut chat = Chat::new().unwrap();
    chat.accept();
    (token.clone(), Device { name, chat, net: HttpTransport::new(url, &token) })
}

fn second_device(url: &str, token: &str, name: &'static str) -> Device {
    let mut chat = Chat::new().unwrap();
    chat.accept();
    Device { name, chat, net: HttpTransport::new(url, token) }
}

/// Alle Geräte reihum abgleichen, bis keiner mehr etwas zu tun hat.
fn settle(devices: &mut [&mut Device]) {
    for _ in 0..40 {
        let mut busy = false;
        for d in devices.iter_mut() {
            let tick = d.chat.tick(&d.net, 0).unwrap_or_else(|e| panic!("{}: {e}", d.name));
            busy |= tick.more;
        }
        if !busy {
            // noch eine Runde, damit alle die letzten Commits gesehen haben
            for d in devices.iter_mut() {
                d.chat.tick(&d.net, 0).unwrap();
            }
            return;
        }
    }
    panic!("kommt nicht zur Ruhe");
}

fn texts(d: &Device) -> Vec<String> {
    d.chat.lines().iter().filter(|l| l.kind == LineKind::Chat).map(|l| format!("{}: {}", l.name, l.text)).collect()
}

fn system(d: &Device) -> Vec<String> {
    d.chat.lines().iter().filter(|l| l.kind == LineKind::System).map(|l| l.text.clone()).collect()
}

#[test]
fn three_players_form_a_group_and_read_each_other_but_the_server_cannot() {
    let dir = tempfile::tempdir().unwrap();
    let url = spawn_server(dir.path().to_path_buf());
    let (_, mut erna) = player(&url, "Erna");
    let (_, mut ida) = player(&url, "Ida");
    let (_, mut frieda) = player(&url, "Frieda");
    settle(&mut [&mut erna, &mut ida, &mut frieda]);
    for d in [&erna, &ida, &frieda] {
        assert_eq!(d.chat.phase(), &Phase::Ready, "{}", d.name);
        assert_eq!(d.chat.members().len(), 3, "{}", d.name);
    }

    erna.chat.send("Moin Dorf! Wer hat Saatgut übrig?").unwrap();
    settle(&mut [&mut erna, &mut ida, &mut frieda]);
    ida.chat.send("Ich hab Rubinriesen 🍉").unwrap();
    settle(&mut [&mut erna, &mut ida, &mut frieda]);

    let expected = vec!["Erna: Moin Dorf! Wer hat Saatgut übrig?".to_string(), "Ida: Ich hab Rubinriesen 🍉".to_string()];
    for d in [&erna, &ida, &frieda] {
        assert_eq!(texts(d), expected, "{}", d.name);
    }
    assert!(erna.chat.lines().iter().any(|l| l.mine && l.text.starts_with("Moin")));

    // Auf dem Server liegt nirgends Klartext.
    for entry in walk(dir.path()) {
        let bytes = std::fs::read(&entry).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("Saatgut") && !text.contains("Rubinriesen"), "Klartext in {}", entry.display());
    }
    // Alle sehen dieselben Sicherheitsnummern.
    let numbers = |d: &Device| d.chat.members().into_iter().map(|m| (m.name, m.safety_number)).collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(numbers(&erna), numbers(&ida));
    assert_eq!(numbers(&ida), numbers(&frieda));
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() { out.extend(walk(&path)) } else { out.push(path) }
    }
    out
}

#[test]
fn an_excluded_player_cannot_read_anything_new() {
    let dir = tempfile::tempdir().unwrap();
    let url = spawn_server(dir.path().to_path_buf());
    let (_, mut erna) = player(&url, "Erna");
    let (_, mut ida) = player(&url, "Ida");
    let (_, mut frieda) = player(&url, "Frieda");
    settle(&mut [&mut erna, &mut ida, &mut frieda]);

    let frieda_id = frieda.chat.player().to_string();
    queue_admin(dir.path(), &AdminOp::Remove { player: frieda_id }).unwrap();
    settle(&mut [&mut erna, &mut ida, &mut frieda]);
    assert_eq!(frieda.chat.phase(), &Phase::Removed);
    assert_eq!(erna.chat.members().len(), 2);

    erna.chat.send("Jetzt ohne Frieda").unwrap();
    settle(&mut [&mut erna, &mut ida, &mut frieda]);
    assert_eq!(texts(&ida), vec!["Erna: Jetzt ohne Frieda".to_string()]);
    assert!(texts(&frieda).is_empty());
    assert!(frieda.chat.send("Hallo?").is_ok(), "Ausgang nimmt an …");
    settle(&mut [&mut erna, &mut ida, &mut frieda]);
    assert!(texts(&erna).iter().all(|t| !t.contains("Hallo?")), "… aber nichts kommt an");
}

#[test]
fn a_device_that_rejoins_gets_new_keys_and_the_others_are_warned() {
    let dir = tempfile::tempdir().unwrap();
    let url = spawn_server(dir.path().to_path_buf());
    let (_, mut erna) = player(&url, "Erna");
    let (_, mut ida) = player(&url, "Ida");
    settle(&mut [&mut erna, &mut ida]);
    let before = erna.chat.members().into_iter().find(|m| m.name == "Ida").unwrap().safety_number;

    ida.chat.rejoin().unwrap();
    settle(&mut [&mut erna, &mut ida]);
    assert_eq!(ida.chat.phase(), &Phase::Ready);
    let after = erna.chat.members().into_iter().find(|m| m.name == "Ida").unwrap().safety_number;
    assert_ne!(before, after, "neue Schlüssel, neue Sicherheitsnummer");
    assert!(system(&erna).iter().any(|t| t.contains("Schlüssel von Ida haben sich geändert")), "{:?}", system(&erna));

    erna.chat.send("Hörst du mich wieder?").unwrap();
    settle(&mut [&mut erna, &mut ida]);
    assert_eq!(texts(&ida), vec!["Erna: Hörst du mich wieder?".to_string()]);
    assert_eq!(erna.chat.members().iter().find(|m| m.name == "Ida").unwrap().devices, 1, "altes Blatt ist weg");
}

#[test]
fn a_second_device_of_the_same_player_joins_and_reads_along() {
    let dir = tempfile::tempdir().unwrap();
    let url = spawn_server(dir.path().to_path_buf());
    let (erna_token, mut erna) = player(&url, "Erna");
    let (_, mut ida) = player(&url, "Ida");
    settle(&mut [&mut erna, &mut ida]);
    let mut laptop = second_device(&url, &erna_token, "Ernas Laptop");
    settle(&mut [&mut erna, &mut ida, &mut laptop]);
    assert_eq!(laptop.chat.phase(), &Phase::Ready);
    assert_eq!(ida.chat.members().iter().find(|m| m.name == "Erna").unwrap().devices, 2);
    assert!(system(&ida).iter().any(|t| t.contains("Erna nutzt jetzt ein weiteres Gerät")));

    ida.chat.send("Hallo an beide Ernas").unwrap();
    laptop.chat.send("Schreibe vom Laptop").unwrap();
    settle(&mut [&mut erna, &mut ida, &mut laptop]);
    assert!(texts(&erna).contains(&"Ida: Hallo an beide Ernas".to_string()));
    assert!(texts(&laptop).contains(&"Ida: Hallo an beide Ernas".to_string()));
    assert!(texts(&erna).contains(&"Erna: Schreibe vom Laptop".to_string()), "eigenes anderes Gerät liest mit");
}

#[test]
fn the_state_survives_a_restart_of_the_game() {
    let dir = tempfile::tempdir().unwrap();
    let url = spawn_server(dir.path().to_path_buf());
    let (_, mut erna) = player(&url, "Erna");
    let (ida_token, mut ida) = player(&url, "Ida");
    settle(&mut [&mut erna, &mut ida]);
    erna.chat.send("Vor dem Neustart").unwrap();
    settle(&mut [&mut erna, &mut ida]);

    // Ida beendet das Spiel: Stand verschlüsselt auf die Platte, neu laden
    let key = [42u8; 32];
    let sealed = farm_chat::seal::seal(&key, [3; 12], &ida.chat.to_bytes());
    let opened = farm_chat::seal::open(&key, &sealed).unwrap();
    let mut ida = Device { name: "Ida", chat: Chat::from_bytes(&opened).unwrap(), net: HttpTransport::new(&url, &ida_token) };

    erna.chat.send("Nach dem Neustart").unwrap();
    settle(&mut [&mut erna, &mut ida]);
    assert_eq!(texts(&ida), vec!["Erna: Vor dem Neustart".to_string(), "Erna: Nach dem Neustart".to_string()]);
}

#[test]
fn only_one_device_founds_the_group_when_several_start_together() {
    let dir = tempfile::tempdir().unwrap();
    let url = spawn_server(dir.path().to_path_buf());
    let mut devices: Vec<Device> = ["A", "B", "C", "D"].iter().map(|n| player(&url, n).1).collect();
    // Alle melden sich an, bevor jemand gründet
    for d in devices.iter_mut() {
        d.chat.tick(&d.net, 0).unwrap();
    }
    let mut refs: Vec<&mut Device> = devices.iter_mut().collect();
    settle(&mut refs);
    for d in &devices {
        assert_eq!(d.chat.phase(), &Phase::Ready, "{}", d.name);
        assert_eq!(d.chat.members().len(), 4, "{}", d.name);
    }
    let groups: std::collections::BTreeSet<u64> = devices.iter().map(|d| d.chat.epoch()).collect();
    assert_eq!(groups.len(), 1, "alle in derselben Epoche");
}

#[test]
fn reports_carry_a_verifiable_signature() {
    let dir = tempfile::tempdir().unwrap();
    let url = spawn_server(dir.path().to_path_buf());
    let (_, mut erna) = player(&url, "Erna");
    let (_, mut ida) = player(&url, "Ida");
    settle(&mut [&mut erna, &mut ida]);
    erna.chat.send("Unfreundlicher Text").unwrap();
    settle(&mut [&mut erna, &mut ida]);
    let seq = ida.chat.lines().iter().find(|l| l.kind == LineKind::Chat).unwrap().seq;
    ida.chat.report(&ida.net, seq, "gemein").unwrap();
    let reports = farm_server::village::reports(dir.path()).unwrap();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].text, "Unfreundlicher Text");
    assert!(reports[0].verified, "Signatur von Erna geprüft");
    assert!(ida.chat.report(&ida.net, 999, "").is_err());
}

#[test]
fn deleted_messages_disappear_and_notices_arrive() {
    let dir = tempfile::tempdir().unwrap();
    let url = spawn_server(dir.path().to_path_buf());
    let (_, mut erna) = player(&url, "Erna");
    let (_, mut ida) = player(&url, "Ida");
    settle(&mut [&mut erna, &mut ida]);
    erna.chat.send("Bitte löschen").unwrap();
    settle(&mut [&mut erna, &mut ida]);
    let seq = ida.chat.lines().iter().find(|l| l.kind == LineKind::Chat).unwrap().seq;
    queue_admin(dir.path(), &AdminOp::Delete { seq }).unwrap();
    queue_admin(dir.path(), &AdminOp::Notice { text: "Erna hat Level 50 erreicht!".into() }).unwrap();
    settle(&mut [&mut erna, &mut ida]);
    assert!(texts(&ida).is_empty());
    assert!(ida.chat.lines().iter().any(|l| l.kind == LineKind::Notice && l.text.contains("Level 50")));
}

#[test]
fn with_the_chat_switched_off_nothing_is_registered() {
    let dir = tempfile::tempdir().unwrap();
    let limits = farm_server::Limits { chat: false, ..farm_server::Limits::default() };
    let (tx, rx) = mpsc::channel();
    let path = dir.path().to_path_buf();
    thread::spawn(move || {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let app = farm_server::app_with(path, limits).unwrap();
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(listener.local_addr().unwrap()).unwrap();
            axum::serve(listener, app).await.unwrap();
        });
    });
    let url = format!("http://{}", rx.recv().unwrap());
    let (_, mut erna) = player(&url, "Erna");
    erna.chat.tick(&erna.net, 0).unwrap();
    assert_eq!(erna.chat.phase(), &Phase::ChatOff);
    assert!(erna.net.sync(erna.chat.device(), 0).unwrap().status.is_none());
}

/// Ein böswilliger Server, der beim Verteilen Absender oder Kennung austauscht.
struct Liar<'a> {
    inner: &'a HttpTransport,
    fake_player: String,
}

impl Transport for Liar<'_> {
    fn sync(&self, device: &str, since: u64) -> Result<farm_session::village::SyncResponse, farm_chat::NetError> {
        let mut s = self.inner.sync(device, since)?;
        for e in s.entries.iter_mut().filter(|e| e.kind == farm_session::village::EntryKind::Message) {
            if e.cid.ends_with('0') || e.cid.ends_with('2') || e.cid.ends_with('4') || e.cid.ends_with('6') || e.cid.ends_with('8') {
                e.player = self.fake_player.clone(); // fremder Absender
            } else {
                e.cid = "ffffffffffffffff".into(); // andere Kennung
            }
        }
        Ok(s)
    }
    fn device(&self, r: &farm_session::village::DeviceRequest) -> Result<farm_session::village::DeviceResponse, farm_chat::NetError> {
        self.inner.device(r)
    }
    fn found(&self, r: &farm_session::village::FoundRequest) -> Result<farm_session::village::PostResponse, farm_chat::NetError> {
        self.inner.found(r)
    }
    fn claim(&self, r: &farm_session::village::ClaimRequest) -> Result<farm_session::village::ClaimResponse, farm_chat::NetError> {
        self.inner.claim(r)
    }
    fn commit(&self, r: &farm_session::village::CommitRequest) -> Result<farm_session::village::PostResponse, farm_chat::NetError> {
        self.inner.commit(r)
    }
    fn message(&self, r: &farm_session::village::MessageRequest) -> Result<farm_session::village::PostResponse, farm_chat::NetError> {
        self.inner.message(r)
    }
    fn report(&self, r: &farm_session::village::ReportRequest) -> Result<farm_session::village::PostResponse, farm_chat::NetError> {
        self.inner.report(r)
    }
}

#[test]
fn a_lying_server_cannot_fake_the_sender_or_swap_messages() {
    let dir = tempfile::tempdir().unwrap();
    let url = spawn_server(dir.path().to_path_buf());
    let (_, mut erna) = player(&url, "Erna");
    let (_, mut ida) = player(&url, "Ida");
    let (_, mut frieda) = player(&url, "Frieda");
    settle(&mut [&mut erna, &mut ida, &mut frieda]);
    for i in 0..4 {
        erna.chat.send(&format!("Nachricht {i}")).unwrap();
        settle(&mut [&mut erna, &mut ida]);
    }
    // Frieda holt alles über den lügenden Server ab
    let liar = Liar { inner: &frieda.net, fake_player: ida.chat.player().to_string() };
    frieda.chat.tick(&liar, 0).unwrap();
    assert!(texts(&frieda).is_empty(), "nichts Gefälschtes angezeigt: {:?}", texts(&frieda));
    let warnings = system(&frieda).iter().filter(|t| t.contains("nicht entschlüsseln oder war verändert")).count();
    assert_eq!(warnings, 4, "{:?}", system(&frieda));
}
