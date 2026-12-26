use std::time::{Duration, SystemTime, UNIX_EPOCH};

use farm_core::{ActionError, Command, Event, GameState, Timestamp};
use ureq::Agent;

use crate::protocol::{
    ApiError, CommandRequest, CommandResponse, ErrorBody, RegisterRequest, RegisterResponse, StateResponse,
};
use crate::{GameBackend, SessionError};

const TIMEOUT: Duration = Duration::from_secs(10);

/// Online-Backend: alle Kommandos gehen an den Server, der die Regeln ausführt (`farm-core`).
/// Der lokale Zustand ist nur der zuletzt bestätigte Stand des Servers.
pub struct RemoteBackend {
    agent: Agent,
    base_url: String,
    token: String,
    state: GameState,
    skew_secs: i64,
    pending_error: Option<SessionError>,
}

fn local_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn new_agent() -> Agent {
    // 4xx/5xx sind hier keine Transportfehler: der Body trägt die Fehlerbeschreibung.
    Agent::config_builder().http_status_as_error(false).timeout_global(Some(TIMEOUT)).tls_config(crate::tls::ureq_tls()).build().into()
}

fn net(e: impl std::fmt::Display) -> SessionError {
    SessionError::Network(e.to_string())
}

impl RemoteBackend {
    /// Meldet einen neuen Spieler an; liefert Token (zum Aufbewahren) und die verbundene Sitzung.
    pub fn register(base_url: &str, name: &str, invite: Option<&str>) -> Result<(String, Self), SessionError> {
        let agent = new_agent();
        let base_url = base_url.trim_end_matches('/').to_string();
        let mut response = agent
            .post(&format!("{base_url}/v1/register"))
            .send_json(&RegisterRequest { name: name.to_string(), invite: invite.map(str::to_string) })
            .map_err(net)?;
        if response.status().as_u16() != 200 {
            return Err(rejection(&mut response));
        }
        let registered: RegisterResponse = response.body_mut().read_json().map_err(net)?;
        let backend = Self::connect(&base_url, &registered.token)?;
        Ok((registered.token, backend))
    }

    /// Verbindet mit einem bekannten Token und lädt den Spielstand.
    pub fn connect(base_url: &str, token: &str) -> Result<Self, SessionError> {
        let agent = new_agent();
        let base_url = base_url.trim_end_matches('/').to_string();
        let mut response = agent
            .get(&format!("{base_url}/v1/state"))
            .header("Authorization", &format!("Bearer {token}"))
            .call()
            .map_err(net)?;
        if response.status().as_u16() != 200 {
            return Err(rejection(&mut response));
        }
        let body: StateResponse = response.body_mut().read_json().map_err(net)?;
        Ok(Self {
            agent,
            base_url,
            token: token.to_string(),
            skew_secs: skew(body.server_time),
            state: body.state,
            pending_error: None,
        })
    }
}

fn skew(server_time: u64) -> i64 {
    i64::try_from(server_time).unwrap_or(i64::MAX) - i64::try_from(local_now()).unwrap_or(0)
}

/// Fehlerantwort des Servers als `SessionError`.
fn rejection(response: &mut ureq::http::Response<ureq::Body>) -> SessionError {
    let status = response.status().as_u16();
    match response.body_mut().read_json::<ErrorBody>() {
        Ok(ErrorBody { error: ApiError::Unauthorized }) => SessionError::Rejected("nicht angemeldet (Token ungültig)".into()),
        Ok(ErrorBody { error: ApiError::BadRequest(msg) }) => SessionError::Rejected(msg),
        Ok(ErrorBody { error: ApiError::RateLimited }) => SessionError::Rejected("zu viele Anfragen, bitte kurz warten".into()),
        Ok(ErrorBody { error: ApiError::Full }) => SessionError::Rejected("Server ist voll".into()),
        Ok(ErrorBody { error: ApiError::InviteRequired }) => SessionError::Rejected("Dieser Server nimmt nur mit Einladungscode auf".into()),
        Ok(ErrorBody { error: ApiError::InviteInvalid }) => SessionError::Rejected("Einladungscode ungültig oder schon benutzt".into()),
        Ok(ErrorBody { error: other }) => SessionError::Rejected(format!("{other:?}")),
        Err(_) => SessionError::Rejected(format!("HTTP {status}")),
    }
}

impl GameBackend for RemoteBackend {
    fn state(&self) -> &GameState {
        &self.state
    }

    /// `now` wird ignoriert: Der Server bestimmt die Zeit.
    fn submit(&mut self, _now: Timestamp, command: Command) -> Result<Vec<Event>, ActionError> {
        let result = self
            .agent
            .post(&format!("{}/v1/command", self.base_url))
            .header("Authorization", &format!("Bearer {}", self.token))
            .send_json(&CommandRequest { command });
        let mut response = match result {
            Ok(r) => r,
            Err(e) => {
                self.pending_error = Some(net(&e));
                return Err(ActionError::Server("nicht erreichbar".into()));
            }
        };
        let status = response.status().as_u16();
        if status == 200 {
            return match response.body_mut().read_json::<CommandResponse>() {
                Ok(body) => {
                    self.state = body.state;
                    self.skew_secs = skew(body.server_time);
                    Ok(body.events)
                }
                Err(e) => {
                    self.pending_error = Some(net(&e));
                    Err(ActionError::Server("unlesbare Antwort".into()))
                }
            };
        }
        match response.body_mut().read_json::<ErrorBody>() {
            Ok(ErrorBody { error: ApiError::Action(action) }) => Err(action),
            Ok(ErrorBody { error: ApiError::Unauthorized }) => Err(ActionError::Server("nicht angemeldet".into())),
            Ok(ErrorBody { error: ApiError::BadRequest(msg) }) => Err(ActionError::Server(msg)),
            Ok(ErrorBody { error: ApiError::RateLimited }) => Err(ActionError::Server("zu viele Anfragen, bitte kurz warten".into())),
            _ => Err(ActionError::Server(format!("HTTP {status}"))),
        }
    }

    fn take_persist_error(&mut self) -> Option<SessionError> {
        self.pending_error.take()
    }

    fn clock_skew_secs(&self) -> i64 {
        self.skew_secs
    }

    fn is_remote(&self) -> bool {
        true
    }
}
