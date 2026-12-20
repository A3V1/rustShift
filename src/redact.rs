//! Sanitize common credentials before they reach baselines, reports or UI responses.
use crate::{config::Case, engine::Capture};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub fn sensitive(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().replace('-', "_").as_str(),
        "authorization"
            | "proxy_authorization"
            | "cookie"
            | "set_cookie"
            | "x_api_key"
            | "api_key"
            | "apikey"
            | "password"
            | "passwd"
            | "secret"
            | "client_secret"
            | "access_token"
            | "refresh_token"
            | "token"
            | "x_auth_token"
            | "accesskey"
            | "accesstoken"
            | "refreshtoken"
            | "clientsecret"
            | "private_key"
            | "sessionid"
            | "session_id"
    )
}

pub(crate) fn mask(value: &[u8]) -> String {
    format!("[redacted:{:x}]", Sha256::digest(value))
}

fn scrub(value: &mut Value) -> bool {
    let mut changed = false;
    match value {
        Value::Object(fields) => {
            for (key, field) in fields {
                if sensitive(key) {
                    *field = Value::String(mask(field.to_string().as_bytes()));
                    changed = true;
                } else {
                    changed |= scrub(field);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                changed |= scrub(item);
            }
        }
        _ => {}
    }
    changed
}

pub(crate) fn json(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut value: Value = serde_json::from_slice(bytes).ok()?;
    scrub(&mut value).then(|| value.to_string().into_bytes())
}

pub fn request(case: &Case) -> Case {
    let mut saved = case.clone();
    for (name, value) in &mut saved.headers {
        if sensitive(name) {
            *value = mask(value.as_bytes());
        }
    }
    if let Some((path, query)) = case.path.split_once('?') {
        let fields = query
            .split('&')
            .map(|part| {
                let (name, value) = part.split_once('=').unwrap_or((part, ""));
                if url::form_urlencoded::parse(part.as_bytes())
                    .next()
                    .is_some_and(|p| sensitive(&p.0))
                {
                    format!("{name}={}", mask(value.as_bytes()))
                } else {
                    part.into()
                }
            })
            .collect::<Vec<_>>();
        saved.path = format!("{path}?{}", fields.join("&"));
    }
    if let Some(bytes) = case.request_body().ok().flatten().and_then(|b| json(&b)) {
        saved.body = String::from_utf8(bytes).ok();
        saved.body_base64 = None;
    }
    saved
}

pub fn response(capture: &mut Capture) {
    for (name, values) in &mut capture.headers {
        if sensitive(name) {
            for v in values {
                *v = mask(v).into_bytes();
            }
        }
    }
    if let Some(masked) = json(&capture.body) {
        capture.original_body_hash = Some(format!("{:x}", Sha256::digest(&capture.body)));
        capture.body = masked;
    }
}

#[test]
fn masks_nested_fields_headers_and_query_without_changing_input() {
    let case: Case = serde_json::from_value(serde_json::json!({
        "id":"one","method":"POST","path":"/a?%74oken=private&n=1",
        "headers":{"Authorization":"private"},"body":"[{\"password\":\"private\"}]"
    }))
    .unwrap();
    let saved = serde_json::to_string(&request(&case)).unwrap();
    assert!(!saved.contains("private"));
    assert!(saved.contains("&n=1"));
    assert!(case.path.contains("private"));
}
