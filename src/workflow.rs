use crate::{
    compare::{compare, fingerprint, Difference},
    config::{corpus, write_json_lines, Config},
    engine::{self, Baseline, Capture, RequestError},
    storage::{self, Failure, Summary},
};
use anyhow::{Context, Result};
use serde::Serialize;
use std::time::Instant;

pub async fn baseline(config: &Config) -> Result<usize> {
    let cases = corpus(&config.corpus)?;
    let responses = engine::collect(config, &config.source, &cases).await?;
    let records: Vec<_> = cases
        .into_iter()
        .zip(responses)
        .map(|(case, response)| {
            let response = response.with_context(|| format!("baseline case {}", case.id))?;
            Ok(Baseline { case, response })
        })
        .collect::<Result<_>>()?;
    write_json_lines(&config.baseline, &records)?;
    Ok(records.len())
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
    let cases = corpus(&config.corpus)?;
    let baseline = engine::matching_baseline(&config.baseline, &cases)?;
    let responses = engine::collect(config, &config.target, &cases).await?;
    let failures: Vec<_> = baseline
        .into_iter()
        .zip(responses)
        .filter_map(|(baseline, response)| {
            let differences = differences(config, &baseline, &response);
            (!differences.is_empty()).then(|| Failure {
                fingerprint: fingerprint(&baseline.case, &differences),
                baseline,
                actual: response.ok(),
                differences,
            })
        })
        .collect();
    storage::store(&config.database, cases.len(), &failures).await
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
    let response = engine::capture(
        &engine::client(config)?,
        &config.target,
        &recorded.baseline.case,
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
    let cases = corpus(&config.corpus)?;
    let baseline = engine::matching_baseline(&config.baseline, &cases)?;
    let mut results = Vec::new();
    for repeat in 1..=repeats {
        let mut services = [("source", &config.source), ("target", &config.target)];
        if repeat % 2 == 0 {
            services.reverse();
        }
        for (service, origin) in services {
            if only.is_some_and(|requested| requested != service) {
                continue;
            }
            let start = Instant::now();
            let responses = engine::collect(config, origin, &cases).await?;
            let elapsed = start.elapsed().as_secs_f64();
            let captures = || {
                responses
                    .iter()
                    .filter_map(|response| response.as_ref().ok())
            };
            results.push(Benchmark {
                service,
                repeat,
                requests: cases.len(),
                transport_errors: cases.len() - captures().count(),
                non_success_statuses: captures()
                    .filter(|response| !(200..300).contains(&response.status))
                    .count(),
                unexpected_responses: responses
                    .iter()
                    .zip(&baseline)
                    .filter(|(response, row)| match response {
                        Ok(response) => !compare(&row.response, response, config).is_empty(),
                        Err(_) => true,
                    })
                    .count(),
                requests_per_second: cases.len() as f64 / elapsed.max(f64::EPSILON),
                latency_us: percentiles(captures().map(|response| response.elapsed_us)),
                first_byte_us: percentiles(
                    captures().filter_map(|response| response.first_byte_us),
                ),
                first_event_us: percentiles(
                    captures().filter_map(|response| response.first_event_us),
                ),
            });
        }
    }
    Ok(results)
}
