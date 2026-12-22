//! Local APIs for the README dashboard walkthrough.
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use clap::Parser;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::net::TcpListener;

#[derive(Parser)]
struct Args {
    /// Return numeric stock on both APIs to simulate a corrected deployment.
    #[arg(long)]
    fixed: bool,
}

fn items() -> [Value; 4] {
    [
        json!({"id": 42, "name": "Lamp", "stock": 7}),
        json!({"id": 43, "name": "Desk", "stock": 3}),
        json!({"id": 44, "name": "Table", "stock": 4}),
        json!({"id": 45, "name": "Rug", "stock": 9}),
    ]
}

async fn detail(
    State(string_stock): State<bool>,
    Path(id): Path<u64>,
) -> (StatusCode, Json<Value>) {
    let Some(mut item) = items().into_iter().find(|item| item["id"] == id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "Item not found"})),
        );
    };
    if string_stock {
        item["stock"] = Value::String(item["stock"].to_string());
    }
    (StatusCode::OK, Json(item))
}

#[derive(Default, Deserialize)]
struct Page {
    #[serde(default)]
    offset: usize,
    limit: Option<usize>,
}

async fn list(Query(page): Query<Page>) -> Json<Vec<Value>> {
    let items = items();
    let limit = page.limit.unwrap_or(items.len());
    Json(items.into_iter().skip(page.offset).take(limit).collect())
}

async fn search(Json(query): Json<Value>) -> Json<Vec<Value>> {
    Json(
        items()
            .into_iter()
            .filter(|item| item["name"] == query["name"])
            .collect(),
    )
}

fn api(string_stock: bool) -> Router {
    Router::new()
        .route("/api/items/{id}", get(detail))
        .route("/api/items", get(list))
        .route("/api/items/search", post(search))
        .with_state(string_stock)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let source = TcpListener::bind("127.0.0.1:8100").await?;
    let target = TcpListener::bind("127.0.0.1:8200").await?;
    println!(
        "Source http://{}  Target http://{}",
        source.local_addr()?,
        target.local_addr()?
    );
    tokio::try_join!(
        axum::serve(source, api(false)),
        axum::serve(target, api(!args.fixed))
    )?;
    Ok(())
}
