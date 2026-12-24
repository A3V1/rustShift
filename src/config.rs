use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use std::{
    collections::HashSet,
    io::{BufRead, Write},
    path::Path,
};

pub use crate::model::{Case, Config, JsonComparison};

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
        if config.config_version != 1 {
            bail!(
                "unsupported config_version {} (expected 1)",
                config.config_version
            );
        }
        let dir = path.parent().unwrap_or(Path::new("."));
        config.corpus = dir.join(&config.corpus);
        config.baseline = dir.join(&config.baseline);
        config.database = dir.join(&config.database);
        let mut artifacts = HashSet::new();
        for artifact in [path, &config.corpus, &config.baseline, &config.database] {
            if !artifacts.insert(
                artifact
                    .canonicalize()
                    .unwrap_or_else(|_| artifact.to_path_buf()),
            ) {
                bail!("configuration, corpus, baseline and database must use different paths");
            }
        }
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

impl Case {
    pub fn validate(&self) -> Result<()> {
        if self.id.is_empty()
            || self.id.chars().any(char::is_control)
            || !self.path.starts_with('/')
            || self.path.starts_with("//")
            || self.path.contains(['#', '\\'])
            || self
                .path
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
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
    read_json_lines(std::io::BufReader::new(file), path.display().to_string()).collect()
}

pub(crate) fn read_json_lines<T: serde::de::DeserializeOwned>(
    reader: impl BufRead,
    name: String,
) -> impl Iterator<Item = Result<T>> {
    reader
        .lines()
        .enumerate()
        .filter_map(move |(i, line)| match line {
            Ok(line) if line.trim().is_empty() => None,
            line => Some(
                (|| -> Result<T> { Ok(serde_json::from_str(&line?)?) })()
                    .with_context(|| format!("{name} line {}", i + 1)),
            ),
        })
}

pub fn write_json_lines<T: Serialize>(path: &Path, rows: &[T]) -> Result<()> {
    let mut writer = AtomicLines::new(path)?;
    for row in rows {
        writer.push(row)?;
    }
    writer.commit(path)
}

pub(crate) struct AtomicLines(std::io::BufWriter<tempfile::NamedTempFile>);

impl AtomicLines {
    pub fn new(path: &Path) -> Result<Self> {
        let parent = path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        Ok(Self(std::io::BufWriter::new(
            tempfile::NamedTempFile::new_in(parent)?,
        )))
    }

    pub fn push(&mut self, row: &impl Serialize) -> Result<()> {
        serde_json::to_writer(&mut self.0, row)?;
        self.0.write_all(b"\n")?;
        Ok(())
    }

    pub fn commit(self, path: &Path) -> Result<()> {
        let temp = self.0.into_inner()?;
        temp.as_file().sync_all()?;
        temp.persist(path)
            .with_context(|| format!("replacing {}", path.display()))?;
        Ok(())
    }
}

pub fn corpus(path: &Path) -> Result<Vec<Case>> {
    validate_corpus(json_lines(path)?)
}

pub(crate) fn parse_corpus(data: &str) -> Result<Vec<Case>> {
    validate_corpus(
        read_json_lines(data.as_bytes(), "uploaded corpus".into()).collect::<Result<_>>()?,
    )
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
