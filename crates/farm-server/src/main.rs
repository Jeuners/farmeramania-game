use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use farm_server::admin;
use farm_server::village::{self, AdminOp, Village};

const USAGE: &str = "Verwaltung (Datenordner aus FARM_DATA):
  farm-server invite create [ANZAHL] [NOTIZ…]   neue Einladungscodes erzeugen (Klartext nur jetzt sichtbar)
  farm-server invite stats                      wie viele Codes es gibt und wie viele benutzt sind
  farm-server waitlist count                    Wartelisten-Einträge (bestätigt/offen)
  farm-server waitlist prune                    unbestätigte Adressen nach 14 Tagen löschen
  farm-server waitlist export                   bestätigte Adressen als CSV, mit Abmeldelink
  farm-server village status                    Dorfplatz: Gruppe, Geräte, Einträge
  farm-server village list [ANZAHL]             letzte Einträge (nur Metadaten, Inhalte sind verschlüsselt)
  farm-server village players                   Spieler mit Geräten
  farm-server village remove NAME               Spieler aus dem Dorfplatz ausschließen (alle Geräte, endgültig)
  farm-server village mute NAME STUNDEN         Spieler stummschalten (0 hebt auf)
  farm-server village delete NR                 Nachricht löschen
  farm-server village notice TEXT…              Dorf-Anzeige schreiben
  farm-server village reset                     Gruppe auflösen (neu gründen, z. B. wenn alle Schlüssel weg sind)
  farm-server village reports                   Meldungen (Klartext, vom Meldenden freigegeben)
Aufträge an den Dorfplatz arbeitet der laufende Server bei der nächsten Anfrage ab.
Ohne Unterbefehl startet der Server.";

/// So lange darf eine Adresse unbestätigt auf der Liste stehen.
const UNCONFIRMED_MAX_AGE_SECS: u64 = 14 * 86_400;

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Verwaltungsbefehle; `None`, wenn keine angegeben wurden (dann startet der Server).
fn run_admin(args: &[String], data: &Path) -> Option<Result<(), String>> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match words.as_slice() {
        [] => return None,
        ["invite", "create", rest @ ..] => {
            let (count, note) = match rest.split_first() {
                Some((first, note)) if first.parse::<usize>().is_ok() => (first.parse().unwrap_or(1), note.join(" ")),
                _ => (1, rest.join(" ")),
            };
            if count == 0 || count > 1000 {
                return Some(Err("Anzahl muss zwischen 1 und 1000 liegen".into()));
            }
            admin::create_invites(data, count, &note, now()).map(|codes| codes.iter().for_each(|c| println!("{c}")))
        }
        ["invite", "stats"] => admin::invite_counts(data).map(|(all, used)| println!("{all} Codes, {used} benutzt, {} frei", all - used)),
        ["waitlist", "count"] => admin::waitlist_entries(data).map(|entries| {
            let confirmed = entries.iter().filter(|e| e.confirmed_at.is_some()).count();
            println!("{} Einträge: {confirmed} bestätigt, {} offen", entries.len(), entries.len() - confirmed);
        }),
        ["waitlist", "prune"] => admin::prune_unconfirmed(data, now(), UNCONFIRMED_MAX_AGE_SECS).map(|n| println!("{n} unbestätigte Einträge gelöscht (älter als 14 Tage)")),
        // Nur bestätigte Adressen; mit Abmeldelink für jede Nachricht, die du verschickst
        ["waitlist", "export"] => admin::waitlist_entries(data).and_then(|entries| {
            let secret = admin::secret(data)?;
            let base = std::env::var("FARM_PUBLIC_URL").unwrap_or_else(|_| "http://127.0.0.1:8787".to_string());
            println!("email,eingetragen_am_unix,bestaetigt_am_unix,abmeldelink");
            for e in entries.iter().filter(|e| e.confirmed_at.is_some()) {
                println!("{},{},{},{}/abmelden?t={}", e.email, e.at, e.confirmed_at.unwrap_or(0), base.trim_end_matches('/'), admin::unsubscribe_token(&secret, &e.id));
            }
            Ok(())
        }),
        ["village", rest @ ..] => village_admin(rest, data),
        _ => return Some(Err(USAGE.to_string())),
    };
    Some(result.map_err(|e| format!("Fehler: {e}")))
}

fn time_label(at: u64) -> String {
    let ago = now().saturating_sub(at);
    if ago < 3_600 { format!("vor {} min", ago / 60) } else if ago < 86_400 { format!("vor {} h", ago / 3_600) } else { format!("vor {} Tagen", ago / 86_400) }
}

