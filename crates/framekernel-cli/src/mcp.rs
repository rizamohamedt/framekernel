use framekernel_core::{video, workspace::Workspace};
use rmcp::{
    ErrorData, ServiceExt, handler::server::wrapper::Parameters, schemars, tool, tool_router,
    transport::stdio,
};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Clone)]
pub struct Server {
    root: PathBuf,
    python: Option<PathBuf>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct DatasetName {
    name: String,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct VideoQuery {
    name: String,
    limit: Option<u32>,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct FrameRequest {
    dataset: String,
    hash: String,
    timestamp: f64,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct InferenceRequest {
    dataset: String,
    hash: String,
    timestamp: f64,
    threshold: Option<f64>,
}

fn failure(error: framekernel_core::Error) -> ErrorData {
    ErrorData::invalid_params(error.to_string(), None)
}
fn json(value: impl serde::Serialize) -> std::result::Result<String, ErrorData> {
    serde_json::to_string(&value).map_err(|e| ErrorData::internal_error(e.to_string(), None))
}

#[tool_router]
impl Server {
    #[tool(description = "List local video datasets with version and video count")]
    fn list_datasets(&self) -> std::result::Result<String, ErrorData> {
        json(
            Workspace::open(&self.root)
                .map_err(failure)?
                .list_datasets()
                .map_err(failure)?,
        )
    }
    #[tool(description = "Inspect one local video dataset")]
    fn inspect_dataset(
        &self,
        Parameters(input): Parameters<DatasetName>,
    ) -> std::result::Result<String, ErrorData> {
        json(
            Workspace::open(&self.root)
                .map_err(failure)?
                .dataset(&input.name)
                .map_err(failure)?,
        )
    }
    #[tool(description = "List video hashes and metadata in a dataset, up to 1000 records")]
    fn query_dataset(
        &self,
        Parameters(input): Parameters<VideoQuery>,
    ) -> std::result::Result<String, ErrorData> {
        json(
            Workspace::open(&self.root)
                .map_err(failure)?
                .videos(&input.name, input.limit.unwrap_or(100))
                .map_err(failure)?,
        )
    }
    #[tool(description = "List structured object detection runs for a dataset")]
    fn list_inference(
        &self,
        Parameters(input): Parameters<DatasetName>,
    ) -> std::result::Result<String, ErrorData> {
        json(
            Workspace::open(&self.root)
                .map_err(failure)?
                .inference_runs(&input.name, 100)
                .map_err(failure)?,
        )
    }
    #[tool(
        description = "Extract a JPEG frame from an imported video into the workspace artifact directory"
    )]
    fn extract_frame(
        &self,
        Parameters(input): Parameters<FrameRequest>,
    ) -> std::result::Result<String, ErrorData> {
        let ws = Workspace::open(&self.root).map_err(failure)?;
        let video_path = ws
            .video_path(&input.dataset, &input.hash)
            .map_err(failure)?;
        let artifact = tempfile::Builder::new()
            .suffix(".jpg")
            .tempfile_in(ws.root().join(".framekernel/artifacts"))
            .map_err(framekernel_core::Error::from)
            .map_err(failure)?;
        video::extract_frame(&video_path, input.timestamp, artifact.path()).map_err(failure)?;
        let path = artifact.path().to_path_buf();
        artifact
            .keep()
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        json(serde_json::json!({"output": path}))
    }
    #[tool(
        description = "Run SSDlite object detection on one frame and persist the structured result; requires --python"
    )]
    fn run_inference(
        &self,
        Parameters(input): Parameters<InferenceRequest>,
    ) -> std::result::Result<String, ErrorData> {
        let python = self.python.as_ref().ok_or_else(|| {
            ErrorData::invalid_params("MCP server needs --python for inference", None)
        })?;
        let ws = Workspace::open(&self.root).map_err(failure)?;
        json(
            ws.infer(
                &input.dataset,
                &input.hash,
                input.timestamp,
                input.threshold.unwrap_or(0.5),
                python,
            )
            .map_err(failure)?,
        )
    }
}

#[rmcp::tool_handler]
impl rmcp::ServerHandler for Server {
    fn get_info(&self) -> rmcp::model::ServerConfig {
        rmcp::model::ServerConfig::new(
            rmcp::model::ServerCapabilities::builder()
                .enable_tools()
                .build(),
        )
        .with_server_info(rmcp::model::Implementation::new(
            "framekernel",
            env!("CARGO_PKG_VERSION"),
        ))
    }
}

pub async fn serve(root: PathBuf, python: Option<PathBuf>) -> framekernel_core::Result<()> {
    let _ = Workspace::open(&root)?;
    let server = Server { root, python }
        .serve(stdio())
        .await
        .map_err(|e| framekernel_core::Error::Invalid(e.to_string()))?;
    server
        .waiting()
        .await
        .map_err(|e| framekernel_core::Error::Invalid(e.to_string()))?;
    Ok(())
}
