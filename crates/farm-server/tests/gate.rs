//! Einladungspflicht, Warteliste und die ausgelieferten Seiten.

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use axum::Router;
use farm_server::{admin, Limits};
use farm_session::protocol::{
    ApiError, ErrorBody, InfoResponse, InviteCheckRequest, InviteCheckResponse, RegisterRequest, WaitlistRequest, WaitlistResponse,
};
use serde::Serialize;
use tower::ServiceExt;

const NOW: u64 = 1_800_000_000;

async fn call(app: &Router, method: &str, uri: &str, client: Option<&str>, body: Option<String>) -> (StatusCode, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri).header("content-type", "application/json");
    if let Some(ip) = client {
        builder = builder.header("x-forwarded-for", ip);
    }
    let response = app.clone().oneshot(builder.body(Body::from(body.unwrap_or_default())).unwrap()).await.unwrap();
    let status = response.status();
    (status, to_bytes(response.into_body(), usize::MAX).await.unwrap().to_vec())
}

fn json<T: Serialize>(v: &T) -> Option<String> {
    Some(serde_json::to_string(v).unwrap())
}

fn invite_only() -> Limits {
    Limits { invite_only: true, ..Limits::default() }
}

fn open(dir: &tempfile::TempDir, limits: Limits) -> Router {
    farm_server::app_with(dir.path().to_path_buf(), limits).unwrap()
}

async fn register(app: &Router, name: &str, invite: Option<&str>) -> (StatusCode, Vec<u8>) {
    call(app, "POST", "/v1/register", None, json(&RegisterRequest { name: name.into(), invite: invite.map(str::to_string) })).await
}

fn error_of(body: &[u8]) -> ApiError {
    serde_json::from_slice::<ErrorBody>(body).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(body))).error
}

async fn join_list(app: &Router, email: &str, consent: bool, client: &str) -> StatusCode {
    call(app, "POST", "/v1/waitlist", Some(client), json(&WaitlistRequest { email: email.into(), consent, website: String::new() })).await.0
}

// ---------- Info ----------

#[tokio::test]
async fn info_tells_whether_invites_are_required() {
    let dir = tempfile::tempdir().unwrap();
    let (status, body) = call(&open(&dir, invite_only()), "GET", "/v1/info", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_slice::<InfoResponse>(&body).unwrap(), InfoResponse { invite_only: true, waitlist_open: true });
    let (_, body) = call(&open(&dir, Limits::default()), "GET", "/v1/info", None, None).await;
    assert!(!serde_json::from_slice::<InfoResponse>(&body).unwrap().invite_only);
}

// ---------- Einladungen ----------

#[tokio::test]
async fn without_the_invite_requirement_registering_stays_open() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(register(&open(&dir, Limits::default()), "Erna", None).await.0, StatusCode::OK);
}

#[tokio::test]
async fn invite_only_refuses_registration_without_a_code() {
    let dir = tempfile::tempdir().unwrap();
    let (status, body) = register(&open(&dir, invite_only()), "Erna", None).await;
    assert_eq!((status, error_of(&body)), (StatusCode::FORBIDDEN, ApiError::InviteRequired));
}

#[tokio::test]
async fn a_valid_code_lets_one_player_in_exactly_once() {
    let dir = tempfile::tempdir().unwrap();
    let codes = admin::create_invites(dir.path(), 2, "Testkreis", NOW).unwrap();
    let app = open(&dir, invite_only());
    assert_eq!(register(&app, "Erna", Some(&codes[0])).await.0, StatusCode::OK);
    let (status, body) = register(&app, "Bert", Some(&codes[0])).await;
    assert_eq!((status, error_of(&body)), (StatusCode::FORBIDDEN, ApiError::InviteInvalid), "Code ist verbraucht");
    assert_eq!(register(&app, "Bert", Some(&codes[1])).await.0, StatusCode::OK, "der zweite Code geht");
}

#[tokio::test]
async fn unknown_and_used_codes_look_identical_to_the_client() {
    let dir = tempfile::tempdir().unwrap();
    let codes = admin::create_invites(dir.path(), 1, "", NOW).unwrap();
    let app = open(&dir, invite_only());
    register(&app, "Erna", Some(&codes[0])).await;
    let used = register(&app, "A", Some(&codes[0])).await;
    let unknown = register(&app, "B", Some("FARM-ZZZZ-ZZZZ")).await;
    assert_eq!(used, unknown, "kein Unterschied, der Raten verrät, welche Codes existieren");
}