fn village_admin(words: &[&str], data: &Path) -> std::io::Result<()> {
    let queue = |op: AdminOp| village::queue_admin(data, &op).map(|()| println!("Auftrag abgelegt; der Server führt ihn bei der nächsten Anfrage aus."));
    let id = |name: &str| farm_server::player_id(data, name).map_err(std::io::Error::other);
    let names = || farm_server::player_names(data).map_err(|e| std::io::Error::other(e.to_string()));
    let name_of = |names: &[(String, String)], id: &str| names.iter().find(|(i, _)| i == id).map_or_else(|| id.to_string(), |(_, n)| n.clone());
    match words {
        ["status"] => Village::peek(data).map(|v| println!("{}", v.summary())),
        ["list", rest @ ..] => {
            let count: usize = rest.first().and_then(|n| n.parse().ok()).unwrap_or(30);
            let (v, names) = (Village::peek(data)?, names()?);
            let all: Vec<_> = v.entries().collect();
            for e in all.iter().skip(all.len().saturating_sub(count)) {
                let who = if e.player.is_empty() { "Server".to_string() } else { name_of(&names, &e.player) };
                let what = if e.text.is_empty() { format!("{} Zeichen verschlüsselt", e.data.len()) } else { e.text.clone() };
                println!("{:>6}  {:<12} {:<8} {:<16} {what}", e.seq, time_label(e.at), format!("{:?}", e.kind), who);
            }
            Ok(())
        }
        ["players"] => {
            let names = names()?;
            for (pid, name) in &names {
                println!("{name} ({pid})");
            }
            println!("Geräte und Stand: farm-server village status");
            Ok(())
        }
        ["remove", name @ ..] if !name.is_empty() => queue(AdminOp::Remove { player: id(&name.join(" "))? }),
        ["mute", rest @ ..] if rest.len() >= 2 => {
            let (hours, name) = rest.split_last().map(|(h, n)| (h.parse::<u64>(), n.join(" "))).unwrap_or((Ok(0), String::new()));
            let hours = hours.map_err(|_| std::io::Error::other("STUNDEN muss eine Zahl sein"))?;
            let until = if hours == 0 { 0 } else { now() + hours * 3_600 };
            queue(AdminOp::Mute { player: id(&name)?, until })
        }
        ["delete", seq] => queue(AdminOp::Delete { seq: seq.parse().map_err(|_| std::io::Error::other("NR muss eine Zahl sein"))? }),
        ["notice", text @ ..] if !text.is_empty() => queue(AdminOp::Notice { text: text.join(" ") }),
        ["reset"] => queue(AdminOp::Reset),
        ["reports"] => {
            let names = names()?;
            for r in village::reports(data)? {
                let check = if r.verified { "Signatur geprüft" } else { "Signatur NICHT bestätigt" };
                println!("{}  Nr. {}  {} meldet {}: „{}“ ({check}){}", time_label(r.at), r.seq, name_of(&names, &r.reporter), name_of(&names, &r.sender), r.text, if r.reason.is_empty() { String::new() } else { format!(" Grund: {}", r.reason) });
            }
            Ok(())
        }
        _ => Err(std::io::Error::other(USAGE)),
    }
}

#[tokio::main]
async fn main() {
    let bind = std::env::var("FARM_BIND").unwrap_or_else(|_| "127.0.0.1:8787".to_string());
    let data_dir = PathBuf::from(std::env::var("FARM_DATA").unwrap_or_else(|_| "server-data".to_string()));
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(result) = run_admin(&args, &data_dir) {
        if let Err(e) = result {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    // Standard im Betrieb: nur mit Einladungscode; FARM_INVITE_ONLY=0 öffnet den Server.
    let mut limits = farm_server::Limits { invite_only: std::env::var("FARM_INVITE_ONLY").map_or(true, |v| v != "0"), ..farm_server::Limits::default() };
    if let Some(max) = std::env::var("FARM_MAX_PLAYERS").ok().and_then(|v| v.parse().ok()) {
        limits.max_players = max;
    }
    if let Some(rate) = std::env::var("FARM_REQUESTS_PER_10S").ok().and_then(|v| v.parse().ok()) {
        limits.requests_per_window = rate;
    }
    limits.public_url = std::env::var("FARM_PUBLIC_URL").unwrap_or_else(|_| limits.public_url.clone());
    limits.mail_from = std::env::var("FARM_MAIL_FROM").ok().filter(|v| !v.trim().is_empty());
    limits.catalog_dir = std::env::var_os("FARM_CATALOG_DIR").map(PathBuf::from);
    limits.game_only = std::env::var("FARM_WEB").is_ok_and(|v| v == "0");
    limits.chat = std::env::var("FARM_CHAT").map_or(true, |v| v != "0");
    limits.mail_command = std::env::var("FARM_MAIL_CMD").ok().filter(|v| !v.trim().is_empty());
    let invite_only = limits.invite_only;
    let app = match farm_server::app_with(data_dir.clone(), limits) {
        Ok(app) => app,
        Err(e) => {
            eprintln!("Start nicht möglich: {e}");
            std::process::exit(1);
        }
    };
    let listener = match tokio::net::TcpListener::bind(&bind).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Kann {bind} nicht öffnen: {e}");
            std::process::exit(1);
        }
    };
    println!("Farmeramania-Server auf http://{bind} (Daten: {}, Einladungspflicht: {})", data_dir.display(), if invite_only { "an" } else { "aus" });
    if let Err(e) = axum::serve(listener, app).await {
        eprintln!("Server beendet: {e}");
        std::process::exit(1);
    }
}
