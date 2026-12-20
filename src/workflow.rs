use crate::{
    compare::{compare, fingerprint, Difference},
    config::{read_json_lines, AtomicLines, Config},
    data::{Corpus, Suite},
    engine::{self, Baseline, Capture, RequestError},
    redact,
    report::Metrics,
    storage::{self, Failure, Summary},
};
use anyhow::{Context, Result};
use futures_util::{stream, StreamExt};
use serde::Serialize;
use std::{
    io::{BufReader, BufWriter, Seek, Write},
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};

#[derive(Default)]
pub struct Progress {
    pub completed: AtomicUsize,
    pub total: AtomicUsize,
    pub cancelled: tokio::sync::Notify,
}

pub async fn baseline(config: &Config) -> Result<usize> {
    let mut cases = Corpus::open(config)?;
    let client = engine::client(config)?;
    let count = cases.count;
    let mut output = AtomicLines::new(&config.baseline)?;
    // Preserve corpus order on disk and never replace a good baseline on error.
    let mut responses = stream::iter(cases.cases()?)
        .map(|case| async {
            let case = case?;
            let response = engine::capture(&client, &config.source, &case, config.max_body_bytes)
                .await
                .with_context(|| format!("baseline case {}", case.id))?;
            Ok::<_, anyhow::Error>(Baseline {
                source: Some(config.source.clone()),
                case: redact::request(&case),
                response,
            })
        })
        .buffered(config.concurrency);
    while let Some(row) = responses.next().await {
        output.push(&row?)?;
    }
    output.commit(&config.baseline)?;
    Ok(count)
}

fn differences(
    config: &Config,
    baseline: &Baseline,
    response: &Result<Capture, RequestError>,
) -> Vec<Difference> {
    match response {
        Ok(response) => compare(&baseline.response, response, config),
        Err(error) => vec![Difference::new("transport", "", "HTTP response", error)],
    }
}

pub async fn verify(config: &Config) -> Result<Summary> {
    verify_with_progress(config, &Progress::default()).await
}

pub async fn verify_with_progress(config: &Config, progress: &Progress) -> Result<Summary> {
    let mut suite = Suite::open(config)?;
    progress.total.store(suite.count, Ordering::Relaxed);
    let client = engine::client(config)?;
    let mut ids = Vec::with_capacity(suite.count);
    let mut metrics = Metrics::default();
    // Spool large failures without holding the history database's write lock during HTTP.
    let mut spool = BufWriter::new(tempfile::tempfile()?);
    {
        let client = &client;
        let mut responses = stream::iter(suite.rows()?.enumerate())
            .map(|(index, row)| async move {
                let (case, base) = row?;
                let response =
                    engine::capture(client, &config.target, &case, config.max_body_bytes).await;
                Ok::<_, anyhow::Error>((index, base, response))
            })
            .buffer_unordered(config.concurrency);
        loop {
            let row = tokio::select! {
                _ = progress.cancelled.notified() => anyhow::bail!("Verification cancelled. No run was saved."),
                row = responses.next() => row,
            };
            let Some(row) = row else {
                break;
            };
            let (index, baseline, response) = row?;
            ids.push((index, baseline.case.id.clone()));
            let differences = differences(config, &baseline, &response);
            metrics.add(
                &baseline.case,
                &baseline.response,
                response.as_ref().ok(),
                differences.is_empty(),
            );
            if !differences.is_empty() {
                let failure = Failure {
                    fingerprint: fingerprint(&baseline.case, &differences),
                    baseline,
                    actual: response.ok(),
                    differences,
                };
                metrics.label(&failure);
                serde_json::to_writer(&mut spool, &failure)?;
                spool.write_all(b"\n")?;
            }
            progress.completed.fetch_add(1, Ordering::Relaxed);
        }
    }
    ids.sort_unstable_by_key(|v| v.0);
    let ids: Vec<_> = ids.into_iter().map(|(_, id)| id).collect();
    let mut file = spool.into_inner()?;
    file.rewind()?;
    storage::store(
        &config.database,
        &ids,
        read_json_lines(BufReader::new(file), "failures".into()),
        metrics.finish(suite.version),
    )
    .await
}

#[derive(Serialize)]
pub struct Reproduction {
    recorded: Failure,
    current_differences: Vec<Difference>,
}

