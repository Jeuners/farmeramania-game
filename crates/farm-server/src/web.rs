//! Die ausgelieferte Hauptseite: eingebettete Dateien (nichts wird von der Platte gelesen, kein Pfad lässt sich
//! hinausschieben), strenge Sicherheitsköpfe, keine externen Ressourcen.

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};

const CSP: &str = "default-src 'none'; img-src 'self'; style-src 'self'; script-src 'self'; connect-src 'self'; font-src 'self'; \
                   base-uri 'none'; form-action 'self'; frame-ancestors 'none'";
const ASSET_CACHE: &str = "public, max-age=86400";
const PAGE_CACHE: &str = "no-cache";

struct Asset {
    path: &'static str,
    content_type: &'static str,
    body: &'static [u8],
    cache: &'static str,
}

const ASSETS: &[Asset] = &[
    Asset { path: "/", content_type: "text/html; charset=utf-8", body: include_bytes!("../web/index.html"), cache: PAGE_CACHE },
    Asset { path: "/datenschutz", content_type: "text/html; charset=utf-8", body: include_bytes!("../web/datenschutz.html"), cache: PAGE_CACHE },
    Asset { path: "/impressum", content_type: "text/html; charset=utf-8", body: include_bytes!("../web/impressum.html"), cache: PAGE_CACHE },
    Asset { path: "/site.css", content_type: "text/css; charset=utf-8", body: include_bytes!("../web/site.css"), cache: PAGE_CACHE },
    Asset { path: "/site.js", content_type: "text/javascript; charset=utf-8", body: include_bytes!("../web/site.js"), cache: PAGE_CACHE },
    Asset { path: "/favicon.svg", content_type: "image/svg+xml", body: include_bytes!("../web/favicon.svg"), cache: ASSET_CACHE },
    Asset { path: "/hero.webp", content_type: "image/webp", body: include_bytes!("../web/hero.webp"), cache: ASSET_CACHE },
    Asset { path: "/dusk.webp", content_type: "image/webp", body: include_bytes!("../web/dusk.webp"), cache: ASSET_CACHE },
];

/// Antwort für einen Pfad der Seite oder 404.
pub fn serve(path: &str) -> Response {
    let Some(asset) = ASSETS.iter().find(|a| a.path == path) else {
        return (StatusCode::NOT_FOUND, "nicht gefunden").into_response();
    };
    let mut response = (StatusCode::OK, asset.body).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(asset.content_type));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(asset.cache));
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response
}

pub async fn page(uri: axum::http::Uri) -> Response {
    serve(uri.path())
}

const MESSAGE: &str = include_str!("../web/message.html");

/// Kleine Antwortseite (Bestätigung, Abmeldung): feste Texte in der Vorlage; `form` ist fertiges, vom Server
/// erzeugtes HTML (nur geprüfte Token-Zeichen) oder leer.
pub fn message(status: StatusCode, title: &str, text: &str, form: &str) -> Response {
    let html = MESSAGE.replace("{{TITLE}}", title).replace("{{TEXT}}", text).replace("{{FORM}}", form);
    let mut response = (status, html).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response
}
