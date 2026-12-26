//! Protokoll zwischen Client und Server (JSON über HTTP, Version 1).
//!
//! * `POST /v1/register`   `RegisterRequest`  -> `RegisterResponse`
//! * `GET  /v1/info`       -> `InfoResponse` (Einladungspflicht, Warteliste offen?)
//! * `POST /v1/invite/check` `InviteCheckRequest` -> `InviteCheckResponse` (verbraucht den Code nicht)
//! * `POST /v1/waitlist`   `WaitlistRequest`  -> `WaitlistResponse`
//! * `GET  /v1/state`      (Bearer-Token)     -> `StateResponse`
//! * `POST /v1/command`    (Bearer-Token) `CommandRequest` -> `CommandResponse`
//! * Dorfplatz (`/v1/village/…`): siehe [`crate::village`]
//!
//! Fehler sind immer `ErrorBody`; der HTTP-Status unterscheidet 401 (Token), 422 (Regelverstoß,
//! `ApiError::Action`), 400 (ungültige Anfrage) und 500.

use farm_core::{ActionError, Command, Event, GameState};
use serde::{Deserialize, Serialize};

pub const API_PREFIX: &str = "/v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisterRequest {
    pub name: String,
    /// Einladungscode; nur nötig, wenn der Server `invite_only` ist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisterResponse {
    pub player_id: String,
    /// Geheimes Token; wird nur hier einmal ausgeliefert.
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InfoResponse {
    pub invite_only: bool,
    pub waitlist_open: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InviteCheckRequest {
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteCheckResponse {
    pub valid: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaitlistRequest {
    pub email: String,
    /// Einwilligung, per E-Mail über Einladungen und Neuigkeiten informiert zu werden (Pflicht).
    pub consent: bool,
    /// Köder für Bots: echte Formulare lassen das Feld leer.
    #[serde(default)]
    pub website: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitlistResponse {
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateResponse {
    pub state: GameState,
    /// Serverzeit in Sekunden (Unix); maßgeblich für alle Zeitstempel im Spielstand.
    pub server_time: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandRequest {
    pub command: Command,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandResponse {
    pub events: Vec<Event>,
    pub state: GameState,
    pub server_time: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail")]
pub enum ApiError {
    /// Regelverstoß (HTTP 422)
    Action(ActionError),
    /// Token fehlt oder ist ungültig (HTTP 401)
    Unauthorized,
    /// Ungültige Anfrage, z. B. unzulässiger Name (HTTP 400)
    BadRequest(String),
    /// Zu viele Anfragen (HTTP 429)
    RateLimited,
    /// Server ist voll, keine neuen Spieler (HTTP 503)
    Full,
    /// Der Server nimmt nur mit Einladungscode auf (HTTP 403)
    InviteRequired,
    /// Code unbekannt oder schon benutzt; absichtlich nicht unterschieden (HTTP 403)
    InviteInvalid,
    /// Interner Fehler (HTTP 500)
    Internal,
    /// Dorfplatz: Anfrage passt nicht zum Stand der Gruppe (veraltete Epoche, Gruppe schon gegründet) (HTTP 409)
    Conflict,
    /// Dorfplatz: Spieler ist stummgeschaltet (HTTP 403)
    Muted,
    /// Dorfplatz: Chat ist auf diesem Server abgeschaltet (HTTP 403)
    ChatOff,
    /// Gesuchtes gibt es nicht, z. B. kein Schlüsselpaket mehr (HTTP 404)
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    pub error: ApiError,
}
