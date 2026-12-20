use crate::{config::Config, engine};
use anyhow::{bail, Context, Result};
use axum::{
    body::{to_bytes, Body},
    extract::{Request, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Router,
};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
    SqlitePool,
};
use std::{net::SocketAddr, path::Path, time::Duration};

#[derive(Clone)]
struct Replay {
    db: SqlitePool,
    client: reqwest::Client,
    upstream: Option<String>,
    limit: usize,
    match_headers: Vec<String>,
    label: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct Recorded {
    status: u16,
    headers: Vec<(String, Vec<u8>)>,
    chunks: Vec<Vec<u8>>,
}

pub async fn serve(
    config: &Config,
    listen: SocketAddr,
    cassette: &Path,
    upstream: Option<String>,
    label: Option<String>,
) -> Result<()> {
    if let Some(origin) = &upstream {
        let url = reqwest::Url::parse(origin)?;
        if !matches!(url.scheme(), "http" | "https")
            || url.host().is_none()
            || url.path() != "/"
            || url.query().is_some()
            || url.fragment().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            bail!("upstream must be an HTTP(S) origin without credentials");
        }
    }
    let options = SqliteConnectOptions::new()
        .filename(cassette)
        .create_if_missing(upstream.is_some())
        .busy_timeout(Duration::from_secs(10));
    let db = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS cassette (key TEXT PRIMARY KEY, response TEXT NOT NULL)",
    )
    .execute(&db)
    .await?;
    if let Some(label) = &label {
        sqlx::query("CREATE TABLE IF NOT EXISTS sessions (label TEXT PRIMARY KEY)")
            .execute(&db)
            .await?;
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS audit (
            label TEXT NOT NULL, key TEXT NOT NULL, count INTEGER NOT NULL, PRIMARY KEY(label, key)
        )",
        )
        .execute(&db)
        .await?;
        sqlx::query("INSERT OR IGNORE INTO sessions(label) VALUES (?)")
            .bind(label)
            .execute(&db)
            .await?;
    }
    let state = Replay {
        db,
        client: engine::client(config)?,
        upstream,
        limit: config.max_body_bytes,
        match_headers: config.headers.clone(),
        label,
    };
    let listener = tokio::net::TcpListener::bind(listen).await?;
    eprintln!("Replay listener on {}", listener.local_addr()?);
    axum::serve(listener, Router::new().fallback(handle).with_state(state)).await?;
    Ok(())
}

async fn handle(State(state): State<Replay>, request: Request) -> Response {
    match dispatch(state, request).await {
        Ok(response) => response,
        Err(error) => {
            eprintln!("Replay request failed: {error:#}");
            (
                StatusCode::BAD_GATEWAY,
                "upstream recording or replay failed",
            )
                .into_response()
        }
    }
}

async fn dispatch(state: Replay, request: Request) -> Result<Response> {
    let (parts, body) = request.into_parts();
    let path = parts
        .uri
        .path_and_query()
        .context("missing request path")?
        .as_str();
    if !path.starts_with('/') || path.starts_with("//") || path.contains('\\') {
        return Ok((StatusCode::BAD_REQUEST, "expected an origin-relative path").into_response());
    }
    let body = match to_bytes(body, state.limit).await {
        Ok(body) => body,
        Err(_) => {
            return Ok(
                (StatusCode::PAYLOAD_TOO_LARGE, "could not read request body").into_response(),
            )
        }
    };
    let selected: Vec<_> = state
        .match_headers
        .iter()
        .map(|name| {
            (
                name,
                parts
                    .headers
                    .get_all(name.as_str())
                    .iter()
                    .map(|value| value.as_bytes())
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let key = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&(
            parts.method.as_str(),
            path,
            selected,
            body.as_ref()
        ))?)
    );
    if let Some(label) = &state.label {
        sqlx::query(
            "INSERT INTO audit(label, key, count) VALUES (?, ?, 1)
            ON CONFLICT(label, key) DO UPDATE SET count = count + 1",
        )
        .bind(label)
        .bind(&key)
        .execute(&state.db)
        .await?;
    }
    let saved: Option<String> = sqlx::query_scalar("SELECT response FROM cassette WHERE key = ?")
        .bind(&key)
        .fetch_optional(&state.db)
        .await?;
    if let Some(saved) = saved {
        let recorded: Recorded = serde_json::from_str(&saved)?;
        let chunks = recorded.chunks.into_iter().map(Ok::<_, std::io::Error>);
        return response(
            recorded.status,
            recorded.headers,
            Body::from_stream(futures_util::stream::iter(chunks)),
        );
    }
    let Some(origin) = &state.upstream else {
        return Ok((StatusCode::BAD_GATEWAY, format!("cassette miss: {key}")).into_response());
    };
    let is_head = parts.method == axum::http::Method::HEAD;
    let mut request = state.client.request(
        parts.method,
        format!("{}{path}", origin.trim_end_matches('/')),
    );
    for (name, value) in &parts.headers {
        if forward_header(&parts.headers, name.as_str()) {
            request = request.header(name, value);
        }
    }
    let upstream = request.body(body).send().await?;
    let status = upstream.status().as_u16();
    let headers: Vec<_> = upstream
        .headers()
        .iter()
        .filter(|(name, _)| forward_header(upstream.headers(), name.as_str()))
        .map(|(name, value)| (name.to_string(), value.as_bytes().to_vec()))
        .collect();
    let recorded = Recorded {
        status,
        headers: headers.clone(),
        chunks: Vec::new(),
    };
    if is_head || matches!(status, 204 | 205 | 304) {
        save(&state.db, &key, &recorded).await?;
        return response(status, headers, Body::empty());
    }
    let mut upstream = upstream.bytes_stream();
    let size = 0usize;
    let bytes = futures_util::stream::poll_fn(move |cx| upstream.poll_next_unpin(cx));
    let stream = futures_util::stream::try_unfold(
        (bytes, recorded, size, state, key),
        |(mut bytes, mut recorded, mut size, state, key)| async move {
            if let Some(chunk) = bytes.next().await {
                let chunk = chunk?;
                if chunk.len() > state.limit.saturating_sub(size) {
                    bail!("upstream response exceeded {} bytes", state.limit);
                }
                size += chunk.len();
                recorded.chunks.push(chunk.to_vec());
                Ok(Some((chunk, (bytes, recorded, size, state, key))))
            } else {
                save(&state.db, &key, &recorded).await?;
                Ok(None)
            }
        },
    );
    response(
        status,
        headers,
        Body::from_stream(stream.map(|chunk: Result<_>| {
            chunk.map_err(|error| std::io::Error::other(error.to_string()))
        })),
    )
}