#[tokio::test]
async fn codes_are_accepted_in_any_case_with_or_without_dashes() {
    let dir = tempfile::tempdir().unwrap();
    let codes = admin::create_invites(dir.path(), 3, "", NOW).unwrap();
    let app = open(&dir, invite_only());
    let lower = codes[0].to_lowercase();
    let spaced = format!("  {}  ", codes[1].replace('-', " "));
    let bare = codes[2].replace("FARM-", "").replace('-', "");
    for (i, code) in [lower, spaced, bare].iter().enumerate() {
        assert_eq!(register(&app, &format!("Spieler{i}"), Some(code)).await.0, StatusCode::OK, "{code:?}");
    }
}

#[tokio::test]
async fn invite_codes_follow_the_format_and_are_unique() {
    let dir = tempfile::tempdir().unwrap();
    let codes = admin::create_invites(dir.path(), 50, "x", NOW).unwrap();
    let unique: std::collections::HashSet<&String> = codes.iter().collect();
    assert_eq!(unique.len(), 50);
    for code in &codes {
        assert_eq!(code.len(), 14, "{code}");
        assert!(code.starts_with("FARM-") && code.as_bytes()[9] == b'-', "{code}");
        assert!(code[5..].chars().all(|c| c == '-' || "ABCDEFGHJKMNPQRSTUVWXYZ23456789".contains(c)), "{code}");
    }
}

#[tokio::test]
async fn codes_are_stored_hashed_never_in_plain_text() {
    let dir = tempfile::tempdir().unwrap();
    let codes = admin::create_invites(dir.path(), 3, "Freunde", NOW).unwrap();
    let stored = std::fs::read_to_string(dir.path().join("_admin").join("invites.json")).unwrap();
    for code in &codes {
        assert!(!stored.contains(code) && !stored.contains(&code.replace("FARM-", "").replace('-', "")), "Klartext im Speicher");
    }
    assert!(stored.contains("Freunde"));
}

#[tokio::test]
async fn invites_created_while_the_server_runs_work_without_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, invite_only());
    let codes = admin::create_invites(dir.path(), 1, "", NOW).unwrap();
    assert_eq!(register(&app, "Erna", Some(&codes[0])).await.0, StatusCode::OK);
}

#[tokio::test]
async fn used_codes_stay_used_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let codes = admin::create_invites(dir.path(), 1, "", NOW).unwrap();
    register(&open(&dir, invite_only()), "Erna", Some(&codes[0])).await;
    let (status, _) = register(&open(&dir, invite_only()), "Bert", Some(&codes[0])).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_failed_name_check_does_not_burn_the_code() {
    let dir = tempfile::tempdir().unwrap();
    let codes = admin::create_invites(dir.path(), 1, "", NOW).unwrap();
    let app = open(&dir, invite_only());
    assert_eq!(register(&app, "   ", Some(&codes[0])).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(register(&app, "Erna", Some(&codes[0])).await.0, StatusCode::OK);
}

#[tokio::test]
async fn checking_a_code_does_not_use_it_up() {
    let dir = tempfile::tempdir().unwrap();
    let codes = admin::create_invites(dir.path(), 1, "", NOW).unwrap();
    let app = open(&dir, invite_only());
    let check = |code: String| {
        let app = app.clone();
        async move {
            let (status, body) = call(&app, "POST", "/v1/invite/check", Some("1.2.3.4"), json(&InviteCheckRequest { code })).await;
            assert_eq!(status, StatusCode::OK);
            serde_json::from_slice::<InviteCheckResponse>(&body).unwrap().valid
        }
    };
    assert!(check(codes[0].clone()).await);
    assert!(check(codes[0].to_lowercase()).await, "mehrfach prüfbar");
    assert!(!check("FARM-ZZZZ-ZZZZ".into()).await);
    assert!(!check("quatsch".into()).await);
    assert_eq!(register(&app, "Erna", Some(&codes[0])).await.0, StatusCode::OK);
    assert!(!check(codes[0].clone()).await, "nach dem Einlösen ungültig");
}

#[tokio::test]
async fn guessing_codes_is_rate_limited_per_client() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, invite_only());
    let mut limited = false;
    for i in 0..30 {
        let (status, _) = call(&app, "POST", "/v1/invite/check", Some("9.9.9.9"), json(&InviteCheckRequest { code: format!("FARM-AAAA-{i:04}") })).await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            limited = true;
            break;
        }
    }
    assert!(limited, "nach einigen Fehlversuchen muss 429 kommen");
    let (status, _) = call(&app, "POST", "/v1/invite/check", Some("8.8.4.4"), json(&InviteCheckRequest { code: "FARM-AAAA-AAAA".into() })).await;
    assert_eq!(status, StatusCode::OK, "ein anderer Client ist nicht betroffen");
}

