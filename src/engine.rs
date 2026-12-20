use crate::config::{Case, Config};
use anyhow::Result;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Capture {
    pub status: u16,
    pub headers: BTreeMap<String, Vec<Vec<u8>>>,
    pub body: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_body_hash: Option<String>,
    pub elapsed_us: u64,
    pub first_byte_us: Option<u64>,
    pub first_event_us: Option<u64>,
}

#[derive(Debug, thiserror::Error)]
pub enum RequestError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("response exceeded {0} bytes")]
    BodyLimit(usize),
    #[error("invalid HTTP method")]
    Method,
    #[error("invalid base64 request body: {0}")]
    RequestBody(#[from] base64::DecodeError),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Baseline {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub case: Case,
    pub response: Capture,
}

pub fn client(config: &Config) -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .timeout(Duration::from_millis(config.timeout_ms))
        .redirect(reqwest::redirect::Policy::none())
        .build()?)
}

pub async fn capture(
    client: &reqwest::Client,
    origin: &str,
    case: &Case,
    limit: usize,
) -> Result<Capture, RequestError> {
    let method = case
        .method
        .parse::<reqwest::Method>()
        .map_err(|_| RequestError::Method)?;
    let mut request = client.request(
        method,
        format!("{}{}", origin.trim_end_matches('/'), case.path),
    );
    for (name, value) in &case.headers {
        request = request.header(name.as_str(), value.as_str());
    }
    if let Some(body) = case.request_body()? {
        request = request.body(body);
    }
    let start = Instant::now();
    let response = request.send().await.map_err(reqwest::Error::without_url)?;
    let status = response.status().as_u16();
    let mut headers = BTreeMap::<String, Vec<Vec<u8>>>::new();
    for (name, value) in response.headers() {
        headers
            .entry(name.to_string())
            .or_default()
            .push(value.as_bytes().to_vec());
    }
    let is_sse = crate::compare::media_type(&headers) == "text/event-stream";
    let mut stream = response.bytes_stream();
    let mut body = Vec::new();
    let mut first_byte_us = None;
    let mut first_event_us = None;
    let mut sse = crate::compare::SseDecoder::default();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(reqwest::Error::without_url)?;
        if !chunk.is_empty() {
            first_byte_us.get_or_insert_with(|| start.elapsed().as_micros() as u64);
        }
        if chunk.len() > limit.saturating_sub(body.len()) {
            return Err(RequestError::BodyLimit(limit));
        }
        if is_sse && first_event_us.is_none() && !sse.feed(&chunk).is_empty() {
            first_event_us = Some(start.elapsed().as_micros() as u64);
        }
        body.extend_from_slice(&chunk);
    }
    let mut capture = Capture {
        status,
        headers,
        body,
        original_body_hash: None,
        first_byte_us,
        first_event_us,
        elapsed_us: start.elapsed().as_micros() as u64,
    };
    crate::redact::response(&mut capture);
    Ok(capture)
}
