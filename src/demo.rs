use crate::{
    config::{write_json_lines, Config},
    ui, workflow,
};
use anyhow::Result;
use axum::{extract::OriginalUri, routing::get, Json, Router};
use serde_json::json;

async fn fixture(broken: bool) -> Result<String> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let origin = format!("http://{}", listener.local_addr()?);
    let router=Router::new().fallback(get(move |OriginalUri(uri):OriginalUri|async move{
        let second=uri.query().is_some_and(|q|q.contains("offset=2"));
        if uri.path()=="/sites" {
            Json(json!({"results":if second&&!broken {["London East","London West"]}else{["Amsterdam","Delhi"]}}))
        } else {Json(json!({"ok":true}))}
    }));
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    Ok(origin)
}

pub async fn run(port: u16) -> Result<()> {
    let temp = tempfile::tempdir()?;
    let file = temp.path().join("rustshift.json");
    let config = Config {
        source: fixture(false).await?,
        target: fixture(true).await?,
        ..Default::default()
    };
    config.write(&file, std::fs::File::create(&file)?)?;
    let config = Config::load(&file)?;
    write_json_lines(
        &config.corpus,
        &[
            json!({"id":"ping","method":"GET","path":"/health"}),
            json!({"id":"first","method":"GET","path":"/sites?limit=2"}),
            json!({"id":"next","method":"GET","path":"/sites?limit=2&offset=2"}),
        ],
    )?;
    workflow::baseline(&config).await?;
    workflow::verify(&config).await?;
    println!("Temporary demo with one deliberate pagination regression. Stop with Ctrl+C.");
    ui::serve(config, file, port).await
}
