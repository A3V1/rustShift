//! Validate before any HTTP traffic. Rewind the same files for streaming execution.
use crate::{
    config::{read_json_lines, Case, Config},
    engine::Baseline,
    redact,
};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::File,
    io::{BufReader, Seek},
    path::Path,
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Version {
    pub corpus: String,
    pub baseline: String,
    pub settings: String,
}

struct Input {
    file: File,
    name: String,
    hash: String,
}

impl Input {
    fn open(path: &Path) -> Result<Self> {
        let name = path.display().to_string();
        let mut file = File::open(path).with_context(|| format!("opening {name}"))?;
        let mut digest = Sha256::new();
        std::io::copy(&mut file, &mut digest)?;
        Ok(Self {
            file,
            name,
            hash: format!("{:x}", digest.finalize()),
        })
    }

    fn rows<T: serde::de::DeserializeOwned + 'static>(
        &mut self,
    ) -> Result<impl Iterator<Item = Result<T>> + '_> {
        self.file.rewind()?;
        Ok(read_json_lines(
            BufReader::new(&mut self.file),
            self.name.clone(),
        ))
    }
}

pub struct Corpus {
    input: Input,
    pub count: usize,
}

impl Corpus {
    pub fn open(config: &Config) -> Result<Self> {
        let mut input = Input::open(&config.corpus)?;
        let mut ids = HashSet::new();
        for row in input.rows::<Case>()? {
            let case = row?;
            case.validate()?;
            if !ids.insert(case.id.clone()) {
                bail!("duplicate case id {}", case.id);
            }
        }
        ensure!(!ids.is_empty(), "corpus is empty");
        Ok(Self {
            input,
            count: ids.len(),
        })
    }

    pub fn cases(&mut self) -> Result<impl Iterator<Item = Result<Case>> + '_> {
        self.input.rows()
    }

    pub fn paired(self, config: &Config) -> Result<Suite> {
        let baseline = Input::open(&config.baseline)?;
        let version = Version {
            corpus: self.input.hash.clone(),
            baseline: baseline.hash.clone(),
            settings: format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&(
                    &config.source,
                    &config.target,
                    &config.headers,
                    &config.json_comparison,
                    &config.ignore_json_pointers,
                    &config.json_number_tolerances,
                    &config.checkpoint_header,
                    config.timeout_ms,
                    config.max_body_bytes,
                    config.concurrency
                ))?)
            ),
        };
        let count = self.count;
        let mut suite = Suite {
            corpus: self,
            baseline,
            version,
            count,
            source: config.source.clone(),
        };
        // Verify even the last row before issuing a potentially state-changing request.
        for row in suite.rows()? {
            row?;
        }
        Ok(suite)
    }
}

pub struct Suite {
    corpus: Corpus,
    baseline: Input,
    source: String,
    pub version: Version,
    pub count: usize,
}

impl Suite {
    pub fn open(config: &Config) -> Result<Self> {
        Corpus::open(config)?.paired(config)
    }

    pub fn rows(&mut self) -> Result<impl Iterator<Item = Result<(Case, Baseline)>> + '_> {
        let source = &self.source;
        let mut cases = self.corpus.cases()?;
        let mut rows = self.baseline.rows::<Baseline>()?;
        Ok(std::iter::from_fn(move || {
            let pair = (cases.next(), rows.next());
            match pair {
                (None, None) => None,
                (Some(Err(e)), _) | (_, Some(Err(e))) => Some(Err(e)),
                (Some(Ok(case)), Some(Ok(mut row)))
                    if row.case == case || row.case == redact::request(&case) =>
                {
                    if row.source.as_ref().is_some_and(|origin| origin != source) {
                        return Some(Err(anyhow::anyhow!(
                            "Baseline belongs to a different source. Capture a new baseline."
                        )));
                    }
                    if row.source.is_none() {
                        redact::response(&mut row.response);
                    }
                    // Legacy baselines may still contain the original credentials.
                    if row.case == case {
                        row.case = redact::request(&case);
                    }
                    Some(Ok((case, row)))
                }
                _ => Some(Err(anyhow::anyhow!(
                    "baseline and corpus differ. Capture a fresh baseline for this corpus."
                ))),
            }
        }))
    }
}