#[tokio::test]
async fn admin_counts_invites() {
    let dir = tempfile::tempdir().unwrap();
    let codes = admin::create_invites(dir.path(), 3, "", NOW).unwrap();
    register(&open(&dir, invite_only()), "Erna", Some(&codes[0])).await;
    assert_eq!(admin::invite_counts(dir.path()).unwrap(), (3, 1));
}

// ---------- Warteliste ----------

#[tokio::test]
async fn joining_the_waitlist_needs_a_valid_email_and_consent() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, invite_only());
    assert_eq!(join_list(&app, "erna@example.org", true, "1.1.1.1").await, StatusCode::OK);
    assert_eq!(join_list(&app, "bert@example.org", false, "1.1.1.1").await, StatusCode::BAD_REQUEST, "ohne Einwilligung");
    for (i, bad) in ["", "kein-at.example.org", "a@b", "a b@example.org", "a@@example.org", "@example.org", "a@example..org", &"x".repeat(300)].iter().enumerate() {
        // je Versuch ein anderer Client, damit die Ratenbegrenzung die Prüfung nicht überlagert
        assert_eq!(join_list(&app, bad, true, &format!("1.1.2.{i}")).await, StatusCode::BAD_REQUEST, "{bad:?}");
    }
    assert_eq!(admin::waitlist_emails(dir.path()).unwrap(), vec!["erna@example.org".to_string()]);
}

#[tokio::test]
async fn a_duplicate_signup_answers_the_same_and_stores_one_entry() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, invite_only());
    let first = call(&app, "POST", "/v1/waitlist", Some("1.1.1.1"), json(&WaitlistRequest { email: "Erna@Example.org".into(), consent: true, website: String::new() })).await;
    let again = call(&app, "POST", "/v1/waitlist", Some("1.1.1.2"), json(&WaitlistRequest { email: " erna@example.ORG ".into(), consent: true, website: String::new() })).await;
    assert_eq!(first, again, "gleiche Antwort, damit niemand Adressen erraten kann");
    assert_eq!(serde_json::from_slice::<WaitlistResponse>(&first.1).unwrap(), WaitlistResponse { ok: true });
    assert_eq!(admin::waitlist_emails(dir.path()).unwrap().len(), 1);
}

#[tokio::test]
async fn the_bot_trap_field_drops_the_signup_silently() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, invite_only());
    let (status, _) = call(&app, "POST", "/v1/waitlist", Some("1.1.1.1"), json(&WaitlistRequest { email: "bot@example.org".into(), consent: true, website: "http://spam".into() })).await;
    assert_eq!(status, StatusCode::OK);
    assert!(admin::waitlist_emails(dir.path()).unwrap().is_empty());
}

#[tokio::test]
async fn waitlist_signups_are_rate_limited_per_client_and_capped_overall() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, Limits { waitlist_max: 3, ..invite_only() });
    let mut limited = false;
    for i in 0..12 {
        if join_list(&app, &format!("n{i}@example.org"), true, "7.7.7.7").await == StatusCode::TOO_MANY_REQUESTS {
            limited = true;
            break;
        }
    }
    assert!(limited, "ein einzelner Client darf nicht beliebig viele Adressen eintragen");
    for (i, ip) in ["2.2.2.1", "2.2.2.2", "2.2.2.3", "2.2.2.4"].iter().enumerate() {
        join_list(&app, &format!("m{i}@example.org"), true, ip).await;
    }
    assert!(admin::waitlist_emails(dir.path()).unwrap().len() <= 3, "Obergrenze der Liste");
}

#[tokio::test]
async fn the_waitlist_survives_a_restart_and_keeps_the_order() {
    let dir = tempfile::tempdir().unwrap();
    join_list(&open(&dir, invite_only()), "erste@example.org", true, "1.1.1.1").await;
    join_list(&open(&dir, invite_only()), "zweite@example.org", true, "1.1.1.2").await;
    assert_eq!(admin::waitlist_emails(dir.path()).unwrap(), vec!["erste@example.org", "zweite@example.org"]);
}

