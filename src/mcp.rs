use crate::{config::Config, storage, workflow};
use anyhow::Result;
use rmcp::{
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock},
    schemars, tool, tool_handler, tool_router,
    transport::stdio,
    ErrorData, ServerHandler, ServiceExt,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone)]
struct RustShift {
    config: Arc<Config>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Reproduce {
    fingerprint: String,
}

fn output(value: anyhow::Result<impl Serialize>) -> Result<CallToolResult, ErrorData> {
    match value.and_then(|value| Ok(serde_json::to_string(&value)?)) {
        Ok(value) => Ok(CallToolResult::success(vec![ContentBlock::text(value)])),
        Err(error) => Ok(CallToolResult::error(vec![ContentBlock::text(format!(
            "{error:#}"
        ))])),
    }
}

#[tool_router]
impl RustShift {
    #[tool(description = "Compare the configured target API with the saved source baseline")]
    async fn verify(&self) -> Result<CallToolResult, ErrorData> {
        output(workflow::verify(&self.config).await)
    }

    #[tool(description = "Read parity and mismatch groups from the latest verification run")]
    async fn mismatches(&self) -> Result<CallToolResult, ErrorData> {
        output(storage::latest(&self.config.database).await)
    }

    #[tool(description = "Rerun a saved failing request by its fingerprint")]
    async fn reproduce(
        &self,
        Parameters(args): Parameters<Reproduce>,
    ) -> Result<CallToolResult, ErrorData> {
        output(workflow::reproduce(&self.config, &args.fingerprint).await)
    }
}

#[tool_handler]
impl ServerHandler for RustShift {}

pub async fn serve(config: Config) -> Result<()> {
    RustShift {
        config: Arc::new(config),
    }
    .serve(stdio())
    .await?
    .waiting()
    .await?;
    Ok(())
}
