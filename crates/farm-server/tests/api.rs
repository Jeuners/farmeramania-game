use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use axum::Router;
use farm_core::{ActionError, Catalog, Command, GameState};
use farm_session::protocol::{
    ApiError, CommandRequest, CommandResponse, ErrorBody, RegisterRequest, RegisterResponse, StateResponse,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use tower::ServiceExt;

async fn call(app: &Router, method: &str, uri: &str, token: Option<&str>, body: Option<String>) -> (StatusCode, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri).header("content-type", "application/json");
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    let request = builder.body(Body::from(body.unwrap_or_default())).unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    (status, to_bytes(response.into_body(), usize::MAX).await.unwrap().to_vec())
}

fn json<T: Serialize>(value: &T) -> Option<String> {
    Some(serde_json::to_string(value).unwrap())
}

fn parse<T: DeserializeOwned>(bytes: &[u8]) -> T {
    serde_json::from_slice(bytes).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(bytes)))
}

async fn register(app: &Router, name: &str) -> RegisterResponse {
    let (status, body) = call(app, "POST", "/v1/register", None, json(&RegisterRequest { name: name.into(), invite: None })).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    parse(&body)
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

fn plant(x: u8, y: u8) -> Option<String> {
    json(&CommandRequest { command: Command::Plant { item: "wheat".into(), x, y } })
}

#[tokio::test]
async fn health_is_ok() {
    let dir = tempfile::tempdir().unwrap();
    let app = farm_server::app(dir.path().to_path_buf()).unwrap();
    let (status, body) = call(&app, "GET", "/v1/health", None, None).await;
    assert_eq!((status, body), (StatusCode::OK, b"ok".to_vec()));
}

#[tokio::test]
async fn registering_creates_a_player_with_a_fresh_game() {
    let dir = tempfile::tempdir().unwrap();
    let app = farm_server::app(dir.path().to_path_buf()).unwrap();
    let registered = register(&app, "Erna").await;
    let (status, body) = call(&app, "GET", "/v1/state", Some(&registered.token), None).await;
    assert_eq!(status, StatusCode::OK);
    let state: StateResponse = parse(&body);
    assert_eq!(state.state, GameState::new_game());
    assert!(state.server_time > 1_700_000_000);
}

#[tokio::test]
async fn invalid_names_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let app = farm_server::app(dir.path().to_path_buf()).unwrap();
    for name in ["", "   ", &"x".repeat(33), "tab\there"] {
        let (status, body) = call(&app, "POST", "/v1/register", None, json(&RegisterRequest { name: name.into(), invite: None })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "Name {name:?}");
        assert!(matches!(parse::<ErrorBody>(&body).error, ApiError::BadRequest(_)));
    }
}

