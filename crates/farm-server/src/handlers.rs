use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use farm_core::apply;
use farm_session::protocol::{
    ApiError, CommandRequest, CommandResponse, ErrorBody, InfoResponse, InviteCheckRequest, InviteCheckResponse, RegisterRequest,
    RegisterResponse, StateResponse, WaitlistRequest, WaitlistResponse,
};

use crate::admin::{self, Confirmed, Joined};
use crate::auth::bearer;
use crate::{mail, token, web};
use crate::AppState;

const MAX_NAME_CHARS: usize = 32;
/// So lange wartet der Server, bevor er eine Bestätigungsmail für dieselbe Adresse erneut verschickt.
const RESEND_AFTER_SECS: u64 = 600;

/// Fehler mit passendem HTTP-Status und einheitlichem Body (`ErrorBody`).
pub struct Failure(pub StatusCode, pub ApiError);

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (self.0, Json(ErrorBody { error: self.1 })).into_response()
    }
}

pub(crate) fn internal(context: &str, error: impl std::fmt::Display) -> Failure {
    eprintln!("Fehler ({context}): {error}"); // Details nur ins Serverlog, nie an den Client
    Failure(StatusCode::INTERNAL_SERVER_ERROR, ApiError::Internal)
}

pub(crate) fn rate_limited() -> Failure {
    Failure(StatusCode::TOO_MANY_REQUESTS, ApiError::RateLimited)
}

pub(crate) fn unauthorized() -> Failure {
    Failure(StatusCode::UNAUTHORIZED, ApiError::Unauthorized)
}

pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Zählt die Anfrage gegen das Fenster des Schlüssels; sonst 429.
pub(crate) fn check_rate(app: &AppState, key: &str) -> Result<(), Failure> {
    let allowed = app
        .limiter
        .lock()
        .map_err(|e| internal("limiter", e))?
        .allow(key, now(), app.limits.requests_per_window, app.limits.window_secs);
    if allowed {
        Ok(())
    } else {
        Err(rate_limited())
    }
}

pub async fn health() -> &'static str {
    "ok"
}

/// Anfragender für die Begrenzungen. Vertrauenswürdig ist nur, was der Proxy davor setzt: `CF-Connecting-IP`
/// (Cloudflare) oder der LETZTE Eintrag von `X-Forwarded-For` (die Adresse, die der nächste Proxy gesehen hat;
/// vorangestellte Einträge kann der Client erfinden). Ohne beides: „direct“.
fn client_key(headers: &HeaderMap) -> String {
    let plausible = |v: &&str| !v.is_empty() && v.len() <= 45 && v.chars().all(|c| c.is_ascii_hexdigit() || c == '.' || c == ':');
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    header("cf-connecting-ip")
        .map(str::trim)
        .filter(plausible)
        .or_else(|| header("x-forwarded-for").and_then(|v| v.split(',').next_back()).map(str::trim).filter(plausible))
        .unwrap_or("direct")
        .to_string()
}

pub(crate) fn allow(app: &AppState, key: &str, max: u32, window: u64) -> Result<(), Failure> {
    let allowed = app.limiter.lock().map_err(|e| internal("limiter", e))?.allow(key, now(), max, window);
    if allowed { Ok(()) } else { Err(rate_limited()) }
}

fn forbidden_invite() -> Failure {
    Failure(StatusCode::FORBIDDEN, ApiError::InviteInvalid)
}

pub async fn info(State(app): State<Arc<AppState>>) -> Json<InfoResponse> {
    Json(InfoResponse { invite_only: app.limits.invite_only, waitlist_open: true })
}

/// Prüft einen Code, ohne ihn zu verbrauchen. Begrenzt je Client, damit niemand Codes durchprobiert.
pub async fn invite_check(
    State(app): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(request): Json<InviteCheckRequest>,
) -> Result<Json<InviteCheckResponse>, Failure> {
    allow(&app, &format!("invite:{}", client_key(&headers)), app.limits.invite_tries_per_window, app.limits.invite_window_secs)?;
    let valid = admin::invite_valid(&app.data_dir, &request.code).map_err(|e| internal("invite_check", e))?;
    Ok(Json(InviteCheckResponse { valid }))
}

