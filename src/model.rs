//! Data shared by the native runner and the browser comparison engine.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JsonComparison {
    #[default]
    Structural,
    Exact,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub config_version: u16,
    pub source: String,
    pub target: String,
    pub corpus: PathBuf,
    pub baseline: PathBuf,
    pub database: PathBuf,
    pub concurrency: usize,
    pub timeout_ms: u64,
    pub max_body_bytes: usize,
    pub headers: Vec<String>,
    pub json_comparison: JsonComparison,
    pub ignore_json_pointers: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub json_number_tolerances: BTreeMap<String, f64>,
    pub checkpoint_header: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            config_version: 1,
            source: "http://127.0.0.1:8000".into(),
            target: "http://127.0.0.1:3000".into(),
            corpus: "corpus.jsonl".into(),
            baseline: "baseline.jsonl".into(),
            database: "rustshift.sqlite".into(),
            concurrency: 8,
            timeout_ms: 10_000,
            max_body_bytes: 1_048_576,
            headers: vec!["content-type".into()],
            json_comparison: JsonComparison::Structural,
            ignore_json_pointers: Vec::new(),
            json_number_tolerances: BTreeMap::new(),
            checkpoint_header: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    pub method: String,
    pub path: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_base64: Option<String>,
}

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
