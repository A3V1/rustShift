use crate::{
    compare::Difference,
    engine::{Baseline, Capture},
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sqlx::{sqlite::SqliteConnectOptions, Connection, Row, SqliteConnection};
use std::{collections::BTreeMap, path::Path, time::Duration};

#[derive(Serialize)]
pub struct Summary {
    pub run_id: i64,
    pub total: usize,
    pub passed: usize,
    pub parity_percent: f64,
    pub groups: BTreeMap<String, usize>,
}

#[derive(Serialize, Deserialize)]
pub struct Failure {
    pub fingerprint: String,
    pub baseline: Baseline,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actual: Option<Capture>,
    pub differences: Vec<Difference>,
}

pub async fn open(path: &Path) -> Result<SqliteConnection> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(10));
    let mut db = SqliteConnection::connect_with(&options).await?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS runs (
        id INTEGER PRIMARY KEY, total INTEGER NOT NULL, passed INTEGER NOT NULL
    )",
    )
    .execute(&mut db)
    .await?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS failures (
        run_id INTEGER NOT NULL REFERENCES runs(id), case_id TEXT NOT NULL,
        fingerprint TEXT NOT NULL, payload TEXT NOT NULL, PRIMARY KEY(run_id, case_id)
    )",
    )
    .execute(&mut db)
    .await?;
    sqlx::query("CREATE INDEX IF NOT EXISTS failure_group ON failures(run_id, fingerprint)")
        .execute(&mut db)
        .await?;
    Ok(db)
}

pub async fn store(path: &Path, total: usize, failures: &[Failure]) -> Result<Summary> {
    let mut db = open(path).await?;
    let mut tx = db.begin().await?;
    let passed = total - failures.len();
    let run = sqlx::query("INSERT INTO runs(total, passed) VALUES (?, ?)")
        .bind(total as i64)
        .bind(passed as i64)
        .execute(&mut *tx)
        .await?
        .last_insert_rowid();
    let mut groups = BTreeMap::new();
    for failure in failures {
        sqlx::query(
            "INSERT INTO failures(run_id, case_id, fingerprint, payload) VALUES (?, ?, ?, ?)",
        )
        .bind(run)
        .bind(&failure.baseline.case.id)
        .bind(&failure.fingerprint)
        .bind(serde_json::to_string(failure)?)
        .execute(&mut *tx)
        .await?;
        *groups.entry(failure.fingerprint.clone()).or_insert(0) += 1;
    }
    tx.commit().await?;
    Ok(summary(run, total, passed, groups))
}

pub async fn latest(path: &Path) -> Result<Summary> {
    run_summary(path, None).await
}

pub async fn run_summary(path: &Path, run_id: Option<i64>) -> Result<Summary> {
    find_summary(path, run_id)
        .await?
        .with_context(|| match run_id {
            Some(id) => format!("verification run {id} not found"),
            None => "no verification runs".into(),
        })
}

pub(crate) async fn latest_optional(path: &Path) -> Result<Option<Summary>> {
    if !path.try_exists()? {
        return Ok(None);
    }
    find_summary(path, None).await
}

async fn find_summary(path: &Path, run_id: Option<i64>) -> Result<Option<Summary>> {
    let mut db = open(path).await?;
    let Some(row) = sqlx::query(
        "SELECT id, total, passed FROM runs WHERE id = COALESCE(?, (SELECT max(id) FROM runs))",
    )
    .bind(run_id)
    .fetch_optional(&mut db)
    .await?
    else {
        return Ok(None);
    };
    let run = row.try_get::<i64, _>("id")?;
    let groups = sqlx::query(
        "SELECT fingerprint, count(*) AS count FROM failures WHERE run_id = ? GROUP BY fingerprint",
    )
    .bind(run)
    .fetch_all(&mut db)
    .await?
    .into_iter()
    .map(|row| {
        Ok((
            row.try_get("fingerprint")?,
            row.try_get::<i64, _>("count")? as usize,
        ))
    })
    .collect::<Result<_>>()?;
    Ok(Some(summary(
        run,
        row.try_get::<i64, _>("total")? as usize,
        row.try_get::<i64, _>("passed")? as usize,
        groups,
    )))
}

pub async fn representative(path: &Path, fingerprint: &str) -> Result<Failure> {
    run_failure(path, None, fingerprint).await
}

pub async fn run_failure(path: &Path, run_id: Option<i64>, fingerprint: &str) -> Result<Failure> {
    read_failure(path, run_id, Some(fingerprint), None).await
}

pub async fn run_case_failure(path: &Path, run_id: Option<i64>, case: &str) -> Result<Failure> {
    read_failure(path, run_id, None, Some(case)).await
}

async fn read_failure(
    path: &Path,
    run_id: Option<i64>,
    fingerprint: Option<&str>,
    case: Option<&str>,
) -> Result<Failure> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .busy_timeout(Duration::from_secs(10));
    let mut db = SqliteConnection::connect_with(&options)
        .await
        .with_context(|| format!("opening verification database {}", path.display()))?;
    let payload: String = sqlx::query_scalar(
        "SELECT payload FROM failures WHERE
        run_id = COALESCE(?, (SELECT max(id) FROM runs)) AND (fingerprint = ? OR case_id = ?)
        ORDER BY case_id LIMIT 1",
    )
    .bind(run_id)
    .bind(fingerprint)
    .bind(case)
    .fetch_optional(&mut db)
    .await?
    .with_context(|| {
        let selector = case.map_or_else(|| "fingerprint".into(), |id| format!("case {id:?}"));
        let run = run_id.map_or_else(
            || "the latest run".into(),
            |id| format!("verification run {id}"),
        );
        format!("{selector} not found in {run}")
    })?;
    Ok(serde_json::from_str(&payload)?)
}

fn summary(run_id: i64, total: usize, passed: usize, groups: BTreeMap<String, usize>) -> Summary {
    Summary {
        run_id,
        total,
        passed,
        parity_percent: 100.0 * passed as f64 / total as f64,
        groups,
    }
}
