use clap::{Args, Subcommand};
use framekernel_core::{Result, workspace::Workspace};
use rmcp::schemars;
use serde::Deserialize;
use serde_json::Value;

#[derive(Args, Deserialize, schemars::JsonSchema)]
pub struct TagEdit {
    pub dataset: String,
    pub hash: String,
    pub tag: String,
    #[arg(long)]
    #[serde(default)]
    pub remove: bool,
}
#[derive(Args, Deserialize, schemars::JsonSchema)]
pub struct TagQuery {
    pub dataset: String,
    pub tag: String,
    #[arg(long)]
    pub after: Option<String>,
    #[arg(long)]
    pub limit: Option<u32>,
}
#[derive(Args, Deserialize, schemars::JsonSchema)]
pub struct SectionEdit {
    pub dataset: String,
    pub hash: String,
    pub label: String,
    pub start: f64,
    pub end: f64,
    #[arg(long)]
    pub id: Option<i64>,
}
#[derive(Args, Deserialize, schemars::JsonSchema)]
pub struct Timeline {
    pub dataset: String,
    pub hash: String,
    #[arg(long)]
    pub after: Option<i64>,
    #[arg(long)]
    pub limit: Option<u32>,
}
#[derive(Args, Deserialize, schemars::JsonSchema)]
pub struct SectionId {
    pub id: i64,
}
#[derive(Subcommand)]
pub enum Curation {
    /// Add or remove one tag while preserving the others.
    Tag(TagEdit),
    /// Page through recordings with a saved tag.
    Tagged(TagQuery),
    /// Save a labeled time interval, optionally correcting an existing one.
    Section(SectionEdit),
    /// Read labeled intervals in insertion order.
    Timeline(Timeline),
    /// Render an interval using its current boundaries.
    Clip(SectionId),
}
impl Curation {
    pub fn run(self, ws: &Workspace) -> Result<Value> {
        Ok(match self {
            Self::Tag(p) => {
                serde_json::to_value(ws.set_tag(&p.dataset, &p.hash, &p.tag, !p.remove)?)?
            }
            Self::Tagged(p) => serde_json::to_value(ws.tagged_videos(
                &p.dataset,
                &p.tag,
                p.after.as_deref().unwrap_or(""),
                p.limit.unwrap_or(100),
            )?)?,
            Self::Section(p) => serde_json::to_value(
                ws.save_section(&p.dataset, &p.hash, &p.label, p.start, p.end, p.id)?,
            )?,
            Self::Timeline(p) => serde_json::to_value(ws.sections(
                &p.dataset,
                &p.hash,
                p.after.unwrap_or(0),
                p.limit.unwrap_or(100),
            )?)?,
            Self::Clip(p) => serde_json::to_value(ws.clip_section(p.id)?)?,
        })
    }
}
