use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    io::{BufRead, Write},
    path::{Path, PathBuf},
};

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

impl Config {
    pub fn write(&self, path: &Path, mut writer: impl Write) -> Result<()> {
        if is_yaml(path) {
            serde_saphyr::to_io_writer(&mut writer, self)?;
        } else {
            serde_json::to_writer_pretty(&mut writer, self)?;
            writer.write_all(b"\n")?;
        }
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self> {
        let file =
            std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
        let mut config: Self = if is_yaml(path) {
            serde_saphyr::from_reader(file)
                .with_context(|| format!("parsing {}", path.display()))?
        } else {
            serde_json::from_reader(file).with_context(|| format!("parsing {}", path.display()))?
        };
        let dir = path.parent().unwrap_or(Path::new("."));
        config.corpus = dir.join(&config.corpus);
        config.baseline = dir.join(&config.baseline);
        config.database = dir.join(&config.database);
        if config.concurrency == 0 || config.timeout_ms == 0 || config.max_body_bytes == 0 {
            bail!("concurrency, timeout_ms and max_body_bytes must be positive");
        }
        for origin in [&config.source, &config.target] {
            validate_origin(origin)?;
        }
        for header in &mut config.headers {
            *header = reqwest::header::HeaderName::from_bytes(header.as_bytes())?.to_string();
        }
        if let Some(header) = &mut config.checkpoint_header {
            *header = reqwest::header::HeaderName::from_bytes(header.as_bytes())?.to_string();
        }
        for pointer in &config.ignore_json_pointers {
            if !pointer.starts_with('/') {
                bail!("ignored JSON pointers must start with /");
            }
        }
        for (pointer, tolerance) in &config.json_number_tolerances {
            if !pointer.is_empty() && !pointer.starts_with('/') {
                bail!("numeric tolerance pointers must be empty or start with /");
            }
            if !tolerance.is_finite() || *tolerance < 0.0 {
                bail!("numeric tolerance for {pointer:?} must be finite and nonnegative");
            }
        }
        if config.json_comparison == JsonComparison::Exact
            && (!config.ignore_json_pointers.is_empty()
                || !config.json_number_tolerances.is_empty())
        {
            bail!("JSON pointer rules require structural JSON comparison");
        }
        Ok(config)
    }
}

pub(crate) fn validate_origin(origin: &str) -> Result<()> {
    let url = reqwest::Url::parse(origin)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        bail!("service URLs must be HTTP(S) origins without credentials");
    }
    Ok(())
}

fn is_yaml(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("yaml") || extension.eq_ignore_ascii_case("yml")
        })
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

impl Case {
    pub fn validate(&self) -> Result<()> {
        if self.id.is_empty()
            || !self.path.starts_with('/')
            || self.path.starts_with("//")
            || self.path.contains(['#', '\\'])
            || self.path.chars().any(char::is_whitespace)
        {
            bail!("invalid id or origin-relative path in case {}", self.id);
        }
        self.method.parse::<reqwest::Method>()?;
        if let Some(encoded) = &self.body_base64 {
            if self.body.is_some() {
                bail!("case {} supplies both body and body_base64", self.id);
            }
            STANDARD
                .decode(encoded)
                .with_context(|| format!("invalid base64 in case {}", self.id))?;
        }
        for (name, value) in &self.headers {
            reqwest::header::HeaderName::from_bytes(name.as_bytes())?;
            reqwest::header::HeaderValue::from_str(value)?;
            if name.eq_ignore_ascii_case("host") || name.eq_ignore_ascii_case("content-length") {
                bail!("case {} supplies a transport-managed header", self.id);
            }
        }
        Ok(())
    }

    pub fn request_body(&self) -> Result<Option<Vec<u8>>, base64::DecodeError> {
        match &self.body_base64 {
            Some(encoded) => Ok(Some(STANDARD.decode(encoded)?)),
            None => Ok(self.body.as_ref().map(|body| body.as_bytes().to_vec())),
        }
    }
}

pub fn json_lines<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Vec<T>> {
    let file = std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    read_json_lines(std::io::BufReader::new(file), &path.display().to_string())
}

fn read_json_lines<T: serde::de::DeserializeOwned>(
    reader: impl BufRead,
    name: &str,
) -> Result<Vec<T>> {
    reader
        .lines()
        .enumerate()
        .filter_map(|(i, line)| match line {
            Ok(line) if line.trim().is_empty() => None,
            line => Some(
                (|| -> Result<T> { Ok(serde_json::from_str(&line?)?) })()
                    .with_context(|| format!("{name} line {}", i + 1)),
            ),
        })
        .collect()
}

pub fn write_json_lines<T: Serialize>(path: &Path, rows: &[T]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    {
        let mut writer = std::io::BufWriter::new(temp.as_file_mut());
        for row in rows {
            serde_json::to_writer(&mut writer, row)?;
            writer.write_all(b"\n")?;
        }
        writer.flush()?;
    }
    temp.as_file().sync_all()?;
    temp.persist(path)
        .with_context(|| format!("replacing {}", path.display()))?;
    Ok(())
}

pub fn corpus(path: &Path) -> Result<Vec<Case>> {
    validate_corpus(json_lines(path)?)
}

pub(crate) fn parse_corpus(data: &str) -> Result<Vec<Case>> {
    validate_corpus(read_json_lines(data.as_bytes(), "uploaded corpus")?)
}

fn validate_corpus(cases: Vec<Case>) -> Result<Vec<Case>> {
    if cases.is_empty() {
        bail!("corpus is empty");
    }
    let mut ids = HashSet::new();
    for case in &cases {
        case.validate()?;
        if !ids.insert(&case.id) {
            bail!("duplicate case id {}", case.id);
        }
    }
    Ok(cases)
}
