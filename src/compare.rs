use crate::{
    config::{Case, Config, JsonComparison},
    engine::Capture,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Difference {
    pub kind: String,
    pub location: String,
    pub expected: String,
    pub actual: String,
}

impl Difference {
    pub fn new(
        kind: &str,
        location: impl Into<String>,
        expected: impl ToString,
        actual: impl ToString,
    ) -> Self {
        Self {
            kind: kind.into(),
            location: location.into(),
            expected: expected.to_string(),
            actual: actual.to_string(),
        }
    }
}

pub fn fingerprint(case: &Case, differences: &[Difference]) -> String {
    let shape: Vec<_> = differences
        .iter()
        .map(|diff| {
            let status = (diff.kind == "status").then_some((&diff.expected, &diff.actual));
            (&diff.kind, &diff.location, status)
        })
        .collect();
    let encoded = serde_json::to_vec(&(&case.method, case.path.split('?').next(), shape))
        .expect("fingerprint inputs are serializable");
    format!("FP-{:x}", Sha256::digest(encoded))
}

pub fn media_type(headers: &BTreeMap<String, Vec<Vec<u8>>>) -> String {
    headers
        .get("content-type")
        .and_then(|values| values.first())
        .and_then(|value| std::str::from_utf8(value).ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

trait Comparator {
    fn compare(
        &self,
        expected: &Capture,
        actual: &Capture,
        config: &Config,
        out: &mut Vec<Difference>,
    );
}

struct Metadata;
struct Body;

impl Comparator for Metadata {
    fn compare(
        &self,
        expected: &Capture,
        actual: &Capture,
        config: &Config,
        out: &mut Vec<Difference>,
    ) {
        if expected.status != actual.status {
            out.push(Difference::new(
                "status",
                "",
                expected.status,
                actual.status,
            ));
        }
        for name in &config.headers {
            let values = |capture: &Capture| {
                capture.headers.get(name).map(|values| {
                    values
                        .iter()
                        .map(|v| String::from_utf8_lossy(v).into_owned())
                        .collect::<Vec<_>>()
                })
            };
            if expected.headers.get(name) != actual.headers.get(name) {
                out.push(Difference::new(
                    "header",
                    name.clone(),
                    format!("{:?}", values(expected)),
                    format!("{:?}", values(actual)),
                ));
            }
        }
    }
}

impl Comparator for Body {
    fn compare(
        &self,
        expected: &Capture,
        actual: &Capture,
        config: &Config,
        out: &mut Vec<Difference>,
    ) {
        let media = media_type(&expected.headers);
        if config.json_comparison == JsonComparison::Structural
            && (media == "application/json" || media.ends_with("+json"))
        {
            let a = serde_json::from_slice::<Value>(&expected.body);
            let b = serde_json::from_slice::<Value>(&actual.body);
            if let (Ok(a), Ok(b)) = (a, b) {
                json_diff(Some(&a), Some(&b), "", config, out);
                return;
            }
        } else if media == "text/event-stream" {
            let a = SseDecoder::default().feed(&expected.body);
            let b = SseDecoder::default().feed(&actual.body);
            if let Some(index) = a
                .iter()
                .zip(&b)
                .position(|(left, right)| left != right)
                .or_else(|| (a.len() != b.len()).then_some(a.len().min(b.len())))
            {
                out.push(Difference::new(
                    "sse",
                    format!("/{index}"),
                    format!("{:?}", a.get(index)),
                    format!("{:?}", b.get(index)),
                ));
            }
            return;
        }
        // A scrubbed JSON preview can hide whitespace and ordering changes.
        if expected.original_body_hash.is_some() || actual.original_body_hash.is_some() {
            let digest = |c: &Capture| {
                c.original_body_hash
                    .clone()
                    .unwrap_or_else(|| format!("{:x}", Sha256::digest(&c.body)))
            };
            if digest(expected) != digest(actual) {
                out.push(Difference::new(
                    "body",
                    "",
                    digest(expected),
                    digest(actual),
                ));
            }
            return;
        }
        if expected.body != actual.body {
            let preview = |body: &[u8]| {
                format!(
                    "{} bytes, preview {:?}",
                    body.len(),
                    String::from_utf8_lossy(&body[..body.len().min(256)])
                )
            };
            out.push(Difference::new(
                "body",
                "",
                preview(&expected.body),
                preview(&actual.body),
            ));
        }
    }
}

pub fn compare(expected: &Capture, actual: &Capture, config: &Config) -> Vec<Difference> {
    let mut differences = Vec::new();
    if let Some(name) = &config.checkpoint_header {
        compare_checkpoints(expected, actual, name, &mut differences);
    }
    for comparator in [&Metadata as &dyn Comparator, &Body] {
        comparator.compare(expected, actual, config, &mut differences);
    }
    differences
}

fn compare_checkpoints(
    expected: &Capture,
    actual: &Capture,
    name: &str,
    out: &mut Vec<Difference>,
) {
    fn read(capture: &Capture, name: &str) -> Option<Vec<(String, Value)>> {
        let headers = capture.headers.get(name)?;
        let [value] = headers.as_slice() else {
            return None;
        };
        serde_json::from_slice(value).ok()
    }
    let (Some(a), Some(b)) = (read(expected, name), read(actual, name)) else {
        out.push(Difference::new(
            "checkpoint",
            name,
            "valid traces on both responses",
            "missing or malformed trace",
        ));
        return;
    };
    if let Some(index) = a
        .iter()
        .zip(&b)
        .position(|(left, right)| left != right)
        .or_else(|| (a.len() != b.len()).then_some(a.len().min(b.len())))
    {
        let label = a
            .get(index)
            .or_else(|| b.get(index))
            .map(|entry| entry.0.as_str())
            .unwrap_or("");
        out.push(Difference::new(
            "checkpoint",
            format!("/{index}/{label}"),
            format!("{:?}", a.get(index)),
            format!("{:?}", b.get(index)),
        ));
    }
}

fn json_diff(
    a: Option<&Value>,
    b: Option<&Value>,
    path: &str,
    config: &Config,
    out: &mut Vec<Difference>,
) {
    if a == b
        || config
            .ignore_json_pointers
            .iter()
            .any(|pointer| pointer == path)
        || out.len() >= 64
    {
        return;
    }
    match (a, b) {
        (Some(Value::Object(a)), Some(Value::Object(b))) => {
            let keys: std::collections::BTreeSet<_> = a.keys().chain(b.keys()).collect();
            for key in keys {
                let key_path = key.replace('~', "~0").replace('/', "~1");
                json_diff(
                    a.get(key),
                    b.get(key),
                    &format!("{path}/{key_path}"),
                    config,
                    out,
                );
            }
        }
        (Some(Value::Array(a)), Some(Value::Array(b))) => {
            for index in 0..a.len().max(b.len()) {
                json_diff(
                    a.get(index),
                    b.get(index),
                    &format!("{path}/{index}"),
                    config,
                    out,
                );
            }
        }
        (Some(Value::Number(a)), Some(Value::Number(b)))
            if config
                .json_number_tolerances
                .get(path)
                .is_some_and(|&tolerance| numbers_match(a, b, tolerance)) => {}
        _ => {
            let show =
                |value: Option<&Value>| value.map_or_else(|| "<missing>".into(), Value::to_string);
            out.push(Difference::new("json", path, show(a), show(b)));
        }
    }
}

fn numbers_match(a: &serde_json::Number, b: &serde_json::Number, tolerance: f64) -> bool {
    // Subtract the round-trippable decimal representations. A binary float
    // subtraction can put 1.01 - 1.00 just outside an inclusive 0.01 limit.
    let decimal = |value: String| value.parse::<bigdecimal::BigDecimal>();
    match (
        decimal(a.to_string()),
        decimal(b.to_string()),
        decimal(tolerance.to_string()),
    ) {
        (Ok(a), Ok(b), Ok(limit)) => (a - b).abs() <= limit,
        _ => false,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Event {
    name: String,
    id: String,
    data: String,
    retry: Option<u64>,
}

#[derive(Default)]
pub struct SseDecoder {
    line: Vec<u8>,
    ignore_lf: bool,
    started: bool,
    name: String,
    id: String,
    data: Vec<String>,
    retry: Option<u64>,
}

impl SseDecoder {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Event> {
        let mut events = Vec::new();
        for &byte in bytes {
            if self.ignore_lf {
                self.ignore_lf = false;
                if byte == b'\n' {
                    continue;
                }
            }
            if matches!(byte, b'\r' | b'\n') {
                self.ignore_lf = byte == b'\r';
                self.finish_line(&mut events);
            } else {
                self.line.push(byte);
            }
        }
        events
    }

    fn finish_line(&mut self, events: &mut Vec<Event>) {
        let mut line = self.line.as_slice();
        if !self.started {
            self.started = true;
            line = line.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(line);
        }
        let line = String::from_utf8_lossy(line);
        if line.is_empty() {
            if !self.data.is_empty() {
                events.push(Event {
                    name: if self.name.is_empty() {
                        "message".into()
                    } else {
                        self.name.clone()
                    },
                    id: self.id.clone(),
                    data: self.data.join("\n"),
                    retry: self.retry,
                });
            }
            self.name.clear();
            self.data.clear();
        } else {
            let (field, value) = line
                .split_once(':')
                .map_or((line.as_ref(), ""), |(field, value)| {
                    (field, value.strip_prefix(' ').unwrap_or(value))
                });
            match field {
                "event" => self.name = value.into(),
                "data" => self.data.push(value.into()),
                "id" if !value.contains('\0') => self.id = value.into(),
                "retry" if value.bytes().all(|b| b.is_ascii_digit()) => {
                    if let Ok(retry) = value.parse() {
                        self.retry = Some(retry);
                    }
                }
                _ => {}
            }
        }
        self.line.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_decoder_survives_split_fields_and_crlf() {
        let mut decoder = SseDecoder::default();
        assert!(decoder.feed(b": keepalive\r\nid: 4\r\nda").is_empty());
        let events = decoder.feed(b"ta: one\r\ndata: two\r\n\r");
        assert_eq!(
            events,
            vec![Event {
                name: "message".into(),
                id: "4".into(),
                data: "one\ntwo".into(),
                retry: None
            }]
        );
        assert!(decoder.feed(b"\ndata: partial").is_empty());
    }

    #[test]
    fn json_comparison_respects_escaped_pointers() {
        let a = serde_json::json!({"a/b": {"~": 1}, "extra": null});
        let b = serde_json::json!({"a/b": {"~": 2}});
        let config = Config {
            ignore_json_pointers: vec!["/a~1b/~0".into()],
            ..Config::default()
        };
        let mut diffs = Vec::new();
        json_diff(Some(&a), Some(&b), "", &config, &mut diffs);
        assert_eq!(
            diffs,
            vec![Difference::new("json", "/extra", "null", "<missing>")]
        );
    }

    #[test]
    fn numeric_tolerance_uses_exact_paths_and_preserves_large_integer_differences() {
        let expected = serde_json::json!({
            "price": 12.0, "other": 12.0, "count": 9007199254740993u64, "size": 9007199254740993u64
        });
        let actual = serde_json::json!({
            "price": 12.125, "other": 12.125, "count": 9007199254740992u64, "size": 9007199254740992.0
        });
        let config = Config {
            json_number_tolerances: BTreeMap::from([
                ("/price".into(), 0.125),
                ("/count".into(), 0.5),
                ("/size".into(), 0.5),
            ]),
            ..Config::default()
        };
        let mut diffs = Vec::new();
        json_diff(Some(&expected), Some(&actual), "", &config, &mut diffs);
        let paths: Vec<_> = diffs.iter().map(|diff| diff.location.as_str()).collect();
        assert_eq!(paths, ["/count", "/other", "/size"]);
    }

    #[test]
    fn decimal_tolerances_are_inclusive_without_widening_the_limit() {
        let matches = |left, right, tolerance| {
            numbers_match(
                &serde_json::Number::from_f64(left).unwrap(),
                &serde_json::Number::from_f64(right).unwrap(),
                tolerance,
            )
        };
        assert!(matches(1.0, 1.01, 0.01));
        assert!(matches(-1.01, -1.0, 0.01));
        assert!(matches(1e-20, 2e-20, 1e-20));
        assert!(!matches(1.0, 1.0100000000000002, 0.01));
        assert!(!matches(0.0, f64::MIN_POSITIVE, 0.0));
        assert!(numbers_match(
            &1.into(),
            &serde_json::Number::from_f64(1.01).unwrap(),
            0.01
        ));
    }

    #[test]
    fn exact_json_comparison_detects_serialization_differences() {
        let expected = Capture {
            status: 200,
            headers: BTreeMap::from([("content-type".into(), vec![b"application/json".to_vec()])]),
            body: br#"{"value":1}"#.to_vec(),
            original_body_hash: None,
            elapsed_us: 0,
            first_byte_us: None,
            first_event_us: None,
        };
        let actual = Capture {
            body: br#"{"value": 1}"#.to_vec(),
            ..expected.clone()
        };
        let config = Config::default();
        assert!(compare(&expected, &actual, &config).is_empty());
        let config = Config {
            json_comparison: JsonComparison::Exact,
            ..config
        };
        assert_eq!(compare(&expected, &actual, &config)[0].kind, "body");
    }

    #[test]
    fn masking_preserves_exact_comparison() {
        let mut a = Capture {
            status: 200,
            headers: BTreeMap::from([("content-type".into(), vec![b"application/json".to_vec()])]),
            body: br#"{"token":"example"}"#.to_vec(),
            original_body_hash: None,
            elapsed_us: 0,
            first_byte_us: None,
            first_event_us: None,
        };
        let mut b = Capture {
            body: br#"{"token": "example"}"#.to_vec(),
            ..a.clone()
        };
        crate::redact::response(&mut a);
        crate::redact::response(&mut b);
        assert_eq!(a.body, b.body);
        assert!(compare(&a, &b, &Config::default()).is_empty());
        let c = Config {
            json_comparison: JsonComparison::Exact,
            ..Config::default()
        };
        assert_eq!(compare(&a, &b, &c)[0].kind, "body");
    }

    #[test]
    fn checkpoints_report_the_first_difference_even_if_the_response_matches() {
        let trace = |value: &[u8]| Capture {
            status: 200,
            headers: BTreeMap::from([("x-checkpoints".into(), vec![value.to_vec()])]),
            body: b"same".to_vec(),
            original_body_hash: None,
            elapsed_us: 0,
            first_byte_us: None,
            first_event_us: None,
        };
        let expected = trace(br#"[["decode",true],["price",12],["total",120]]"#);
        let actual = trace(br#"[["decode",true],["price",14],["total",140]]"#);
        let config = Config {
            checkpoint_header: Some("x-checkpoints".into()),
            ..Config::default()
        };
        let differences = compare(&expected, &actual, &config);
        assert_eq!(differences.len(), 1);
        assert_eq!(differences[0].location, "/1/price");
    }
}