#[tokio::test]
async fn requests_without_a_valid_token_are_unauthorized() {
    let dir = tempfile::tempdir().unwrap();
    let app = farm_server::app(dir.path().to_path_buf()).unwrap();
    for token in [None, Some("falsch")] {
        let (status, body) = call(&app, "GET", "/v1/state", token, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(parse::<ErrorBody>(&body).error, ApiError::Unauthorized);
        let (status, _) = call(&app, "POST", "/v1/command", token, plant(0, 0)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn commands_are_applied_by_the_server_and_persist_in_the_state() {
    let dir = tempfile::tempdir().unwrap();
    let app = farm_server::app(dir.path().to_path_buf()).unwrap();
    let token = register(&app, "Erna").await.token;
    let (x, y) = zone_one_tile();

    let (status, body) = call(&app, "POST", "/v1/command", Some(&token), plant(x, y)).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let reply: CommandResponse = parse(&body);
    assert_eq!(reply.events.len(), 2, "Acker angelegt und gesät");
    assert_eq!(reply.state.garden.plots.len(), 1);
    assert_eq!(reply.state.coins, 1_000_00 - 3_00 - 5_00);

    let (_, body) = call(&app, "GET", "/v1/state", Some(&token), None).await;
    assert_eq!(parse::<StateResponse>(&body).state, reply.state);
}

#[tokio::test]
async fn seedlab_commands_travel_over_http_and_follow_the_rules() {
    let dir = tempfile::tempdir().unwrap();
    let app = farm_server::app(dir.path().to_path_buf()).unwrap();
    let token = register(&app, "Erna").await.token;
    // Neues Spiel (Level 5): die Saatstube ist zu, der Server sagt es mit 422
    let cross = json(&CommandRequest { command: Command::CrossStart { mother: farm_core::Parent::Plant("wheat".into()), father: farm_core::Parent::Plant("carrot".into()) } });
    let (status, body) = call(&app, "POST", "/v1/command", Some(&token), cross).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{}", String::from_utf8_lossy(&body));
    let show = json(&CommandRequest { command: Command::ShowEnter { entries: vec![1] } });
    let (status, _) = call(&app, "POST", "/v1/command", Some(&token), show).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn rule_violations_are_422_and_leave_the_state_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let app = farm_server::app(dir.path().to_path_buf()).unwrap();
    let token = register(&app, "Erna").await.token;
    let harvest = json(&CommandRequest { command: Command::Harvest { x: 0, y: 0 } });
    let (status, body) = call(&app, "POST", "/v1/command", Some(&token), harvest).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(parse::<ErrorBody>(&body).error, ApiError::Action(ActionError::NothingThere));
    let (_, body) = call(&app, "GET", "/v1/state", Some(&token), None).await;
    assert_eq!(parse::<StateResponse>(&body).state, GameState::new_game());
}

#[tokio::test]
async fn malformed_bodies_never_cause_a_server_error() {
    let dir = tempfile::tempdir().unwrap();
    let app = farm_server::app(dir.path().to_path_buf()).unwrap();
    let token = register(&app, "Erna").await.token;
    for body in ["{kaputt", r#"{"command":{"Unbekannt":{}}}"#, ""] {
        let (status, _) = call(&app, "POST", "/v1/command", Some(&token), Some(body.to_string())).await;
        assert!(status.is_client_error(), "{body:?} -> {status}");
    }
}

#[tokio::test]
async fn players_are_isolated_from_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let app = farm_server::app(dir.path().to_path_buf()).unwrap();
    let (a, b) = (register(&app, "A").await, register(&app, "B").await);
    assert_ne!(a.player_id, b.player_id);
    let (x, y) = zone_one_tile();
    call(&app, "POST", "/v1/command", Some(&a.token), plant(x, y)).await;
    let (_, body) = call(&app, "GET", "/v1/state", Some(&b.token), None).await;
    assert!(parse::<StateResponse>(&body).state.garden.plots.is_empty());
}

#[tokio::test]
async fn state_survives_a_server_restart_and_tokens_are_not_stored_in_plain_text() {
    let dir = tempfile::tempdir().unwrap();
    let token = {
        let app = farm_server::app(dir.path().to_path_buf()).unwrap();
        let token = register(&app, "Erna").await.token;
        let (x, y) = zone_one_tile();
        call(&app, "POST", "/v1/command", Some(&token), plant(x, y)).await;
        token
    };
    let app = farm_server::app(dir.path().to_path_buf()).unwrap();
    let (status, body) = call(&app, "GET", "/v1/state", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<StateResponse>(&body).state.garden.plots.len(), 1);

    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            continue;
        }
        let text = std::fs::read_to_string(path).unwrap();
        assert!(!text.contains(&token), "Token liegt im Klartext auf der Platte");
    }
}

fn limited(dir: &std::path::Path, limits: farm_server::Limits) -> Router {
    farm_server::app_with(dir.to_path_buf(), limits).unwrap()
}

#[tokio::test]
async fn too_many_requests_get_429_but_other_players_are_unaffected() {
    let dir = tempfile::tempdir().unwrap();
    let app = limited(dir.path(), farm_server::Limits { requests_per_window: 3, window_secs: 3_600, ..Default::default() });
    let (a, b) = (register(&app, "A").await, register(&app, "B").await);
    for _ in 0..3 {
        assert_eq!(call(&app, "GET", "/v1/state", Some(&a.token), None).await.0, StatusCode::OK);
    }
    let (status, body) = call(&app, "GET", "/v1/state", Some(&a.token), None).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(parse::<ErrorBody>(&body).error, ApiError::RateLimited);
    assert_eq!(call(&app, "GET", "/v1/state", Some(&b.token), None).await.0, StatusCode::OK);
}

#[tokio::test]
async fn registrations_are_limited() {
    let dir = tempfile::tempdir().unwrap();
    let app = limited(dir.path(), farm_server::Limits { registrations_per_window: 2, registration_window_secs: 3_600, ..Default::default() });
    register(&app, "A").await;
    register(&app, "B").await;
    let (status, _) = call(&app, "POST", "/v1/register", None, json(&RegisterRequest { name: "C".into(), invite: None })).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn a_full_server_accepts_no_new_players() {
    let dir = tempfile::tempdir().unwrap();
    let app = limited(dir.path(), farm_server::Limits { max_players: 1, ..Default::default() });
    register(&app, "A").await;
    let (status, body) = call(&app, "POST", "/v1/register", None, json(&RegisterRequest { name: "B".into(), invite: None })).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(parse::<ErrorBody>(&body).error, ApiError::Full);
}

#[tokio::test]
async fn mill_cancel_is_handled_by_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let app = farm_server::app(dir.path().to_path_buf()).unwrap();
    let token = register(&app, "Erna").await.token;
    let cancel = json(&CommandRequest { command: Command::MillCancel { index: 1 } });
    let (status, body) = call(&app, "POST", "/v1/command", Some(&token), cancel).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(parse::<ErrorBody>(&body).error, ApiError::Action(ActionError::NoMillJob));
}

#[tokio::test]
async fn game_only_mode_offers_nothing_but_the_game_interface() {
    let dir = tempfile::tempdir().unwrap();
    let limits = farm_server::Limits { game_only: true, ..farm_server::Limits::default() };
    let app = farm_server::app_with(dir.path().to_path_buf(), limits).unwrap();
    for (method, uri) in [("GET", "/"), ("GET", "/datenschutz"), ("GET", "/impressum"), ("POST", "/v1/waitlist"), ("POST", "/v1/invite/check"), ("GET", "/bestaetigen")] {
        let (status, body) = call(&app, method, uri, None, Some("{}".into())).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
        assert!(body.is_empty(), "{uri}: keine Seite");
    }
    let (status, _) = call(&app, "GET", "/v1/info", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let token = register(&app, "Erna").await.token;
    let (x, y) = zone_one_tile();
    let (status, _) = call(&app, "POST", "/v1/command", Some(&token), plant(x, y)).await;
    assert_eq!(status, StatusCode::OK);
}

async fn notices(app: &Router, token: &str) -> Vec<String> {
    let (status, body) = call(app, "GET", "/v1/village/sync?device=0000000000000001&since=0", Some(token), None).await;
    assert_eq!(status, StatusCode::OK);
    let sync: farm_session::village::SyncResponse = parse(&body);
    sync.entries.into_iter().filter(|e| e.kind == farm_session::village::EntryKind::Notice).map(|e| e.text).collect()
}

/// Gibt dem Spieler viel Geld (direkt in der Datei, Server danach neu öffnen).
fn make_rich(dir: &std::path::Path) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) == Some("json") {
            let mut player: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            player["state"]["coins"] = serde_json::json!(100_000_000_00u64);
            std::fs::write(&path, player.to_string()).unwrap();
        }
    }
}

