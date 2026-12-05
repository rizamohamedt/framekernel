use crate::curation::{Curation, SectionEdit, SectionId, TagEdit, TagQuery, Timeline};
use framekernel_core::workspace::Workspace;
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
struct ClipRequest {
    dataset: String,
    hash: String,
    start: f64,
    end: f64,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct InferenceRequest {
    dataset: String,
    hash: String,
    timestamp: f64,
    threshold: Option<f64>,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct AnnotationQuery {
    dataset: String,
    label: String,
    min_score: Option<f64>,
    limit: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct BatchRequest {
    dataset: String,
    interval: f64,
    threshold: Option<f64>,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct BatchId {
    id: i64,
}
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct BatchPage {
    id: i64,
    after: Option<i64>,
    limit: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct HubSearch {
    query: String,
    limit: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct Sql {
    query: String,
}

fn failure(error: framekernel_core::Error) -> ErrorData {
    ErrorData::invalid_params(error.to_string(), None)
}
fn json(value: impl serde::Serialize) -> std::result::Result<String, ErrorData> {
    serde_json::to_string(&value).map_err(|e| ErrorData::internal_error(e.to_string(), None))
}

#[tool_router]
impl Server {
    #[tool(description = "Find public dataset repositories by text on the Hugging Face Hub.")]
    fn search_hub(&self, Parameters(p): Parameters<HubSearch>) -> Result<String, ErrorData> {
        json(
            framekernel_core::sources::search_hub(&p.query, p.limit.unwrap_or(10))
                .map_err(failure)?,
        )
    }

    #[tool(
        description = "Segment one video frame into instance masks. Returns a zip artifact containing PNGs and a label manifest."
    )]
    fn segment_frame(
        &self,
        Parameters(p): Parameters<InferenceRequest>,
    ) -> Result<String, ErrorData> {
        let python = self.python.as_ref().ok_or_else(|| {
            ErrorData::invalid_params("configure --python for segmentation", None)
        })?;
        json(
            Workspace::open(&self.root)
                .map_err(failure)?
                .segment_frame(
                    &p.dataset,
                    &p.hash,
                    p.timestamp,
                    p.threshold.unwrap_or(0.5),
                    python,
                )
                .map_err(failure)?,
        )
    }
    #[tool(
        description = "Run a read-only workspace metadata SELECT across videos, datasets, dataset_videos, annotations, sections, video_tags, batches, batch_frames, inference_runs or artifacts. Returns at most 100 rows."
    )]
    fn query_metadata(&self, Parameters(p): Parameters<Sql>) -> Result<String, ErrorData> {
        json(
            Workspace::open(&self.root)
                .map_err(failure)?
                .query_metadata(&p.query)
                .map_err(failure)?,
        )
    }
    #[tool(description = "Add or remove one tag on a recording")]
    fn update_tag(&self, Parameters(p): Parameters<TagEdit>) -> Result<String, ErrorData> {
        let ws = Workspace::open(&self.root).map_err(failure)?;
        json(Curation::Tag(p).run(&ws).map_err(failure)?)
    }
    #[tool(description = "Page through videos matching a dataset tag")]
    fn tagged_videos(&self, Parameters(p): Parameters<TagQuery>) -> Result<String, ErrorData> {
        let ws = Workspace::open(&self.root).map_err(failure)?;
        json(Curation::Tagged(p).run(&ws).map_err(failure)?)
    }
    #[tool(description = "Label a time interval or correct an existing section")]
    fn save_section(&self, Parameters(p): Parameters<SectionEdit>) -> Result<String, ErrorData> {
        let ws = Workspace::open(&self.root).map_err(failure)?;
        json(Curation::Section(p).run(&ws).map_err(failure)?)
    }
    #[tool(description = "List labeled sections of a recording")]
    fn list_sections(&self, Parameters(p): Parameters<Timeline>) -> Result<String, ErrorData> {
        let ws = Workspace::open(&self.root).map_err(failure)?;
        json(Curation::Timeline(p).run(&ws).map_err(failure)?)
    }
    #[tool(description = "Render a saved section as a video artifact")]
    fn clip_section(&self, Parameters(p): Parameters<SectionId>) -> Result<String, ErrorData> {
        let ws = Workspace::open(&self.root).map_err(failure)?;
        json(Curation::Clip(p).run(&ws).map_err(failure)?)
    }

    #[tool(
        description = "Start sampled video analysis with per-video object tracking. Poll batch_status with the returned id."
    )]
    fn analyze_batch(
        &self,
        Parameters(input): Parameters<BatchRequest>,
    ) -> Result<String, ErrorData> {
        let python = self
            .python
            .clone()
            .ok_or_else(|| ErrorData::invalid_params("configure --python for detection", None))?;
        let ws = Workspace::open(&self.root).map_err(failure)?;
        let id = ws
            .queue_batch(
                &input.dataset,
                input.interval,
                input.threshold.unwrap_or(0.5),
            )
            .map_err(failure)?;
        tokio::task::spawn_blocking(move || {
            if let Err(error) = ws.execute_batch(id, &python) {
                eprintln!("batch {id}: {error}");
            }
        });
        json(serde_json::json!({"id":id}))
    }
    #[tool(description = "Read a batch state, error and processed sample count")]
    fn batch_status(&self, Parameters(input): Parameters<BatchId>) -> Result<String, ErrorData> {
        json(
            Workspace::open(&self.root)
                .map_err(failure)?
                .batch_status(input.id)
                .map_err(failure)?,
        )
    }
    #[tool(
        description = "Read tracked detections by video and sample. Pass the last run as after to continue."
    )]
    fn batch_results(&self, Parameters(input): Parameters<BatchPage>) -> Result<String, ErrorData> {
        json(
            Workspace::open(&self.root)
                .map_err(failure)?
                .batch_results(
                    input.id,
                    input.after.unwrap_or(0),
                    input.limit.unwrap_or(10),
                )
                .map_err(failure)?,
        )
    }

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
    #[tool(description = "List recent frame artifacts with their paths")]
    fn list_artifacts(&self) -> std::result::Result<String, ErrorData> {
        json(
            Workspace::open(&self.root)
                .map_err(failure)?
                .artifacts(100)
                .map_err(failure)?,
        )
    }
    #[tool(description = "Find structured object detections by label in a dataset")]
    fn find_annotations(
        &self,
        Parameters(input): Parameters<AnnotationQuery>,
    ) -> std::result::Result<String, ErrorData> {
        json(
            Workspace::open(&self.root)
                .map_err(failure)?
                .find_annotations(
                    &input.dataset,
                    &input.label,
                    input.min_score.unwrap_or(0.5),
                    input.limit.unwrap_or(100),
                )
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
        json(
            ws.extract_frame_artifact(&input.dataset, &input.hash, input.timestamp)
                .map_err(failure)?,
        )
    }
    #[tool(description = "Create a video segment artifact from an imported video")]
    fn clip_video(
        &self,
        Parameters(input): Parameters<ClipRequest>,
    ) -> std::result::Result<String, ErrorData> {
        json(
            Workspace::open(&self.root)
                .map_err(failure)?
                .clip_artifact(&input.dataset, &input.hash, input.start, input.end)
                .map_err(failure)?,
        )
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