pub async fn reproduce(config: &Config, id: &str) -> Result<Reproduction> {
    let recorded = storage::representative(&config.database, id).await?;
    reproduce_failure(config, recorded).await
}

pub async fn reproduce_failure(config: &Config, recorded: Failure) -> Result<Reproduction> {
    let saved = &recorded.baseline.case;
    let mut request = saved.clone();
    if serde_json::to_string(saved)?.contains("[redacted:") {
        request = Corpus::open(config)?
            .cases()?
            .filter_map(Result::ok)
            .find(|c| redact::request(c) == *saved)
            .context("Replay requires the matching original corpus for redacted fields")?;
    }
    let response = engine::capture(
        &engine::client(config)?,
        &config.target,
        &request,
        config.max_body_bytes,
    )
    .await;
    let current_differences = differences(config, &recorded.baseline, &response);
    Ok(Reproduction {
        recorded,
        current_differences,
    })
}

#[derive(Serialize)]
pub struct Benchmark {
    service: &'static str,
    repeat: usize,
    requests: usize,
    transport_errors: usize,
    non_success_statuses: usize,
    pub unexpected_responses: usize,
    requests_per_second: f64,
    latency_us: Option<Percentiles>,
    first_byte_us: Option<Percentiles>,
    first_event_us: Option<Percentiles>,
}

#[derive(Serialize)]
struct Percentiles {
    mean: f64,
    p50: u64,
    p95: u64,
    p99: u64,
}

fn percentiles(values: impl Iterator<Item = u64>) -> Option<Percentiles> {
    let mut values: Vec<_> = values.collect();
    if values.is_empty() {
        return None;
    }
    values.sort_unstable();
    let at = |percent: usize| values[(percent * values.len()).div_ceil(100) - 1];
    Some(Percentiles {
        mean: values.iter().map(|&v| u128::from(v)).sum::<u128>() as f64 / values.len() as f64,
        p50: at(50),
        p95: at(95),
        p99: at(99),
    })
}

#[test]
fn timing_summary_handles_empty_and_skewed_samples() {
    assert!(percentiles(std::iter::empty()).is_none());
    let summary = percentiles([9, 2, 1, 2].into_iter()).unwrap();
    assert_eq!(summary.mean, 3.5);
    assert_eq!((summary.p50, summary.p95, summary.p99), (2, 9, 9));
}

pub async fn benchmark(
    config: &Config,
    repeats: usize,
    only: Option<&str>,
) -> Result<Vec<Benchmark>> {
    let mut suite = Suite::open(config)?;
    let mut results = Vec::new();
    for repeat in 1..=repeats {
        let mut services = [("source", &config.source), ("target", &config.target)];
        if repeat % 2 == 0 {
            services.reverse();
        }
        for (service, origin) in services {
            if only.is_some_and(|s| s != service) {
                continue;
            }
            let client = engine::client(config)?;
            let requests = suite.count;
            let mut elapsed_us = Vec::new();
            let mut first_byte = Vec::new();
            let mut first_event = Vec::new();
            let mut non_success_statuses = 0;
            let mut unexpected_responses = 0;
            let start = Instant::now();
            let mut responses = stream::iter(suite.rows()?)
                .map(|row| async {
                    let (case, baseline) = row?;
                    let response =
                        engine::capture(&client, origin, &case, config.max_body_bytes).await;
                    Ok::<_, anyhow::Error>((baseline, response))
                })
                .buffer_unordered(config.concurrency);
            while let Some(row) = responses.next().await {
                let (baseline, response) = row?;
                if !differences(config, &baseline, &response).is_empty() {
                    unexpected_responses += 1;
                }
                if let Ok(capture) = response {
                    elapsed_us.push(capture.elapsed_us);
                    first_byte.extend(capture.first_byte_us);
                    first_event.extend(capture.first_event_us);
                    non_success_statuses += usize::from(!(200..300).contains(&capture.status));
                }
            }
            results.push(Benchmark {
                service,
                repeat,
                requests,
                transport_errors: requests - elapsed_us.len(),
                non_success_statuses,
                unexpected_responses,
                requests_per_second: requests as f64
                    / start.elapsed().as_secs_f64().max(f64::EPSILON),
                latency_us: percentiles(elapsed_us.into_iter()),
                first_byte_us: percentiles(first_byte.into_iter()),
                first_event_us: percentiles(first_event.into_iter()),
            });
        }
    }
    Ok(results)
}
