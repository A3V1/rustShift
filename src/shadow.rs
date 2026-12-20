//! Read-only mirror. Target work cannot delay delivery of the source response.
use crate::{
    compare::compare,
    config::{Case, Config},
    engine::{self, Capture},
    redact,
    replay::forward_header,
};
use anyhow::{ensure, Result};
use axum::{
    body::Body,
    extract::{Request, State},
    http::{Method, StatusCode},
    response::{IntoResponse, Response},
    Router,
};
use futures_util::StreamExt;
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
};
use tokio::sync::Semaphore;

struct Proxy {
    config: Config,
    paths: Vec<String>,
    query: Vec<String>,
    sample: u8,
    index: AtomicUsize,
    client: reqwest::Client,
    capacity: Arc<Semaphore>,
    auth: Option<String>,
}

pub async fn serve(
    config: Config,
    port: u16,
    paths: Vec<String>,
    query: Vec<String>,
    sample: u8,
) -> Result<()> {
    ensure!(
        paths.iter().all(|s| s.starts_with('/')
            && !s.starts_with("//")
            && !s.contains(['?', '#', '\\', '%'])
            && !s.split('/').any(|p| p == "." || p == "..")),
        "Use exact route paths without queries"
    );
    ensure!(
        query.iter().all(|s| !redact::sensitive(s)),
        "Credential query keys cannot be mirrored"
    );
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    let proxy = Arc::new(Proxy {
        client: engine::client(&config)?,
        capacity: Arc::new(Semaphore::new(config.concurrency)),
        config,
        paths,
        query,
        sample,
        index: AtomicUsize::new(0),
        auth: std::env::var("RUSTSHIFT_SHADOW_AUTHORIZATION").ok(),
    });
    eprintln!("Read-only shadow proxy http://{}", listener.local_addr()?);
    axum::serve(listener, Router::new().fallback(handle).with_state(proxy)).await?;
    Ok(())
}

async fn handle(State(p): State<Arc<Proxy>>, req: Request) -> Response {
    if !matches!(*req.method(), Method::GET | Method::HEAD) {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    if req.headers().contains_key("transfer-encoding")
        || req
            .headers()
            .get("content-length")
            .is_some_and(|v| v != "0")
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let path = req.uri().path().to_owned();
    if !p.paths.contains(&path) || path.contains('%') {
        return StatusCode::FORBIDDEN.into_response();
    }
    let target = req.uri().path_and_query().unwrap().as_str().to_owned();
    let method = req.method().clone();
    let mut source = p.client.request(
        method.clone(),
        format!("{}{target}", p.config.source.trim_end_matches('/')),
    );
    for (name, value) in req.headers() {
        if forward_header(req.headers(), name.as_str()) {
            source = source.header(name, value);
        }
    }
    let eligible = url::form_urlencoded::parse(req.uri().query().unwrap_or("").as_bytes())
        .all(|(k, _)| p.query.iter().any(|allowed| allowed == &k));
    let index = p.index.fetch_add(1, Ordering::Relaxed);
    // A stride coprime to 100 spreads each sample over the full 100-request window.
    let mirrored = eligible && (index % 100) * 37 % 100 < usize::from(p.sample);
    let Ok(response) = source.send().await else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    let status = response.status();
    let mut builder = Response::builder().status(status);
    let mut headers = BTreeMap::<String, Vec<Vec<u8>>>::new();
    for (name, value) in response.headers() {
        if forward_header(response.headers(), name.as_str()) {
            builder = builder.header(name, value);
            headers
                .entry(name.to_string())
                .or_default()
                .push(value.as_bytes().to_vec());
        }
    }
    let permit = mirrored
        .then(|| p.capacity.clone().try_acquire_owned().ok())
        .flatten();
    let Some(permit) = permit else {
        if mirrored {
            eprintln!("Shadow sample skipped at concurrency limit");
        }
        return builder
            .body(Body::from_stream(response.bytes_stream()))
            .unwrap();
    };
    let mut case = Case {
        id: index.to_string(),
        method: method.to_string(),
        path: target,
        headers: BTreeMap::new(),
        body: None,
        body_base64: None,
    };
    for key in ["accept", "accept-language", "accept-encoding"] {
        if let Some(value) = req.headers().get(key).and_then(|v| v.to_str().ok()) {
            case.headers.insert(key.into(), value.into());
        }
    }
    if let Some(auth) = &p.auth {
        case.headers.insert("authorization".into(), auth.clone());
    }
    let expected = Capture {
        status: status.as_u16(),
        headers,
        body: Vec::new(),
        original_body_hash: None,
        elapsed_us: 0,
        first_byte_us: None,
        first_event_us: None,
    };
    let (tx, rx) = tokio::sync::oneshot::channel();
    let limit = p.config.max_body_bytes;
    tokio::spawn(async move {
        let _permit = permit;
        let Ok(mut source) = rx.await else {
            return;
        };
        redact::response(&mut source);
        let actual = engine::capture(&p.client, &p.config.target, &case, limit).await;
        let kinds = match actual {
            Ok(a) => compare(&source, &a, &p.config)
                .into_iter()
                .map(|d| d.kind)
                .collect::<Vec<_>>(),
            Err(_) => vec!["transport".to_owned()],
        };
        println!(
            "{}",
            serde_json::json!({"index":index,"path":path,"matched":kinds.is_empty(),"differences":kinds})
        );
    });
    if method == Method::HEAD || matches!(status.as_u16(), 204 | 205 | 304) {
        let _ = tx.send(expected);
        return builder.body(Body::empty()).unwrap();
    }
    let mut sender = Some((tx, expected));
    let mut upstream = response.bytes_stream();
    let stream = futures_util::stream::poll_fn(move |cx| {
        let poll = upstream.poll_next_unpin(cx);
        match &poll {
            std::task::Poll::Ready(Some(Ok(chunk))) if sender.is_some() => {
                let (_, expected) = sender.as_mut().unwrap();
                if chunk.len() > limit.saturating_sub(expected.body.len()) {
                    sender.take();
                    eprintln!("Shadow sample skipped at response size limit");
                } else {
                    expected.body.extend_from_slice(chunk);
                }
            }
            std::task::Poll::Ready(None) => {
                if let Some((tx, expected)) = sender.take() {
                    let _ = tx.send(expected);
                }
            }
            std::task::Poll::Ready(Some(Err(_))) => {
                sender.take();
            }
            _ => {}
        }
        poll
    });
    builder.body(Body::from_stream(stream)).unwrap()
}
