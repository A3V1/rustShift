//! Timing control for tools/scale.py. Capture the same responses without baseline comparison.
use anyhow::{ensure, Context, Result};
use futures_util::{stream, StreamExt};
use rustshift::{config::Config, data::Corpus, engine};
use std::path::PathBuf;

#[tokio::main]
async fn main() -> Result<()> {
    let path = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .context("Expected a config path")?,
    );
    let c = Config::load(&path)?;
    ensure!(
        c.target.starts_with("http://127.0.0.1:"),
        "Use a local test fixture"
    );
    let client = engine::client(&c)?;
    let mut corpus = Corpus::open(&c)?;
    let mut captures = stream::iter(corpus.cases()?)
        .map(|row| async {
            let case = row?;
            ensure!(case.method == "GET", "GET only");
            let response = engine::capture(&client, &c.target, &case, c.max_body_bytes).await?;
            ensure!(
                response.status == 200,
                "Expected a successful fixture response"
            );
            Ok::<_, anyhow::Error>(())
        })
        .buffer_unordered(c.concurrency);
    while let Some(result) = captures.next().await {
        result?;
    }
    Ok(())
}