#[tokio::test]
async fn the_player_directory_ignores_the_admin_folder() {
    let dir = tempfile::tempdir().unwrap();
    admin::create_invites(dir.path(), 1, "", NOW).unwrap();
    join_list(&open(&dir, invite_only()), "erna@example.org", true, "1.1.1.1").await;
    assert!(farm_server::app_with(dir.path().to_path_buf(), invite_only()).is_ok(), "Spielerliste liest keine Admin-Dateien");
}

// ---------- Seiten ----------

#[tokio::test]
async fn the_landing_page_and_legal_pages_are_served() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, invite_only());
    for (path, needle) in [("/", "Farmeramania"), ("/datenschutz", "Datenschutz"), ("/impressum", "Impressum")] {
        let (status, body) = call(&app, "GET", path, None, None).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        let html = String::from_utf8(body).unwrap();
        assert!(html.contains(needle) && html.contains("<!doctype html>"), "{path}");
    }
    assert_eq!(call(&app, "GET", "/gibts-nicht", None, None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(call(&app, "GET", "/../Cargo.toml", None, None).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_landing_page_talks_to_the_real_endpoints_and_loads_nothing_external() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, invite_only());
    let html = String::from_utf8(call(&app, "GET", "/", None, None).await.1).unwrap();
    let script = String::from_utf8(call(&app, "GET", "/site.js", None, None).await.1).unwrap();
    for needle in ["name=\"website\"", "type=\"email\"", "type=\"checkbox\"", "/site.js", "/site.css"] {
        assert!(html.contains(needle), "Seite: fehlt {needle}");
    }
    for needle in ["/v1/waitlist", "/v1/invite/check", "/v1/info"] {
        assert!(script.contains(needle), "Skript: fehlt {needle}");
    }
    let html = format!("{html}{script}");
    for external in ["https://fonts.", "https://cdn.", "googletagmanager", "google-analytics", "//unpkg.com"] {
        assert!(!html.contains(external), "externe Ressource: {external}");
    }
}

#[tokio::test]
async fn static_assets_are_served_with_the_right_type_and_caching() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, invite_only());
    let response = app.clone().oneshot(Request::builder().uri("/hero.webp").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-type"], "image/webp");
    assert!(response.headers().contains_key("cache-control"));
    let page = app.oneshot(Request::builder().uri("/").body(Body::empty()).unwrap()).await.unwrap();
    assert!(page.headers()["content-type"].to_str().unwrap().starts_with("text/html"));
    assert!(page.headers().contains_key("content-security-policy"), "Sicherheitsköpfe auf der Seite");
}

#[tokio::test]
async fn a_spoofed_forwarded_for_prefix_does_not_evade_the_rate_limit() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, invite_only());
    let mut limited = false;
    for i in 0..30 {
        // der Proxy hängt die echte Adresse hinten an; der Client kann nur Vorangestelltes erfinden
        let spoofed = format!("10.9.{i}.1, 5.5.5.5");
        let (status, _) = call(&app, "POST", "/v1/invite/check", Some(&spoofed), json(&InviteCheckRequest { code: format!("FARM-AAAA-{i:04}") })).await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            limited = true;
            break;
        }
    }
    assert!(limited, "ein erfundener Vorspann darf die Begrenzung nicht umgehen");
}

#[tokio::test]
async fn the_cloudflare_client_address_header_wins_when_present() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, invite_only());
    let send = |i: usize| {
        let app = app.clone();
        async move {
            let request = Request::builder()
                .method("POST")
                .uri("/v1/invite/check")
                .header("content-type", "application/json")
                .header("cf-connecting-ip", "203.0.113.7")
                .header("x-forwarded-for", format!("10.0.0.{i}"))
                .body(Body::from(serde_json::to_string(&InviteCheckRequest { code: format!("FARM-BBBB-{i:04}") }).unwrap()))
                .unwrap();
            app.oneshot(request).await.unwrap().status()
        }
    };
    let mut limited = false;
    for i in 0..30 {
        if send(i).await == StatusCode::TOO_MANY_REQUESTS {
            limited = true;
            break;
        }
    }
    assert!(limited);
}

// ---------- Double-Opt-in und Abmelden ----------

