//! reliquary-devbridge <data dir> <home dir> <ui dir> <port>
//!
//! The same engine and the same window as the app, in a browser. Listens on
//! this machine only.

use axum::extract::{Path as P, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use reliquary_client::discover::Places;
use reliquary_client::engine::Tuning;
use reliquary_client::hub::Hub;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [data, home, ui, port] = &a[..] else { anyhow::bail!("usage: reliquary-devbridge <data> <home> <ui> <port>") };
    let tune = Tuning { settle: 1, checkin: 1, offline_quiet: 0, notice_gap: 0, retry: Duration::from_millis(400), mind_power: false, earn: 2, earn_gap: 0, nudge: 0, ..Default::default() };
    // for app/sim, whose clock jumps by days: as patient as the released app, but quick to notice the time
    let tune = if std::env::var_os("RELIQUARY_SIM").is_some() { Tuning { settle: 60, retry: Duration::from_millis(400), mind_power: false, ..Default::default() } } else { tune };
    let e = Arc::new(Hub::start(&PathBuf::from(data), Places::under(&PathBuf::from(home)), tune)?);
    let ui = Arc::new(PathBuf::from(ui));
    let app = axum::Router::new()
        .route("/call", post(|State(e): State<Arc<Hub>>, body: String| async move {
            let v: Value = serde_json::from_str(&body).unwrap_or_default();
            let r = tokio::task::spawn_blocking(move || e.call(v["what"].as_str().unwrap_or(""), v["args"].clone())).await.unwrap();
            match r {
                Ok(v) => (StatusCode::OK, axum::Json(v)),
                Err(s) => (StatusCode::BAD_REQUEST, axum::Json(json!(s))),
            }
        }))
        // what the shell would show beside the clock
        .route("/notice", get(|State(e): State<Arc<Hub>>, u: axum::http::Uri| async move {
            let front = u.query() == Some("front=true");
            let n = tokio::task::spawn_blocking(move || e.take_notice(front)).await.unwrap();
            axum::Json(n.map(|n| json!({"who": n.who, "about": n.about, "text": n.text})))
        }))
        .route("/thumb/{kind}/{id}/{side}", get(|State(e): State<Arc<Hub>>, P((k, id, side)): P<(String, i64, u32)>| async move {
            match tokio::task::spawn_blocking(move || e.thumb(&k, id, side)).await.unwrap() {
                Some(v) => ([(header::CONTENT_TYPE, "image/jpeg")], v).into_response(),
                None => StatusCode::NOT_FOUND.into_response(),
            }
        }))
        .fallback(get(move |u: axum::http::Uri| {
            let ui = ui.clone();
            async move { file(&ui, u.path()) }
        }))
        .with_state(e);
    let l = tokio::net::TcpListener::bind(("127.0.0.1", port.parse()?)).await?;
    axum::serve(l, app).await?;
    Ok(())
}

fn file(ui: &std::path::Path, path: &str) -> Response {
    let rel = if path == "/" { "index.html" } else { path.trim_start_matches('/') };
    if rel.split('/').any(|c| c == "..") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let kind = match rel.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    };
    match std::fs::read(ui.join(rel)) {
        Ok(b) => ([(header::CONTENT_TYPE, kind)], b).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}
