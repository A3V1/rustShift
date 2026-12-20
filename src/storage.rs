use crate::{
    compare::Difference,
    engine::{Baseline, Capture},
    report::Report,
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
    pub created_at: Option<String>,
    pub readiness: Option<Report>,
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
    let mut tx = db.begin().await?;
    sqlx::query(include_str!("../migrations/001_history.sql"))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(db)
}

pub(crate) async fn store(
    path: &Path,
    cases: &[String],
    failures: impl Iterator<Item = Result<Failure>>,
    mut report: Report,
) -> Result<Summary> {
    let mut db = open(path).await?;
    let mut tx = db.begin().await?;
    let run = sqlx::query("INSERT INTO runs(total, passed) VALUES (?, 0)")
        .bind(cases.len() as i64)
        .execute(&mut *tx)
        .await?
        .last_insert_rowid();
    let mut passed = cases.len();
    for failure in failures {
        let failure = failure?;
        passed -= 1;
        sqlx::query(
            "INSERT INTO failures(run_id, case_id, fingerprint, payload) VALUES (?, ?, ?, ?)",
        )
        .bind(run)
        .bind(&failure.baseline.case.id)
        .bind(&failure.fingerprint)
        .bind(serde_json::to_string(&failure)?)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE runs SET passed=? WHERE id=?")
        .bind(passed as i64)
        .bind(run)
        .execute(&mut *tx)
        .await?;
    let version = serde_json::to_string(&report.version)?;
    let previous: Option<(i64, String)> = sqlx::query_as(
        "SELECT run_id, report FROM run_details WHERE version=? ORDER BY run_id DESC LIMIT 1",
    )
    .bind(&version)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((id, old)) = previous {
        let old: Report = serde_json::from_str(&old)?;
        report.previous_run = Some(id);
        for (now, before) in report.endpoints.iter_mut().zip(old.endpoints) {
            if now.route == before.route {
                now.previous_passed = Some(before.passed);
            }
        }
        for (a, b, changes) in [
            (run, id, &mut report.new_failures),
            (id, run, &mut report.resolved),
        ] {
            *changes = sqlx::query_scalar(
                "SELECT case_id FROM failures WHERE run_id=? EXCEPT
                SELECT case_id FROM failures WHERE run_id=? ORDER BY case_id",
            )
            .bind(a)
            .bind(b)
            .fetch_all(&mut *tx)
            .await?;
        }
    }
    sqlx::query(
        "INSERT INTO run_details(run_id,version,report,case_ids,target_p95_us) VALUES(?,?,?,?,?)",
    )
    .bind(run)
    .bind(version)
    .bind(serde_json::to_string(&report)?)
    .bind(serde_json::to_string(cases)?)
    .bind(report.target_p95_us.map(|n| n as i64))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    run_summary(path, Some(run)).await
}

#[derive(Serialize)]
pub struct History {
    pub run_id: i64,
    pub total: i64,
    pub passed: i64,
    pub created_at: Option<String>,
    pub target_p95_us: Option<i64>,
    pub version: Option<crate::data::Version>,
}

pub async fn history(path: &Path) -> Result<Vec<History>> {
    if !path.try_exists()? {
        return Ok(vec![]);
    }
    let mut db = open(path).await?;
    let rows = sqlx::query(
        "SELECT id,total,passed,created_at,target_p95_us,version FROM runs
         LEFT JOIN run_details ON id=run_id ORDER BY id DESC LIMIT 50",
    )
    .fetch_all(&mut db)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(History {
                run_id: row.try_get("id")?,
                total: row.try_get("total")?,
                passed: row.try_get("passed")?,
                created_at: row.try_get("created_at")?,
                target_p95_us: row.try_get("target_p95_us")?,
                version: row
                    .try_get::<Option<String>, _>("version")?
                    .map(|s| serde_json::from_str(&s))
                    .transpose()?,
            })
        })
        .collect()
}

pub async fn junit(path: &Path, summary: &Summary) -> Result<String> {
    let mut db = open(path).await?;
    let ids: String = sqlx::query_scalar("SELECT case_ids FROM run_details WHERE run_id=?")
        .bind(summary.run_id)
        .fetch_optional(&mut db)
        .await?
        .context("JUnit requires a new verification with case IDs")?;
    let failed: Vec<String> =
        sqlx::query_scalar("SELECT case_id FROM failures WHERE run_id=? ORDER BY case_id")
            .bind(summary.run_id)
            .fetch_all(&mut db)
            .await?;
    Ok(crate::report::junit(
        summary,
        &serde_json::from_str::<Vec<String>>(&ids)?,
        &failed,
    ))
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
        "SELECT id, total, passed, created_at, report FROM runs LEFT JOIN run_details ON id=run_id WHERE id = COALESCE(?, (SELECT max(id) FROM runs))",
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
    let total = row.try_get::<i64, _>("total")? as usize;
    let passed = row.try_get::<i64, _>("passed")? as usize;
    Ok(Some(Summary {
        run_id: run,
        total,
        passed,
        groups,
        parity_percent: 100.0 * passed as f64 / total as f64,
        created_at: row.try_get("created_at")?,
        readiness: row
            .try_get::<Option<String>, _>("report")?
            .map(|s| serde_json::from_str(&s))
            .transpose()?,
    }))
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
