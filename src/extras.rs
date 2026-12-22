//! Import client request collections and exercise sequenced or minimized inputs.
use crate::{
    compare::{compare, fingerprint},
    config::{write_json_lines, Case, Config},
    engine::{self, Capture},
    redact,
    storage::Failure,
};
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path};

pub fn import(file: &Path, output: &Path) -> Result<usize> {
    let document: Value = serde_json::from_reader(std::fs::File::open(file)?)?;
    let cases = import_document(&document)?;
    write_json_lines(output, &cases)?;
    Ok(cases.len())
}

pub(crate) fn import_document(document: &Value) -> Result<Vec<Case>> {
    let entries = document
        .pointer("/log/entries")
        .or_else(|| document.get("item"))
        .and_then(Value::as_array)
        .context("Expected a HAR log or Postman collection")?;
    let mut cases = Vec::new();
    import_items(entries, &mut cases)?;
    ensure!(!cases.is_empty(), "No requests in collection");
    Ok(cases)
}

fn import_items(items: &[Value], cases: &mut Vec<Case>) -> Result<()> {
    for item in items {
        if let Some(children) = item["item"].as_array() {
            import_items(children, cases)?;
            continue;
        }
        let req = &item["request"];
        let raw = req["url"]
            .as_str()
            .or_else(|| req["url"]["raw"].as_str())
            .context("Expected a raw request URL")?;
        ensure!(
            !raw.contains("{{"),
            "Resolve Postman URL variables before export"
        );
        let url = url::Url::parse(raw)?;
        ensure!(
            matches!(url.scheme(), "http" | "https"),
            "Expected HTTP(S) URL"
        );
        let mut case = Case {
            id: format!("import-{:06}", cases.len() + 1),
            method: req["method"].as_str().context("Missing method")?.to_owned(),
            path: url[url::Position::BeforePath..url::Position::AfterQuery].into(),
            headers: BTreeMap::new(),
            body: None,
            body_base64: None,
        };
        if let Some(headers) = req["headers"]
            .as_array()
            .or_else(|| req["header"].as_array())
        {
            for h in headers {
                let key = h["key"]
                    .as_str()
                    .or_else(|| h["name"].as_str())
                    .context("Missing header name")?
                    .to_ascii_lowercase();
                if h["disabled"] == true
                    || key.starts_with(':')
                    || redact::sensitive(&key)
                    || matches!(
                        key.as_str(),
                        "host"
                            | "content-length"
                            | "transfer-encoding"
                            | "connection"
                            | "accept-encoding"
                            | "referer"
                    )
                {
                    continue;
                }
                case.headers.insert(
                    key,
                    h["value"].as_str().context("Missing header value")?.into(),
                );
            }
        }
        if !req["body"].is_null() || !req["postData"].is_null() {
            case.body = Some(
                req["body"]["raw"]
                    .as_str()
                    .or_else(|| req["postData"]["text"].as_str())
                    .context("Import supports raw text request bodies only")?
                    .into(),
            );
            if let Some(mime) = req["postData"]["mimeType"].as_str() {
                case.headers
                    .entry("content-type".into())
                    .or_insert_with(|| mime.into());
            }
        }
        case.validate()?;
        cases.push(redact::request(&case));
    }
    Ok(())
}