pub async fn waitlist(
    State(app): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(request): Json<WaitlistRequest>,
) -> Result<Json<WaitlistResponse>, Failure> {
    allow(&app, &format!("waitlist:{}", client_key(&headers)), app.limits.waitlist_per_window, app.limits.waitlist_window_secs)?;
    let ok = Json(WaitlistResponse { ok: true });
    if !request.website.trim().is_empty() {
        return Ok(ok); // Bot: stillschweigend verwerfen, keine Rückmeldung
    }
    if !request.consent {
        return Err(Failure(StatusCode::BAD_REQUEST, ApiError::BadRequest("Bitte stimme dem Erhalt von Neuigkeiten zu.".into())));
    }
    let email = admin::normalize_email(&request.email);
    if !admin::valid_email(&email) {
        return Err(Failure(StatusCode::BAD_REQUEST, ApiError::BadRequest("Bitte gib eine gültige E-Mail-Adresse an.".into())));
    }
    let at = now();
    let to_mail = match admin::waitlist_add(&app.data_dir, &email, at, app.limits.waitlist_max).map_err(|e| internal("waitlist", e))? {
        Joined::New { id } => Some(id),
        // Noch nicht bestätigt und die letzte Mail ist eine Weile her: Bestätigung erneut schicken
        Joined::Existing { id, confirmed: false, last_mail } if last_mail.is_none_or(|t| at.saturating_sub(t) >= RESEND_AFTER_SECS) => Some(id),
        Joined::Existing { .. } => None,
        Joined::Full => return Err(Failure(StatusCode::SERVICE_UNAVAILABLE, ApiError::Full)),
    };
    if let Some(id) = to_mail {
        send_confirmation(&app, &email, &id, at).map_err(|e| internal("bestätigungsmail", e))?;
    }
    Ok(ok) // immer dieselbe Antwort: Adressen lassen sich nicht erraten
}

pub async fn register(
    State(app): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(request): Json<RegisterRequest>,
) -> Result<Json<RegisterResponse>, Failure> {
    let name = request.name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS || name.chars().any(char::is_control) {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            ApiError::BadRequest(format!("Name muss 1 bis {MAX_NAME_CHARS} Zeichen haben, ohne Steuerzeichen")),
        ));
    }
    let blocked = !app
        .limiter
        .lock()
        .map_err(|e| internal("limiter", e))?
        .allow("register", now(), app.limits.registrations_per_window, app.limits.registration_window_secs);
    if blocked {
        return Err(rate_limited());
    }
    if app.store.lock().map_err(|e| internal("register", e))?.player_count() >= app.limits.max_players {
        return Err(Failure(StatusCode::SERVICE_UNAVAILABLE, ApiError::Full));
    }
    if app.limits.invite_only {
        let code = request.invite.as_deref().filter(|c| !c.trim().is_empty()).ok_or(Failure(StatusCode::FORBIDDEN, ApiError::InviteRequired))?;
        allow(&app, &format!("invite:{}", client_key(&headers)), app.limits.invite_tries_per_window, app.limits.invite_window_secs)?;
        // Der Code wird nur verbraucht, wenn die Anmeldung gelingt.
        let mut created = None;
        let outcome = admin::redeem_invite(&app.data_dir, code, now(), || {
            let (id, token) = app.store.lock().map_err(|e| e.to_string())?.register(name).map_err(|e| e.to_string())?;
            created = Some((id.clone(), token));
            Ok::<String, String>(id)
        })
        .map_err(|e| internal("invite", e))?;
        return match (outcome, created) {
            (None, _) => Err(forbidden_invite()),
            (Some(Err(e)), _) => Err(internal("register", e)),
            (Some(Ok(_)), Some((player_id, token))) => {
                if app.limits.chat {
                    announce(&app, &[crate::news::welcome(name)]);
                }
                Ok(Json(RegisterResponse { player_id, token }))
            }
            (Some(Ok(_)), None) => Err(internal("register", "Spieler fehlt")),
        };
    }
    let (player_id, token) = app
        .store
        .lock()
        .map_err(|e| internal("register", e))?
        .register(name)
        .map_err(|e| internal("register", e))?;
    if app.limits.chat {
        announce(&app, &[crate::news::welcome(name)]);
    }
    Ok(Json(RegisterResponse { player_id, token }))
}

