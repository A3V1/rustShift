use crate::{
    compare::compare,
    config::{self, Case, Config},
    engine::{self, Capture, RequestError},
    storage, workflow,
};
use anyhow::{bail, Context, Result};
use axum::{
    extract::{DefaultBodyLimit, Request, State},
    http::{header, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{net::Ipv4Addr, path::PathBuf, sync::Arc};
use tokio::{net::TcpListener, sync::Mutex};

struct Workspace {
    config: Config,
    path: PathBuf,
    action: Mutex<()>,
    progress: std::sync::Mutex<Option<Arc<workflow::Progress>>>,
}

pub async fn serve(config: Config, path: PathBuf, port: u16) -> Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .await
        .with_context(|| format!("starting RustShift UI on port {port}"))?;
    let address = listener.local_addr()?;
    let workspace = Arc::new(Workspace {
        config,
        path,
        action: Mutex::default(),
        progress: Default::default(),
    });
    let app = Router::new()
        .route("/", get(|| async { Html(include_str!("ui/index.html")) }))
        .route(
            "/app.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("ui/app.css"),
                )
            }),
        )
        .route(
            "/app.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    concat!(
                        include_str!("ui/controls.js"),
                        "\n",
                        include_str!("ui/app.js")
                    ),
                )
            }),
        )
        .route("/api/project", get(project))
        .route("/api/progress", get(progress))
        .route("/api/cancel", post(cancel))
        .route("/api/report/{id}", get(export))
        .route(
            "/api/action",
            post(action).layer(DefaultBodyLimit::max(8 * 1024 * 1024)),
        )
        .with_state(workspace)
        .layer(middleware::from_fn_with_state(
            address.to_string(),
            local_only,
        ));
    println!("RustShift UI: http://{address}");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn local_only(State(host): State<String>, request: Request, next: Next) -> Response {
    if request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        != Some(&host)
        || request.headers().get(header::ORIGIN).is_some_and(|origin| {
            origin
                .to_str()
                .ok()
                .and_then(|value| value.strip_prefix("http://"))
                != Some(&host)
        })
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        "default-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'"
            .parse()
            .unwrap(),
    );
    response
}

#[derive(Serialize)]
struct Project<'a> {
    source: &'a str,
    target: &'a str,
    config_path: String,
    corpus_path: String,
    cases: Option<usize>,
    corpus_error: Option<String>,
    baseline_ready: bool,
    latest: Option<storage::Summary>,
    history: Vec<storage::History>,
    stale: bool,
}

async fn project(State(state): State<Arc<Workspace>>) -> Result<Json<Value>, ApiError> {
    let config = &state.config;
    let (cases, corpus_error, version) = match crate::data::Corpus::open(config) {
        Ok(corpus) => (
            Some(corpus.count),
            None,
            corpus.paired(config).ok().map(|s| s.version),
        ),
        Err(error) => (None, Some(format!("{error:#}")), None),
    };
    let baseline_ready = version.is_some();
    let last = storage::latest_optional(&config.database).await?;
    let stale = last.as_ref().is_some_and(|s| {
        !baseline_ready || s.readiness.as_ref().map(|r| &r.version) != version.as_ref()
    });
    json_response(Project {
        source: &config.source,
        target: &config.target,
        config_path: state.path.display().to_string(),
        corpus_path: config.corpus.display().to_string(),
        cases,
        corpus_error,
        baseline_ready,
        latest: last.filter(|_| !stale),
        stale,
        history: storage::history(&config.database).await?,
    })
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Action {
    Collection {
        document: String,
    },
    Operations {
        document: String,
    },
    McpSetup,
    Compare {
        source: String,
        target: String,
        request: Case,
    },
    Upload {
        corpus: String,
    },
    Baseline,
    Verify,
    Report {
        run_id: i64,
    },
    Inspect {
        run_id: i64,
        fingerprint: String,
    },
    Reproduce {
        run_id: i64,
        case: String,
    },
    Benchmark {
        repeats: usize,
    },
}

fn operations(document: &str) -> Result<Vec<Value>> {
    let spec: Value = serde_saphyr::from_reader(document.as_bytes())
        .context("Expected an OpenAPI JSON or YAML document")?;
    anyhow::ensure!(
        spec["openapi"]
            .as_str()
            .is_some_and(|v| v.starts_with("3.")),
        "Choose an OpenAPI 3 document"
    );
    let mut operations = Vec::new();
    if let Some(paths) = spec["paths"].as_object() {
        for (path, entry) in paths {
            for method in ["get", "head", "post", "put", "patch", "delete", "options"] {
                if entry[method].is_object() {
                    operations.push(json!({"method":method.to_uppercase(), "path":path}));
                }
            }
        }
    }
    anyhow::ensure!(
        !operations.is_empty(),
        "No supported operations found under paths"
    );
    Ok(operations)
}

async fn action(
    State(state): State<Arc<Workspace>>,
    Json(action): Json<Action>,
) -> Result<Json<Value>, ApiError> {
    let _guard = state.action.try_lock().map_err(|_| {
        ApiError(
            StatusCode::CONFLICT,
            "A workspace operation is already running.".into(),
        )
    })?;
    let config = &state.config;
    match action {
        Action::Collection { document } => {
            let data = serde_json::from_str(&document).context("Expected Postman or HAR JSON")?;
            json_response(crate::extras::import_document(&data)?)
        }
        Action::Operations { document } => json_response(operations(&document)?),
        Action::McpSetup => {
            let exe = std::env::current_exe().context("locating RustShift")?;
            let path = std::path::absolute(&state.path).context("locating workspace")?;
            json_response(
                json!({"mcpServers":{"rustshift":{"command":exe,"args":["--config",path,"mcp"]}}}),
            )
        }
        Action::Compare {
            source,
            target,
            request,
        } => json_response(compare_request(config, source, target, request).await?),
        Action::Upload { corpus } => {
            let cases = config::parse_corpus(&corpus)?;
            config::write_json_lines(&config.corpus, &cases)?;
            Ok(Json(json!({ "cases": cases.len() })))
        }
        Action::Baseline => Ok(Json(json!({ "cases": workflow::baseline(config).await? }))),
        Action::Report { run_id } => {
            json_response(storage::run_summary(&config.database, Some(run_id)).await?)
        }
        Action::Verify => {
            let progress = Arc::new(workflow::Progress::default());
            *state.progress.lock().unwrap() = Some(progress.clone());
            struct Clear<'a>(&'a Workspace);
            impl Drop for Clear<'_> {
                fn drop(&mut self) {
                    *self.0.progress.lock().unwrap() = None;
                }
            }
            let _clear = Clear(&state);
            json_response(workflow::verify_with_progress(config, &progress).await?)
        }
        Action::Inspect {
            run_id,
            fingerprint,
        } => {
            json_response(storage::run_failure(&config.database, Some(run_id), &fingerprint).await?)
        }
        Action::Reproduce { run_id, case } => {
            let failure = storage::run_case_failure(&config.database, Some(run_id), &case).await?;
            json_response(workflow::reproduce_failure(config, failure).await?)
        }
        Action::Benchmark { repeats } => {
            validate_repeats(repeats)?;
            json_response(workflow::benchmark(config, repeats, None).await?)
        }
    }
}

