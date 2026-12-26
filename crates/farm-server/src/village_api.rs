//! HTTP-Endpunkte des Dorfplatzes (`/v1/village/…`). Die Regeln stehen in [`crate::village`].

use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use farm_session::protocol::ApiError;
use farm_session::village::{
    ClaimRequest, ClaimResponse, CommitRequest, DeviceRequest, DeviceResponse, FoundRequest, MessageRequest, PostResponse,
    ReportRequest, SyncResponse,
};

use crate::auth::bearer;
use crate::handlers::{allow, check_rate, internal, now, unauthorized, Failure};
use crate::village::{Village, VillageError};
use crate::AppState;

fn failure(e: VillageError) -> Failure {
    match e {
        VillageError::Conflict => Failure(StatusCode::CONFLICT, ApiError::Conflict),
        VillageError::NotFound => Failure(StatusCode::NOT_FOUND, ApiError::NotFound),
        VillageError::Forbidden => Failure(StatusCode::FORBIDDEN, ApiError::BadRequest("Gerät nicht berechtigt".into())),
        VillageError::Muted => Failure(StatusCode::FORBIDDEN, ApiError::Muted),
        VillageError::BadRequest(msg) => Failure(StatusCode::BAD_REQUEST, ApiError::BadRequest(msg)),
        VillageError::Io(msg) => internal("dorfplatz", msg),
    }
}

/// Spieler zum Token (und alle Namen für die Anwesenheitsliste).
fn player(app: &AppState, headers: &HeaderMap) -> Result<(String, Vec<(String, String)>), Failure> {
    let token = bearer(headers).ok_or_else(unauthorized)?;
    let store = app.store.lock().map_err(|e| internal("dorfplatz", e))?;
    let id = store.authenticate(token).ok_or_else(unauthorized)?.id.clone();
    Ok((id, store.names()))
}

/// Dorfplatz sperren und vorher Aufträge des Betreibers und das Aufräumen erledigen.
fn village(app: &AppState) -> Result<std::sync::MutexGuard<'_, Village>, Failure> {
    let mut village = app.village.lock().map_err(|e| internal("dorfplatz", e))?;
    let at = now();
    village.process_inbox(at).map_err(|e| internal("dorfplatz-auftrag", e))?;
    village.prune(at).map_err(|e| internal("dorfplatz-aufräumen", e))?;
    Ok(village)
}

fn chat_on(app: &AppState) -> Result<(), Failure> {
    if app.limits.chat { Ok(()) } else { Err(Failure(StatusCode::FORBIDDEN, ApiError::ChatOff)) }
}

#[derive(serde::Deserialize)]
pub struct SyncQuery {
    #[serde(default)]
    device: String,
    #[serde(default)]
    since: u64,
}

pub async fn sync(State(app): State<Arc<AppState>>, headers: HeaderMap, Query(q): Query<SyncQuery>) -> Result<Json<SyncResponse>, Failure> {
    let (id, names) = player(&app, &headers)?;
    check_rate(&app, &format!("village:{id}"))?;
    let mut village = village(&app)?;
    Ok(Json(village.sync(&id, &q.device, q.since, now(), app.limits.chat, &names)))
}

pub async fn device(State(app): State<Arc<AppState>>, headers: HeaderMap, Json(request): Json<DeviceRequest>) -> Result<Json<DeviceResponse>, Failure> {
    chat_on(&app)?;
    let (id, _) = player(&app, &headers)?;
    check_rate(&app, &format!("village-post:{id}"))?;
    let status = village(&app)?.register_device(&id, request, now()).map_err(failure)?;
    Ok(Json(DeviceResponse { status }))
}

pub async fn found(State(app): State<Arc<AppState>>, headers: HeaderMap, Json(request): Json<FoundRequest>) -> Result<Json<PostResponse>, Failure> {
    chat_on(&app)?;
    let (id, _) = player(&app, &headers)?;
    check_rate(&app, &format!("village-post:{id}"))?;
    let seq = village(&app)?.found(&id, &request).map_err(failure)?;
    Ok(Json(PostResponse { seq }))
}

pub async fn claim(State(app): State<Arc<AppState>>, headers: HeaderMap, Json(request): Json<ClaimRequest>) -> Result<Json<ClaimResponse>, Failure> {
    chat_on(&app)?;
    let (id, _) = player(&app, &headers)?;
    check_rate(&app, &format!("village-post:{id}"))?;
    let key_package = village(&app)?.claim(&id, &request).map_err(failure)?;
    Ok(Json(ClaimResponse { key_package }))
}

pub async fn commit(State(app): State<Arc<AppState>>, headers: HeaderMap, Json(request): Json<CommitRequest>) -> Result<Json<PostResponse>, Failure> {
    chat_on(&app)?;
    let (id, _) = player(&app, &headers)?;
    check_rate(&app, &format!("village-post:{id}"))?;
    let seq = village(&app)?.commit(&id, request, now()).map_err(failure)?;
    Ok(Json(PostResponse { seq }))
}

pub async fn message(State(app): State<Arc<AppState>>, headers: HeaderMap, Json(request): Json<MessageRequest>) -> Result<Json<PostResponse>, Failure> {
    chat_on(&app)?;
    let (id, _) = player(&app, &headers)?;
    let key = format!("{}:{}", id, request.device);
    let (burst, sustained) = (app.limits.chat_burst, app.limits.chat_sustained);
    allow(&app, &format!("msg-burst:{key}"), burst.0, burst.1)?;
    allow(&app, &format!("msg-sustained:{key}"), sustained.0, sustained.1)?;
    let seq = village(&app)?.message(&id, request, now()).map_err(failure)?;
    Ok(Json(PostResponse { seq }))
}

pub async fn report(State(app): State<Arc<AppState>>, headers: HeaderMap, Json(request): Json<ReportRequest>) -> Result<Json<PostResponse>, Failure> {
    chat_on(&app)?;
    let (id, _) = player(&app, &headers)?;
    allow(&app, &format!("report:{id}"), 10, 3_600)?;
    let seq = village(&app)?.report(&id, request, now()).map_err(failure)?;
    Ok(Json(PostResponse { seq }))
}