pub async fn state(State(app): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<StateResponse>, Failure> {
    let token = bearer(&headers).ok_or_else(unauthorized)?;
    let store = app.store.lock().map_err(|e| internal("state", e))?;
    let player = store.authenticate(token).ok_or_else(unauthorized)?;
    check_rate(&app, &format!("state:{}", player.id))?;
    let response = StateResponse { state: player.state.clone(), server_time: now() };
    let id = player.id.clone();
    drop(store);
    seen(&app, &id);
    Ok(Json(response))
}

pub async fn command(
    State(app): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(request): Json<CommandRequest>,
) -> Result<Json<CommandResponse>, Failure> {
    let token = bearer(&headers).ok_or_else(unauthorized)?;
    let mut store = app.store.lock().map_err(|e| internal("command", e))?;
    let player = store.authenticate(token).ok_or_else(unauthorized)?;
    let (id, name, current) = (player.id.clone(), player.name.clone(), player.state.clone());
    check_rate(&app, &format!("cmd:{id}"))?;

    let server_time = now();
    let (next, events) = apply(&current, &app.catalog, server_time, &request.command)
        .map_err(|e| Failure(StatusCode::UNPROCESSABLE_ENTITY, ApiError::Action(e)))?;
    store.update_state(&id, next.clone()).map_err(|e| internal("command speichern", e))?;
    drop(store);
    seen(&app, &id);
    if app.limits.chat && next.settings.village_news {
        announce(&app, &crate::news::notices(&name, &events));
    }
    Ok(Json(CommandResponse { events, state: next, server_time }))
}

/// Dorf-Anzeigen schreiben (Fehler nur ins Log: das Spiel geht vor).
fn announce(app: &AppState, texts: &[String]) {
    if texts.is_empty() {
        return;
    }
    if let Ok(mut village) = app.village.lock() {
        for text in texts {
            if let Err(e) = village.notice(text, now()) {
                eprintln!("Dorf-Anzeige nicht geschrieben: {e}");
            }
        }
    }
}

/// „Wer ist da“: jede Spielaktion zählt als Anwesenheit.
fn seen(app: &AppState, player: &str) {
    if let Ok(mut village) = app.village.lock() {
        village.touch(player, None, now());
    }
}

fn mail_config(app: &AppState) -> mail::MailConfig {
    mail::MailConfig { public_url: app.limits.public_url.trim_end_matches('/').to_string(), from: app.limits.mail_from.clone(), command: app.limits.mail_command.clone() }
}

/// Legt die Bestätigungsmail in den Ausgang (und übergibt sie, wenn ein Mailbefehl eingestellt ist).
fn send_confirmation(app: &AppState, email: &str, id: &str, at: u64) -> std::io::Result<()> {
    let secret = admin::secret(&app.data_dir)?;
    let config = mail_config(app);
    let confirm = format!("{}/bestaetigen?t={}", config.public_url, token::make(&secret, "confirm", id));
    let unsubscribe = format!("{}/abmelden?t={}", config.public_url, token::make(&secret, "unsub", id));
    let message = mail::confirmation(&config, email, &confirm, &unsubscribe, &mail::rfc2822(at));
    mail::deliver(&app.data_dir, &config, &format!("{at}-{id}"), &message)?;
    admin::mark_mailed(&app.data_dir, id, at)
}

#[derive(serde::Deserialize)]
pub struct TokenParam {
    #[serde(default)]
    t: String,
}

fn invalid_link() -> Response {
    web::message(StatusCode::BAD_REQUEST, "Link ungültig", "Dieser Link ist ungültig oder abgelaufen. Trag dich bei Bedarf einfach noch einmal auf der Startseite ein.", "")
}

/// Bestätigungslink aus der Mail (ändert sich nicht, wenn man ihn mehrfach öffnet).
pub async fn confirm_page(State(app): State<Arc<AppState>>, axum::extract::Query(param): axum::extract::Query<TokenParam>) -> Response {
    let Ok(secret) = admin::secret(&app.data_dir) else { return web::message(StatusCode::INTERNAL_SERVER_ERROR, "Fehler", "Das hat leider nicht geklappt. Bitte versuche es später noch einmal.", "") };
    let Some(id) = token::verify(&secret, "confirm", &param.t) else { return invalid_link() };
    match admin::confirm(&app.data_dir, &id, now()) {
        Ok(Confirmed::Now) => web::message(StatusCode::OK, "Adresse bestätigt", "Danke! Du stehst jetzt auf der Warteliste und bekommst Nachricht, sobald es neue Einladungen gibt.", ""),
        Ok(Confirmed::Already) => web::message(StatusCode::OK, "Schon bestätigt", "Deine Adresse war bereits bestätigt. Du musst nichts weiter tun.", ""),
        Ok(Confirmed::Unknown) => invalid_link(),
        Err(e) => {
            eprintln!("Fehler (bestätigen): {e}");
            web::message(StatusCode::INTERNAL_SERVER_ERROR, "Fehler", "Das hat leider nicht geklappt. Bitte versuche es später noch einmal.", "")
        }
    }
}

/// Abmeldelink: zeigt nur ein Formular, damit automatische Link-Prüfer in Mail-Programmen niemanden abmelden.
pub async fn unsubscribe_page(State(app): State<Arc<AppState>>, axum::extract::Query(param): axum::extract::Query<TokenParam>) -> Response {
    let Ok(secret) = admin::secret(&app.data_dir) else { return invalid_link() };
    if token::verify(&secret, "unsub", &param.t).is_none() {
        return invalid_link();
    }
    let form = format!("<form method=\"post\" action=\"/abmelden\"><input type=\"hidden\" name=\"t\" value=\"{}\"><button class=\"btn btn-primary\" type=\"submit\">Jetzt austragen</button></form>", param.t);
    web::message(StatusCode::OK, "Abmelden", "Möchtest du deine E-Mail-Adresse von der Warteliste löschen?", &form)
}

pub async fn unsubscribe_do(State(app): State<Arc<AppState>>, axum::extract::Form(param): axum::extract::Form<TokenParam>) -> Response {
    let Ok(secret) = admin::secret(&app.data_dir) else { return invalid_link() };
    let Some(id) = token::verify(&secret, "unsub", &param.t) else { return invalid_link() };
    match admin::remove(&app.data_dir, &id) {
        Ok(_) => web::message(StatusCode::OK, "Abgemeldet", "Deine Adresse wurde gelöscht. Du bekommst keine weiteren Nachrichten.", ""),
        Err(e) => {
            eprintln!("Fehler (abmelden): {e}");
            web::message(StatusCode::INTERNAL_SERVER_ERROR, "Fehler", "Das hat leider nicht geklappt. Bitte versuche es später noch einmal.", "")
        }
    }
}