#[tokio::test]
async fn village_notices_welcome_newcomers_and_report_successes_unless_switched_off() {
    let dir = tempfile::tempdir().unwrap();
    let app = farm_server::app(dir.path().to_path_buf()).unwrap();
    let erna = register(&app, "Erna").await.token;
    assert_eq!(notices(&app, &erna).await, vec!["Erna ist neu im Dorf. Herzlich willkommen!".to_string()]);
    drop(app);
    make_rich(dir.path());
    let app = farm_server::app(dir.path().to_path_buf()).unwrap();
    let buy = |layout: usize| json(&CommandRequest { command: Command::BuyGarden { layout } });
    let (status, body) = call(&app, "POST", "/v1/command", Some(&erna), buy(0)).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    assert!(notices(&app, &erna).await.contains(&"Erna hat einen weiteren Garten gekauft.".to_string()));

    let off = json(&CommandRequest { command: Command::SetVillageNews { on: false } });
    let (status, body) = call(&app, "POST", "/v1/command", Some(&erna), off).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!parse::<CommandResponse>(&body).state.settings.village_news);
    let before = notices(&app, &erna).await.len();
    let (status, _) = call(&app, "POST", "/v1/command", Some(&erna), buy(2)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(notices(&app, &erna).await.len(), before, "abgeschaltet: keine Anzeige");
}