async fn compare_request(
    config: &Config,
    source: String,
    target: String,
    request: Case,
) -> Result<Value> {
    config::validate_origin(&source).context("invalid source URL")?;
    config::validate_origin(&target).context("invalid target URL")?;
    request.validate().context("invalid request")?;
    let client = engine::client(config)?;
    let (source, target) = tokio::join!(
        engine::capture(&client, &source, &request, config.max_body_bytes),
        engine::capture(&client, &target, &request, config.max_body_bytes),
    );
    let differences = match (&source, &target) {
        (Ok(source), Ok(target)) => compare(source, target, config),
        _ => Vec::new(),
    };
    let response = |capture: Result<Capture, RequestError>| match capture {
        Ok(capture) => serde_json::to_value(capture),
        Err(error) => Ok(json!({ "error": error.to_string() })),
    };
    Ok(json!({
        "source": response(source)?,
        "target": response(target)?,
        "differences": differences,
    }))
}

fn validate_repeats(repeats: usize) -> Result<()> {
    if !(1..=10).contains(&repeats) {
        bail!("Select between 1 and 10 benchmark repeats.");
    }
    Ok(())
}

fn json_response(value: impl Serialize) -> Result<Json<Value>, ApiError> {
    Ok(Json(
        serde_json::to_value(value).context("encoding workspace result")?,
    ))
}

struct ApiError(StatusCode, String);

impl From<anyhow::Error> for ApiError {
    fn from(error: anyhow::Error) -> Self {
        Self(StatusCode::UNPROCESSABLE_ENTITY, format!("{error:#}"))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

async fn progress(State(state): State<Arc<Workspace>>) -> Json<Value> {
    use std::sync::atomic::Ordering::Relaxed;
    let guard = state.progress.lock().unwrap();
    Json(guard.as_ref().map_or(
        Value::Null,
        |p| json!({"completed":p.completed.load(Relaxed),"total":p.total.load(Relaxed)}),
    ))
}

async fn cancel(State(state): State<Arc<Workspace>>, Json(_): Json<Value>) -> Json<Value> {
    let guard = state.progress.lock().unwrap();
    if let Some(p) = guard.as_ref() {
        p.cancelled.notify_one();
    }
    Json(json!({"requested":guard.is_some()}))
}

async fn export(
    State(state): State<Arc<Workspace>>,
    axum::extract::Path(id): axum::extract::Path<i64>,
) -> Result<impl IntoResponse, ApiError> {
    let s = storage::run_summary(&state.config.database, Some(id)).await?;
    Ok((
        [(
            header::CONTENT_DISPOSITION,
            "attachment; filename=rustshift.html",
        )],
        Html(crate::report::html(&s)),
    ))
}
