use axum::{
    extract::Query,
    http::{header::CONTENT_TYPE, StatusCode},
    response::{sse::Event, IntoResponse, Response, Sse},
    routing::get,
    Json, Router,
};
use futures_util::stream;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::convert::Infallible;

#[derive(Deserialize)]
struct Input {
    #[serde(default)]
    text: String,
    rounds: Option<String>,
}

fn hash(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}

async fn digest(Query(input): Query<Input>) -> Response {
    let rounds = input.rounds.as_deref().unwrap_or("1");
    let count = rounds
        .parse::<u32>()
        .ok()
        .filter(|count| (1..=100).contains(count));
    let Some(count) = count.filter(|_| {
        input.text.len() <= 256
            && rounds.len() <= 3
            && rounds.bytes().all(|byte| byte.is_ascii_digit())
    }) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "invalid digest input"})),
        )
            .into_response();
    };
    let mut digest = input.text;
    for _ in 0..count {
        digest = hash(&digest);
    }
    if std::env::var_os("RUSTSHIFT_DEMO_BUG").is_some() && count == 2 {
        digest = hash(&digest);
    }
    Json(json!({"sha256": digest})).into_response()
}

async fn events(Query(input): Query<Input>) -> Response {
    let digest = hash(&input.text);
    let events = [("input", input.text), ("digest", digest)].map(|(name, value)| {
        let data = serde_json::to_string(&value).expect("serializing string");
        Ok::<_, Infallible>(Event::default().event(name).data(data))
    });
    let mut response = Sse::new(stream::iter(events)).into_response();
    response.headers_mut().insert(
        CONTENT_TYPE,
        "text/event-stream; charset=utf-8".parse().unwrap(),
    );
    response
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let port = std::env::var("PORT").unwrap_or_else(|_| "3000".into());
    let listener = tokio::net::TcpListener::bind(format!("{host}:{port}")).await?;
    println!(
        "RustShift target API listening on http://{}",
        listener.local_addr()?
    );
    axum::serve(
        listener,
        Router::new()
            .route("/digest", get(digest))
            .route("/events", get(events)),
    )
    .await?;
    Ok(())
}