async fn save(db: &SqlitePool, key: &str, recorded: &Recorded) -> Result<()> {
    let mut headers = recorded.headers.clone();
    for (name, value) in &mut headers {
        if crate::redact::sensitive(name) {
            *value = crate::redact::mask(value).into_bytes();
        }
    }
    // Keep original chunk boundaries for unchanged recordings.
    let replacement = crate::redact::json(&recorded.chunks.concat()).map(|json| vec![json]);
    let chunks = replacement.as_deref().unwrap_or(&recorded.chunks);
    #[derive(Serialize)]
    struct Saved<'a> {
        status: u16,
        headers: Vec<(String, Vec<u8>)>,
        chunks: &'a [Vec<u8>],
    }
    let saved = Saved {
        status: recorded.status,
        headers,
        chunks,
    };
    sqlx::query("INSERT INTO cassette(key, response) VALUES (?, ?) ON CONFLICT(key) DO NOTHING")
        .bind(key)
        .bind(serde_json::to_string(&saved)?)
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) fn forward_header(headers: &HeaderMap, name: &str) -> bool {
    !matches!(
        name,
        "host"
            | "content-length"
            | "connection"
            | "keep-alive"
            | "transfer-encoding"
            | "te"
            | "trailer"
            | "upgrade"
            | "proxy-connection"
            | "proxy-authenticate"
            | "proxy-authorization"
    ) && !headers
        .get_all(header::CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|token| token.trim().eq_ignore_ascii_case(name))
}

fn response(status: u16, headers: Vec<(String, Vec<u8>)>, body: Body) -> Result<Response> {
    let mut builder = Response::builder().status(status);
    for (name, value) in headers {
        builder = builder.header(name, value);
    }
    Ok(builder.body(body)?)
}

#[derive(Serialize)]
pub struct RequestCountDifference {
    key: String,
    source_count: i64,
    target_count: i64,
}

pub async fn diff(path: &Path, source: &str, target: &str) -> Result<Vec<RequestCountDifference>> {
    use sqlx::Connection;
    let options = SqliteConnectOptions::new().filename(path).read_only(true);
    let mut db = sqlx::SqliteConnection::connect_with(&options).await?;
    let mut tx = db.begin().await?;
    let labels: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE label IN (?, ?)")
        .bind(source)
        .bind(target)
        .fetch_one(&mut *tx)
        .await?;
    if labels != 2 {
        bail!("source and target must be distinct labels registered by replay");
    }
    let rows: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT key, sum(CASE WHEN label = ? THEN count ELSE 0 END) AS source_count,
                     sum(CASE WHEN label = ? THEN count ELSE 0 END) AS target_count
         FROM audit WHERE label IN (?, ?) GROUP BY key HAVING source_count != target_count ORDER BY key",
    ).bind(source).bind(target).bind(source).bind(target).fetch_all(&mut *tx).await?;
    tx.commit().await?;
    Ok(rows
        .into_iter()
        .map(|(key, source_count, target_count)| RequestCountDifference {
            key,
            source_count,
            target_count,
        })
        .collect())
}
