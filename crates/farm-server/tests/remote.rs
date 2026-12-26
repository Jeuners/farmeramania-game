//! Netzwerk-Backend gegen einen echten Server auf einem freien Port.

use std::sync::mpsc;
use std::thread;

use farm_core::{ActionError, Catalog, Command, GameState};
use farm_session::{GameBackend, RemoteBackend, SessionError};

fn spawn_server(dir: std::path::PathBuf) -> String {
    spawn_server_with(dir, farm_server::Limits::default())
}

fn spawn_server_with(dir: std::path::PathBuf, limits: farm_server::Limits) -> String {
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

fn zone_one_tile() -> (u8, u8) {
    let c = Catalog::embedded().unwrap();
    let layout = &c.garden_layouts()[1];
    (0..22usize)
        .flat_map(|y| (0..22usize).map(move |x| (x, y)))
        .find(|&(x, y)| layout.zone(x, y) == 1)
        .map(|(x, y)| (x as u8, y as u8))
        .unwrap()
}

#[test]
fn register_play_and_reconnect() {
    let dir = tempfile::tempdir().unwrap();
    let url = spawn_server(dir.path().to_path_buf());

    let (token, mut backend) = RemoteBackend::register(&url, "Erna", None).unwrap();
    assert!(backend.is_remote());
    assert_eq!(backend.state(), &GameState::new_game());

    let (x, y) = zone_one_tile();
    let events = backend.submit(0, Command::Plant { item: "wheat".into(), x, y }).unwrap();
    assert_eq!(events.len(), 2, "Acker angelegt und gesät");
    assert_eq!(backend.state().garden.plots.len(), 1);

    let again = RemoteBackend::connect(&url, &token).unwrap();
    assert_eq!(again.state(), backend.state(), "zweite Sitzung sieht denselben Stand");
}

#[test]
fn rule_violations_come_back_as_action_errors() {
    let dir = tempfile::tempdir().unwrap();
    let url = spawn_server(dir.path().to_path_buf());
    let (_, mut backend) = RemoteBackend::register(&url, "Erna", None).unwrap();
    let before = backend.state().clone();
    assert_eq!(backend.submit(0, Command::Harvest { x: 0, y: 0 }).unwrap_err(), ActionError::NothingThere);
    assert_eq!(backend.state(), &before);
}

#[test]
fn clock_skew_is_small_on_the_same_machine() {
    let dir = tempfile::tempdir().unwrap();
    let url = spawn_server(dir.path().to_path_buf());
    let (_, backend) = RemoteBackend::register(&url, "Erna", None).unwrap();
    assert!(backend.clock_skew_secs().abs() <= 2);
}

#[test]
fn a_wrong_token_is_rejected_on_connect() {
    let dir = tempfile::tempdir().unwrap();
    let url = spawn_server(dir.path().to_path_buf());
    let result = RemoteBackend::connect(&url, "falsch");
    assert!(matches!(result, Err(SessionError::Rejected(_))), "{:?}", result.err());
}

#[test]
fn an_unreachable_server_is_a_network_error() {
    // Port reservieren und sofort wieder freigeben: dort lauscht niemand mehr.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let result = RemoteBackend::connect(&format!("http://{closed}"), "egal");
    assert!(matches!(result, Err(SessionError::Network(_))), "{:?}", result.err());
    let result = RemoteBackend::register(&format!("http://{closed}"), "Erna", None);
    assert!(matches!(result, Err(SessionError::Network(_))));
}

#[test]
fn registering_an_invalid_name_fails_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let url = spawn_server(dir.path().to_path_buf());
    let result = RemoteBackend::register(&url, "  ", None);
    assert!(matches!(result, Err(SessionError::Rejected(_))));
}

#[test]
fn an_invite_only_server_admits_the_client_with_a_code_exactly_once() {
    let dir = tempfile::tempdir().unwrap();
    let codes = farm_server::admin::create_invites(dir.path(), 1, "Test", 1).unwrap();
    let url = spawn_server_with(dir.path().to_path_buf(), farm_server::Limits { invite_only: true, ..Default::default() });

    let without = RemoteBackend::register(&url, "Erna", None);
    assert!(matches!(&without, Err(SessionError::Rejected(m)) if m.contains("Einladungscode")), "{:?}", without.err());
    let wrong = RemoteBackend::register(&url, "Erna", Some("FARM-ZZZZ-ZZZZ"));
    assert!(matches!(&wrong, Err(SessionError::Rejected(m)) if m.contains("ungültig")), "{:?}", wrong.err());

    let (token, backend) = RemoteBackend::register(&url, "Erna", Some(&codes[0].to_lowercase())).expect("mit gültigem Code");
    assert!(!token.is_empty() && backend.state().coins > 0);
    let again = RemoteBackend::register(&url, "Bert", Some(&codes[0]));
    assert!(matches!(&again, Err(SessionError::Rejected(m)) if m.contains("ungültig")), "Code ist verbraucht");
    // wer schon ein Token hat, braucht keinen Code mehr
    assert!(RemoteBackend::connect(&url, &token).is_ok());
}