fn outbox(dir: &tempfile::TempDir) -> Vec<String> {
    let path = dir.path().join("_admin").join("outbox");
    let mut files: Vec<_> = std::fs::read_dir(path).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    files.sort();
    files.iter().map(|p| std::fs::read_to_string(p).unwrap()).collect()
}

fn link_after(mail: &str, marker: &str) -> String {
    let start = mail.find(marker).unwrap_or_else(|| panic!("{marker} fehlt in\n{mail}"));
    mail[start..].split(|c: char| c.is_whitespace() || c == '>').next().unwrap().to_string()
}

fn public() -> Limits {
    Limits { public_url: "https://farm.example".into(), ..invite_only() }
}

async fn get(app: &Router, uri: &str) -> (StatusCode, String) {
    let (status, body) = call(app, "GET", uri, None, None).await;
    (status, String::from_utf8(body).unwrap())
}

#[tokio::test]
async fn signing_up_queues_one_confirmation_mail_with_working_links() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, public());
    join_list(&app, "Erna@Example.org", true, "1.1.1.1").await;
    let mails = outbox(&dir);
    assert_eq!(mails.len(), 1);
    let mail = &mails[0];
    assert!(mail.contains("To: erna@example.org") && mail.contains("Subject: =?UTF-8?B?"));
    assert!(link_after(mail, "https://farm.example/bestaetigen?t=").len() > 40);
    assert!(link_after(mail, "https://farm.example/abmelden?t=").len() > 40);
}

#[tokio::test]
async fn an_unconfirmed_signup_is_listed_but_not_yet_confirmed() {
    let dir = tempfile::tempdir().unwrap();
    join_list(&open(&dir, public()), "erna@example.org", true, "1.1.1.1").await;
    let entries = admin::waitlist_entries(dir.path()).unwrap();
    assert_eq!(entries.len(), 1);
    assert!(entries[0].confirmed_at.is_none());
}

#[tokio::test]
async fn the_confirmation_link_confirms_once_and_tells_so() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, public());
    join_list(&app, "erna@example.org", true, "1.1.1.1").await;
    let link = link_after(&outbox(&dir)[0], "https://farm.example/bestaetigen");
    let path = link.trim_start_matches("https://farm.example");
    let (status, page) = get(&app, path).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("bestätigt"), "{page}");
    assert!(admin::waitlist_entries(dir.path()).unwrap()[0].confirmed_at.is_some());
    let (again, page) = get(&app, path).await;
    assert_eq!(again, StatusCode::OK);
    assert!(page.contains("bereits"), "zweiter Klick ist harmlos: {page}");
}

#[tokio::test]
async fn forged_or_wrong_purpose_links_do_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, public());
    join_list(&app, "erna@example.org", true, "1.1.1.1").await;
    let mail = &outbox(&dir)[0];
    let confirm = link_after(mail, "https://farm.example/bestaetigen?t=");
    let token = confirm.rsplit("t=").next().unwrap().to_string();
    for bad in [format!("/bestaetigen?t={}0", token), "/bestaetigen?t=abc".to_string(), "/bestaetigen".to_string(), format!("/abmelden?t={token}")] {
        let (status, page) = get(&app, &bad).await;
        assert!(status == StatusCode::BAD_REQUEST || status == StatusCode::OK, "{bad}: {status}");
        assert!(!page.contains("bestätigt") || page.contains("Abmelden"), "{bad} darf nichts bestätigen: {page}");
    }
    assert!(admin::waitlist_entries(dir.path()).unwrap()[0].confirmed_at.is_none(), "nichts wurde bestätigt");
    assert_eq!(admin::waitlist_emails(dir.path()).unwrap().len(), 1, "und nichts abgemeldet");
}

#[tokio::test]
async fn unsubscribing_needs_a_button_click_so_mail_scanners_cannot_do_it() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, public());
    join_list(&app, "erna@example.org", true, "1.1.1.1").await;
    let unsub = link_after(&outbox(&dir)[0], "https://farm.example/abmelden");
    let path = unsub.trim_start_matches("https://farm.example");
    let (status, page) = get(&app, path).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("<form") && page.contains("method=\"post\""), "erst ein Formular: {page}");
    assert_eq!(admin::waitlist_emails(dir.path()).unwrap().len(), 1, "GET meldet nicht ab");
    let token = path.rsplit("t=").next().unwrap();
    let request = Request::builder().method("POST").uri("/abmelden").header("content-type", "application/x-www-form-urlencoded").body(Body::from(format!("t={token}"))).unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(admin::waitlist_emails(dir.path()).unwrap().is_empty(), "jetzt ist die Adresse gelöscht");
}