async fn send(c: &Config, client: &reqwest::Client, origin: &str, case: &Case) -> Result<Capture> {
    case.validate()?;
    Ok(engine::capture(client, origin, case, c.max_body_bytes).await?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    request: Case,
    #[serde(default)]
    extract: BTreeMap<String, String>,
}

fn substitute(step: &Step, values: &BTreeMap<String, String>) -> Result<Case> {
    let mut case = step.request.clone();
    for field in std::iter::once(&mut case.path)
        .chain(case.headers.values_mut())
        .chain(case.body.iter_mut())
    {
        for (name, value) in values.iter() {
            *field = field.replace(&format!("{{{{{name}}}}}"), value);
        }
        ensure!(!field.contains("{{"), "Unresolved variable in {}", case.id);
    }
    case.validate()?;
    Ok(case)
}

pub async fn scenario(c: &Config, file: &Path) -> Result<(bool, Value)> {
    let steps: Vec<Step> = serde_json::from_reader(std::fs::File::open(file)?)?;
    ensure!(!steps.is_empty(), "Empty scenario");
    let client = engine::client(c)?;
    // Check IDs, pointers and forward references before issuing any writes.
    let mut defined = BTreeMap::new();
    let mut ids = std::collections::HashSet::new();
    for step in &steps {
        ensure!(ids.insert(&step.request.id), "Duplicate scenario step ID");
        substitute(step, &defined)?;
        for (name, pointer) in &step.extract {
            ensure!(
                !name.is_empty() && (pointer.is_empty() || pointer.starts_with('/')),
                "Expected a variable name and JSON pointer"
            );
            defined.insert(name.clone(), "sample".into());
        }
    }
    let mut vars = [BTreeMap::new(), BTreeMap::new()];
    let mut results = Vec::new();
    let mut ok = true;
    for step in steps {
        let mut responses = Vec::new();
        for (values, origin) in vars.iter_mut().zip([&c.source, &c.target]) {
            let case = substitute(&step, values)?;
            let response = send(c, &client, origin, &case).await?;
            if !step.extract.is_empty() {
                let json: Value = serde_json::from_slice(&response.body)?;
                for (name, pointer) in &step.extract {
                    let value = json
                        .pointer(pointer)
                        .with_context(|| format!("{} missing {pointer}", case.id))?;
                    ensure!(
                        value.is_string() || value.is_number(),
                        "Extracted ID must be a string or number"
                    );
                    let scalar = value
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| value.to_string());
                    ensure!(
                        !scalar.is_empty()
                            && scalar
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)),
                        "Extracted values must be simple IDs"
                    );
                    values.insert(name.clone(), scalar);
                }
            }
            responses.push(response);
        }
        let differences = compare(&responses[0], &responses[1], c);
        ok &= differences.is_empty();
        results.push(json!({"id":step.request.id,"differences":differences}));
    }
    Ok((ok, Value::Array(results)))
}

async fn reproduces(c: &Config, client: &reqwest::Client, case: &Case, fp: &str) -> Result<bool> {
    let a = send(c, client, &c.source, case).await?;
    let b = send(c, client, &c.target, case).await?;
    let diffs = compare(&a, &b, c);
    Ok(!diffs.is_empty() && fingerprint(case, &diffs) == fp)
}

pub async fn minimize(
    c: &Config,
    failure: Failure,
    limit: usize,
    allow_writes: bool,
) -> Result<Value> {
    let mut case = failure.baseline.case;
    ensure!(
        matches!(case.method.as_str(), "GET" | "HEAD") || allow_writes,
        "Repeated writes require --allow-writes on a disposable fixture"
    );
    ensure!(limit > 0, "max-trials must be positive");
    let client = engine::client(c)?;
    ensure!(
        !serde_json::to_string(&case)?.contains("[redacted:"),
        "Minimize only synthetic inputs without redacted fields"
    );
    ensure!(
        reproduces(c, &client, &case, &failure.fingerprint).await?,
        "Live APIs do not reproduce the saved fingerprint"
    );
    let mut trials = 1;
    while trials < limit {
        let mut candidates = Vec::new();
        if let Some((base, query)) = case.path.split_once('?') {
            let fields: Vec<_> = query.split('&').collect();
            for i in 0..fields.len().min(limit - trials) {
                let mut rest = fields.clone();
                rest.remove(i);
                let path = if rest.is_empty() {
                    base.into()
                } else {
                    format!("{base}?{}", rest.join("&"))
                };
                candidates.push(Case {
                    path,
                    ..case.clone()
                });
            }
        }
        if let Some(body) = case.body.as_ref() {
            if let Ok(Value::Object(obj)) = serde_json::from_str(body) {
                for key in obj.keys().take(limit - trials) {
                    let mut reduced = obj.clone();
                    reduced.remove(key);
                    candidates.push(Case {
                        body: Some(Value::Object(reduced).to_string()),
                        ..case.clone()
                    });
                }
            }
        }
        let mut changed = false;
        for candidate in candidates.into_iter().take(limit - trials) {
            trials += 1;
            if reproduces(c, &client, &candidate, &failure.fingerprint).await? {
                case = candidate;
                changed = true;
                break;
            }
        }
        if !changed {
            break;
        }
    }
    Ok(json!({"request":case,"trials":trials,"fingerprint":failure.fingerprint}))
}
