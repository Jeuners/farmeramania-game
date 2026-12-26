//! Spielserver: nimmt Kommandos entgegen und führt sie mit den Regeln aus `farm-core` aus.
//! Der Server bestimmt die Zeit; Clients schicken nur Befehle (siehe `farm_session::protocol`).

pub mod admin;
mod auth;
mod handlers;
mod limits;
mod mail;
mod news;
mod store;
mod token;
mod verify;
pub mod village;
mod village_api;
mod waitlist;
mod web;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::routing::{get, post};
use axum::Router;
use farm_core::Catalog;

pub use limits::Limits;
pub use store::StoreError;
use limits::RateLimiter;
use store::Store;

pub(crate) struct AppState {
    pub data_dir: PathBuf,
    pub catalog: Catalog,
    pub store: Mutex<Store>,
    pub limiter: Mutex<RateLimiter>,
    pub limits: Limits,
    pub village: Mutex<village::Village>,
}

/// Spieler (ID, Name) aus dem Datenordner, für Verwaltungsbefehle.
pub fn player_names(data_dir: &std::path::Path) -> Result<Vec<(String, String)>, StoreError> {
    Ok(Store::open(data_dir.to_path_buf())?.names())
}

/// Spieler-ID zu einem Namen; Fehlertext, wenn keiner oder mehrere so heißen.
pub fn player_id(data_dir: &std::path::Path, name: &str) -> Result<String, String> {
    Store::open(data_dir.to_path_buf()).map_err(|e| e.to_string())?.id_by_name(name).ok_or_else(|| format!("Kein eindeutiger Spieler „{name}“"))
}

/// Baut den Router; Spielerdaten liegen als JSON-Dateien in `data_dir`.
pub fn app(data_dir: PathBuf) -> Result<Router, StoreError> {
    app_with(data_dir, Limits::default())
}

/// Wie [`app`], mit eigenen Grenzen (Tests, Betrieb).
pub fn app_with(data_dir: PathBuf, limits: Limits) -> Result<Router, StoreError> {
    let loaded = Catalog::load(limits.catalog_dir.as_deref());
    if let Some(warning) = &loaded.warning {
        eprintln!("{warning}");
    }
    let catalog = loaded.catalog;
    let state = Arc::new(AppState {
        catalog,
        data_dir: data_dir.clone(),
        store: Mutex::new(Store::open(data_dir.clone())?),
        village: Mutex::new(village::Village::open(&data_dir, handlers::now())?),
        limiter: Mutex::new(RateLimiter::default()),
        limits,
    });
    let game_only = state.limits.game_only;
    let game = Router::new()
        .route("/v1/health", get(handlers::health))
        .route("/v1/info", get(handlers::info))
        .route("/v1/register", post(handlers::register))
        .route("/v1/state", get(handlers::state))
        .route("/v1/command", post(handlers::command))
        .route("/v1/village/sync", get(village_api::sync))
        .route("/v1/village/device", post(village_api::device))
        .route("/v1/village/found", post(village_api::found))
        .route("/v1/village/claim", post(village_api::claim))
        .route("/v1/village/commit", post(village_api::commit))
        .route("/v1/village/message", post(village_api::message))
        .route("/v1/village/report", post(village_api::report));
    let router = if game_only {
        // alles außer der Spiel-Schnittstelle: 404 ohne Inhalt
        game.fallback(|| async { axum::http::StatusCode::NOT_FOUND })
    } else {
        game.route("/v1/invite/check", post(handlers::invite_check))
            .route("/v1/waitlist", post(handlers::waitlist))
            .route("/bestaetigen", get(handlers::confirm_page))
            .route("/abmelden", get(handlers::unsubscribe_page).post(handlers::unsubscribe_do))
            .fallback(web::page)
    };
    Ok(router.with_state(state))
}
