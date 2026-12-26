//! Weg zum Server. [`HttpTransport`] spricht HTTPS mit Post-Quanten-TLS (siehe `farm_session::tls`); Tests können
//! andere Wege einsetzen.

use std::time::Duration;

use farm_session::protocol::{ApiError, ErrorBody};
use farm_session::village::{
    ClaimRequest, ClaimResponse, CommitRequest, DeviceRequest, DeviceResponse, FoundRequest, MessageRequest, PostResponse,
    ReportRequest, SyncResponse,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use ureq::Agent;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetError {
    /// Server nicht erreichbar oder Antwort unlesbar
    Offline(String),
    /// Stand hat sich geändert (Epoche, Gruppe) – erst abgleichen, dann neu versuchen
    Conflict,
    NotFound,
    Muted,
    ChatOff,
    RateLimited,
    Unauthorized,
    Rejected(String),
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Offline(e) => write!(f, "Server nicht erreichbar ({e})"),
            Self::Conflict => write!(f, "Stand veraltet"),
            Self::NotFound => write!(f, "nicht gefunden"),
            Self::Muted => write!(f, "stummgeschaltet"),
            Self::ChatOff => write!(f, "Dorfplatz ist abgeschaltet"),
            Self::RateLimited => write!(f, "zu schnell, kurz warten"),
            Self::Unauthorized => write!(f, "nicht angemeldet"),
            Self::Rejected(e) => write!(f, "abgelehnt: {e}"),
        }
    }
}

pub trait Transport {
    fn sync(&self, device: &str, since: u64) -> Result<SyncResponse, NetError>;
    fn device(&self, request: &DeviceRequest) -> Result<DeviceResponse, NetError>;
    fn found(&self, request: &FoundRequest) -> Result<PostResponse, NetError>;
    fn claim(&self, request: &ClaimRequest) -> Result<ClaimResponse, NetError>;
    fn commit(&self, request: &CommitRequest) -> Result<PostResponse, NetError>;
    fn message(&self, request: &MessageRequest) -> Result<PostResponse, NetError>;
    fn report(&self, request: &ReportRequest) -> Result<PostResponse, NetError>;
}

pub struct HttpTransport {
    agent: Agent,
    base: String,
    token: String,
}

impl HttpTransport {
    pub fn new(base_url: &str, token: &str) -> Self {
        let agent = Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(15)))
            .tls_config(farm_session::tls::ureq_tls())
            .build()
            .into();
        Self { agent, base: base_url.trim_end_matches('/').to_string(), token: token.to_string() }
    }

    fn read<T: DeserializeOwned>(mut response: ureq::http::Response<ureq::Body>) -> Result<T, NetError> {
        let status = response.status().as_u16();
        // Commits mit großem Gruppenbaum können einige hundert KB haben
        let body = response.body_mut().with_config().limit(8 * 1024 * 1024).read_to_vec().map_err(|e| NetError::Offline(e.to_string()))?;
        if status == 200 {
            return serde_json::from_slice(&body).map_err(|e| NetError::Offline(e.to_string()));
        }
        Err(match serde_json::from_slice::<ErrorBody>(&body).map(|b| b.error) {
            Ok(ApiError::Conflict) => NetError::Conflict,
            Ok(ApiError::NotFound) => NetError::NotFound,
            Ok(ApiError::Muted) => NetError::Muted,
            Ok(ApiError::ChatOff) => NetError::ChatOff,
            Ok(ApiError::RateLimited) => NetError::RateLimited,
            Ok(ApiError::Unauthorized) => NetError::Unauthorized,
            Ok(ApiError::BadRequest(msg)) => NetError::Rejected(msg),
            Ok(other) => NetError::Rejected(format!("{other:?}")),
            Err(_) => NetError::Rejected(format!("HTTP {status}")),
        })
    }

    fn post<Q: Serialize, R: DeserializeOwned>(&self, path: &str, request: &Q) -> Result<R, NetError> {
        let body = serde_json::to_vec(request).map_err(|e| NetError::Rejected(e.to_string()))?;
        let response = self
            .agent
            .post(&format!("{}{path}", self.base))
            .header("Authorization", &format!("Bearer {}", self.token))
            .header("Content-Type", "application/json")
            .send(&body[..])
            .map_err(|e| NetError::Offline(e.to_string()))?;
        Self::read(response)
    }
}

impl Transport for HttpTransport {
    fn sync(&self, device: &str, since: u64) -> Result<SyncResponse, NetError> {
        let response = self
            .agent
            .get(&format!("{}/v1/village/sync?device={device}&since={since}", self.base))
            .header("Authorization", &format!("Bearer {}", self.token))
            .call()
            .map_err(|e| NetError::Offline(e.to_string()))?;
        Self::read(response)
    }

    fn device(&self, request: &DeviceRequest) -> Result<DeviceResponse, NetError> {
        self.post("/v1/village/device", request)
    }

    fn found(&self, request: &FoundRequest) -> Result<PostResponse, NetError> {
        self.post("/v1/village/found", request)
    }

    fn claim(&self, request: &ClaimRequest) -> Result<ClaimResponse, NetError> {
        self.post("/v1/village/claim", request)
    }

    fn commit(&self, request: &CommitRequest) -> Result<PostResponse, NetError> {
        self.post("/v1/village/commit", request)
    }

    fn message(&self, request: &MessageRequest) -> Result<PostResponse, NetError> {
        self.post("/v1/village/message", request)
    }

    fn report(&self, request: &ReportRequest) -> Result<PostResponse, NetError> {
        self.post("/v1/village/report", request)
    }
}
