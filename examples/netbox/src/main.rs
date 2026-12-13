use axum::{
    extract::{OriginalUri, Path, Query, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgPool;
use url::Url;

const PATH: &str = "/api/dcim/sites/";
const SOURCE: &str = "http://127.0.0.1:18080";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Filters {
    fields: Option<String>,
    ordering: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
    status: Option<String>,
    q: Option<String>,
}

// DRF sorts query keys and omits offset on links to the first page.
fn link(query: &str, limit: u32, offset: u64) -> String {
    let mut url = Url::parse(&format!("{SOURCE}{PATH}")).unwrap();
    let mut pairs: std::collections::BTreeMap<_, _> = url::form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect();
    pairs.insert("limit".into(), limit.to_string());
    if offset == 0 {
        pairs.remove("offset");
    } else {
        pairs.insert("offset".into(), offset.to_string());
    }
    url.query_pairs_mut().extend_pairs(pairs);
    url.into()
}

async fn sites(
    State(pool): State<PgPool>,
    OriginalUri(uri): OriginalUri,
    id: Option<Path<i64>>,
    Query(f): Query<Filters>,
) -> Result<(StatusCode, Json<Value>), StatusCode> {
    let limit = f.limit.unwrap_or(50);
    let offset = u64::from(f.offset.unwrap_or(0));
    let row_offset = if std::env::var("NETBOX_DEMO_BUG").as_deref() == Ok("1") {
        0
    } else {
        offset
    };
    let descending = f.ordering.as_deref() == Some("-name");
    if !matches!(f.ordering.as_deref(), None | Some("name" | "-name"))
        || !(1..=1000).contains(&limit)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let query = uri.query().unwrap_or_default();
    // A single statement keeps the count and page on the same database snapshot.
    let (count, mut rows): (i64, Value) = sqlx::query_as(include_str!("sites.sql"))
        .bind(f.status)
        .bind(f.q)
        .bind(i64::from(limit))
        .bind(if id.is_some() { 0 } else { row_offset as i64 })
        .bind(id.as_ref().map(|v| v.0))
        .bind(descending)
        .bind(SOURCE)
        .fetch_one(&pool)
        .await
        .map_err(|err| {
            eprintln!("{err}");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    let results = rows
        .as_array_mut()
        .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    if let Some(fields) = f.fields.filter(|v| !v.is_empty()) {
        for row in results.iter_mut() {
            row.as_object_mut()
                .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?
                .retain(|key, _| fields.split(',').any(|field| field == key));
        }
    }
    if id.is_some() {
        return Ok(match results.pop() {
            Some(row) => (StatusCode::OK, Json(row)),
            None => (
                StatusCode::NOT_FOUND,
                Json(json!({"detail":"No Site matches the given query."})),
            ),
        });
    }
    let end = offset + u64::from(limit);
    let next = (end < count as u64).then(|| link(query, limit, end));
    let previous = (offset > 0).then(|| link(query, limit, offset.saturating_sub(limit.into())));
    Ok((
        StatusCode::OK,
        Json(json!({"count":count,"next":next,"previous":previous,"results":rows})),
    ))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pool = PgPool::connect(&std::env::var("DATABASE_URL")?).await?;
    let app = Router::new()
        .route(PATH, get(sites))
        .route("/api/dcim/sites/{id}/", get(sites))
        .with_state(pool);
    let address = std::env::var("SITES_LISTEN").unwrap_or_else(|_| "127.0.0.1:13000".into());
    let listener = tokio::net::TcpListener::bind(address).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

#[test]
fn first_page_link() {
    assert_eq!(
        link("ordering=name&offset=2&fields=id,name&limit=2", 2, 0),
        "http://127.0.0.1:18080/api/dcim/sites/?fields=id%2Cname&limit=2&ordering=name"
    );
}

#[test]
fn next_page_keeps_ordering_and_search() {
    assert_eq!(
        link("ordering=-name&q=London+West&offset=2", 2, 4),
        "http://127.0.0.1:18080/api/dcim/sites/?limit=2&offset=4&ordering=-name&q=London+West"
    );
}