#[tokio::test]
async fn a_repeated_signup_does_not_flood_the_inbox() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, public());
    join_list(&app, "erna@example.org", true, "1.1.1.1").await;
    join_list(&app, "erna@example.org", true, "1.1.1.2").await;
    assert_eq!(outbox(&dir).len(), 1, "innerhalb weniger Minuten keine zweite Mail");
}

#[tokio::test]
async fn a_confirmed_address_gets_no_further_confirmation_mail() {
    let dir = tempfile::tempdir().unwrap();
    let app = open(&dir, public());
    join_list(&app, "erna@example.org", true, "1.1.1.1").await;
    let link = link_after(&outbox(&dir)[0], "https://farm.example/bestaetigen");
    get(&app, link.trim_start_matches("https://farm.example")).await;
    admin::forget_last_mail(dir.path(), "erna@example.org").unwrap(); // Wartezeit „abgelaufen“
    join_list(&app, "erna@example.org", true, "1.1.1.3").await;
    assert_eq!(outbox(&dir).len(), 1);
}

#[tokio::test]
async fn confirmation_mails_go_to_the_mail_command_when_one_is_set() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let sink = dir.path().join("gesendet.eml");
    let script = dir.path().join("fake-sendmail.sh");
    std::fs::write(&script, format!("#!/bin/sh\ncat > '{}'\n", sink.display())).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let limits = Limits { mail_from: Some("Farmeramania <hallo@farm.example>".into()), mail_command: Some(script.display().to_string()), ..public() };
    join_list(&open(&dir, limits), "erna@example.org", true, "1.1.1.1").await;
    for _ in 0..100 {
        if sink.exists() && std::fs::metadata(&sink).map_or(0, |m| m.len()) > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let sent = std::fs::read_to_string(&sink).expect("Mail wurde übergeben");
    assert!(sent.contains("To: erna@example.org") && sent.contains("From: Farmeramania <hallo@farm.example>"));
}

#[tokio::test]
async fn the_secret_key_is_created_once_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let first = admin::secret(dir.path()).unwrap();
    assert_eq!(first.len(), 32);
    assert_eq!(first, admin::secret(dir.path()).unwrap());
}

#[tokio::test]
async fn old_json_lines_waitlists_are_migrated() {
    let dir = tempfile::tempdir().unwrap();
    let admin_dir = dir.path().join("_admin");
    std::fs::create_dir_all(&admin_dir).unwrap();
    std::fs::write(admin_dir.join("waitlist.jsonl"), "{\"email\":\"alt@example.org\",\"at\":5}\n").unwrap();
    assert_eq!(admin::waitlist_emails(dir.path()).unwrap(), vec!["alt@example.org".to_string()]);
    join_list(&open(&dir, public()), "neu@example.org", true, "1.1.1.1").await;
    assert_eq!(admin::waitlist_emails(dir.path()).unwrap(), vec!["alt@example.org".to_string(), "neu@example.org".to_string()]);
}

#[tokio::test]
async fn pruning_removes_only_old_unconfirmed_addresses() {
    let dir = tempfile::tempdir().unwrap();
    let day = 86_400;
    admin::waitlist_add(dir.path(), "alt-offen@example.org", 0, 100).unwrap();
    admin::waitlist_add(dir.path(), "alt-bestaetigt@example.org", 0, 100).unwrap();
    admin::waitlist_add(dir.path(), "neu-offen@example.org", 20 * day, 100).unwrap();
    let id = admin::waitlist_entries(dir.path()).unwrap().into_iter().find(|e| e.email == "alt-bestaetigt@example.org").unwrap().id;
    admin::confirm(dir.path(), &id, 1).unwrap();
    let removed = admin::prune_unconfirmed(dir.path(), 21 * day, 14 * day).unwrap();
    assert_eq!(removed, 1);
    assert_eq!(admin::waitlist_emails(dir.path()).unwrap(), vec!["alt-bestaetigt@example.org", "neu-offen@example.org"]);
}

#[cfg(unix)]
#[tokio::test]
async fn the_admin_folder_is_private_to_the_owner() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    admin::waitlist_add(dir.path(), "erna@example.org", 1, 10).unwrap();
    let mode = std::fs::metadata(dir.path().join("_admin")).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700, "E-Mail-Adressen und Schlüssel nur für den Besitzer");
}
