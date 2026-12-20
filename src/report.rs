use crate::{
    config::Case,
    data::Version,
    engine::Capture,
    storage::{Failure, Summary},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

#[derive(Default)]
pub(crate) struct Metrics {
    routes: BTreeMap<String, Samples>,
    labels: BTreeMap<String, String>,
}

#[derive(Default)]
struct Samples {
    total: usize,
    passed: usize,
    source: Vec<u64>,
    target: Vec<u64>,
    statuses: BTreeMap<String, usize>,
    kinds: BTreeSet<String>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Endpoint {
    pub route: String,
    pub total: usize,
    pub passed: usize,
    pub previous_passed: Option<usize>,
    pub source_p95_us: Option<u64>,
    pub target_p95_us: Option<u64>,
    pub statuses: BTreeMap<String, usize>,
    #[serde(default)]
    pub kinds: BTreeSet<String>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Report {
    pub version: Version,
    pub revision: Option<String>,
    pub endpoints: Vec<Endpoint>,
    pub labels: BTreeMap<String, String>,
    pub previous_run: Option<i64>,
    pub new_failures: Vec<String>,
    pub resolved: Vec<String>,
    pub target_p95_us: Option<u64>,
}

fn p95(values: &mut [u64]) -> Option<u64> {
    let index = (95 * values.len()).div_ceil(100).checked_sub(1)?;
    Some(*values.select_nth_unstable(index).1)
}

pub fn route(case: &Case) -> String {
    format!(
        "{} {}",
        case.method,
        case.path.split('?').next().unwrap_or_default()
    )
}

impl Metrics {
    pub fn add(&mut self, case: &Case, expected: &Capture, actual: Option<&Capture>, passed: bool) {
        let samples = self.routes.entry(route(case)).or_default();
        samples.total += 1;
        samples.passed += usize::from(passed);
        let status = actual.map_or_else(|| "transport".into(), |a| a.status.to_string());
        *samples.statuses.entry(status).or_default() += 1;
        if let Some(actual) = actual {
            samples.source.push(expected.elapsed_us);
            samples.target.push(actual.elapsed_us);
        }
    }

    pub fn label(&mut self, failure: &Failure) {
        let first = &failure.differences[0];
        let samples = self
            .routes
            .entry(route(&failure.baseline.case))
            .or_default();
        samples
            .kinds
            .extend(failure.differences.iter().map(|d| d.kind.clone()));
        self.labels
            .entry(failure.fingerprint.clone())
            .or_insert_with(|| {
                format!(
                    "{} · {} {}",
                    route(&failure.baseline.case),
                    first.kind,
                    first.location.escape_default()
                )
            });
    }

    pub fn finish(self, version: Version) -> Report {
        let mut timings = Vec::new();
        let endpoints = self
            .routes
            .into_iter()
            .map(|(route, mut row)| {
                timings.extend_from_slice(&row.target);
                Endpoint {
                    route,
                    total: row.total,
                    passed: row.passed,
                    source_p95_us: p95(&mut row.source),
                    target_p95_us: p95(&mut row.target),
                    statuses: row.statuses,
                    kinds: row.kinds,
                    previous_passed: None,
                }
            })
            .collect();
        let revision = std::env::var("RUSTSHIFT_REVISION")
            .or_else(|_| std::env::var("GITHUB_SHA"))
            .ok()
            .filter(|s| (7..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit()));
        Report {
            version,
            revision,
            endpoints,
            labels: self.labels,
            previous_run: None,
            new_failures: vec![],
            resolved: vec![],
            target_p95_us: p95(&mut timings),
        }
    }
}

fn escape(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn ms(value: Option<u64>) -> String {
    value.map_or_else(|| "—".into(), |v| format!("{:.2} ms", v as f64 / 1000.0))
}

pub fn terminal(s: &Summary) -> String {
    let mut out = format!(
        "Verification run {}\n{} passed, {} failed ({:.2}% parity)\n",
        s.run_id,
        s.passed,
        s.total - s.passed,
        s.parity_percent
    );
    if let Some(r) = &s.readiness {
        let _ = writeln!(
            out,
            "Baseline {}  Corpus {}  {}",
            r.version.baseline,
            r.version.corpus,
            s.created_at.as_deref().unwrap_or_default()
        );
        if let Some(id) = r.previous_run {
            let _ = writeln!(
                out,
                "Since #{id}  {} new failures, {} resolved",
                r.new_failures.len(),
                r.resolved.len()
            );
        }
        for e in &r.endpoints {
            let _ = writeln!(
                out,
                "{}  {}/{}  {}  p95 {} → {}",
                if e.total == e.passed {
                    "PASS"
                } else {
                    "BLOCKED"
                },
                e.passed,
                e.total,
                e.route,
                ms(e.source_p95_us),
                ms(e.target_p95_us)
            );
        }
    }
    for (key, n) in &s.groups {
        let _ = writeln!(
            out,
            "{n:>5}  {key}  {}",
            s.readiness
                .as_ref()
                .and_then(|r| r.labels.get(key))
                .map_or("", String::as_str)
        );
    }
    out
}

pub fn html(s: &Summary) -> String {
    let mut out = format!(
        r#"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>RustShift · Run #{}</title>
<style>body{{font:16px system-ui;margin:5% auto;color:#17213a;max-width:980px;padding:0 20px}}table{{width:100%;border-collapse:collapse}}th,td{{text-align:left;border-bottom:1px solid #dbe3f0;padding:12px}}th{{background:#edf1f8}}.bad{{color:#9a3518}}strong{{color:#284fce}}pre{{white-space:pre-wrap;overflow-wrap:anywhere}}</style>
<h1>RustShift · Run #{}</h1><p><strong>{:.2}% parity</strong> · {} of {} matched</p>"#,
        s.run_id, s.run_id, s.parity_percent, s.passed, s.total
    );
    if let Some(r) = &s.readiness {
        out.push_str("<table><tr><th>Endpoint</th><th>Matches</th><th>Previous</th><th>Source p95</th><th>Target p95</th></tr>");
        for e in &r.endpoints {
            let _ = write!(
                out,
                "<tr class=\"{}\"><td>{}</td><td>{}/{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                if e.total == e.passed { "" } else { "bad" },
                escape(&e.route),
                e.passed,
                e.total,
                e.previous_passed
                    .map_or_else(|| "—".into(), |p| format!("{p}/{}", e.total)),
                ms(e.source_p95_us),
                ms(e.target_p95_us)
            );
        }
        out.push_str("</table>");
    }
    let _ = write!(
        out,
        "<h2>Run details</h2><pre>{}</pre></html>",
        escape(&terminal(s))
    );
    out
}

pub fn junit(s: &Summary, cases: &[String], failed: &[String]) -> String {
    let mut out = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><testsuite name="RustShift" tests="{}" failures="{}">"#,
        s.total,
        failed.len()
    );
    for id in cases {
        let failure = if failed.binary_search(id).is_ok() {
            "<failure message=\"API mismatch\"/>"
        } else {
            ""
        };
        let _ = write!(
            out,
            "<testcase name=\"{}\">{failure}</testcase>",
            escape(id)
        );
    }
    out.push_str("</testsuite>");
    out
}
