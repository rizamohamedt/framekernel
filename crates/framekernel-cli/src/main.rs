use clap::{Parser, Subcommand};
use framekernel_core::{Result, video, workspace::Workspace};
use std::path::PathBuf;
mod curation;
mod mcp;

#[derive(Parser)]
#[command(name = "framekernel", version, about = "Local video dataset runtime")]
struct Cli {
    #[arg(long, global = true, default_value = ".", help = "Workspace directory")]
    workspace: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run a Python recipe in a restricted Docker container on one selected JPEG frame.
    Recipe {
        dataset: String,
        hash: String,
        script: PathBuf,
        #[arg(long)]
        at: f64,
    },
    /// Train, compare or apply local frame classifiers using the fixed ML worker.
    Experiment {
        #[arg(long)]
        python: PathBuf,
        #[command(subcommand)]
        command: ExperimentCommand,
    },
    /// Track the instance under a normalized seed point across sampled frames.
    TrackMask {
        dataset: String,
        hash: String,
        #[arg(long)]
        start: f64,
        #[arg(long)]
        end: f64,
        #[arg(long)]
        x: f64,
        #[arg(long)]
        y: f64,
        #[arg(long, default_value_t = 1.)]
        interval: f64,
        #[arg(long, default_value_t = 0.5)]
        threshold: f64,
        #[arg(long)]
        python: PathBuf,
    },
    /// Extract per-instance masks as PNGs with labels and confidence scores.
    Masks {
        dataset: String,
        hash: String,
        #[arg(long)]
        at: f64,
        #[arg(long, default_value_t = 0.5)]
        threshold: f64,
        #[arg(long)]
        python: PathBuf,
    },
    /// Query workspace metadata with read-only SQL.
    Sql {
        query: String,
    },
    Curate {
        #[command(subcommand)]
        command: curation::Curation,
    },
    Batch {
        #[command(subcommand)]
        command: BatchCommand,
    },
    Init,
    Dataset {
        #[command(subcommand)]
        command: DatasetCommand,
    },
    Video {
        #[command(subcommand)]
        command: VideoCommand,
    },
    Artifact {
        #[command(subcommand)]
        command: ArtifactCommand,
    },
    Annotation {
        #[command(subcommand)]
        command: AnnotationCommand,
    },
    Infer {
        dataset: String,
        hash: String,
        #[arg(long)]
        at: f64,
        #[arg(long, default_value_t = 0.5)]
        threshold: f64,
        #[arg(long)]
        python: PathBuf,
    },
    Inference {
        #[command(subcommand)]
        command: InferenceCommand,
    },
    Mcp {
        #[command(subcommand)]
        command: McpCommand,
    },
    Doctor,
}

#[derive(Subcommand)]
enum ExperimentCommand {
    /// Generate a timeline from the saved classifier, merging adjacent equal labels.
    Segment {
        experiment: String,
        dataset: String,
        hash: String,
        #[arg(long, default_value_t = 1.)]
        interval: f64,
        #[arg(long, default_value_t = 0.5)]
        threshold: f64,
    },
    Train {
        training: String,
        validation: String,
        #[arg(long, default_value_t = 30)]
        epochs: u32,
        #[arg(long, default_value_t = 42)]
        seed: u32,
    },
    Compare {
        left: String,
        right: String,
    },
    Predict {
        experiment: String,
        hash: String,
        at: f64,
    },
}
#[derive(Subcommand)]
enum BatchCommand {
    /// Count planned samples and optionally price them at a supplied unit rate.
    Estimate {
        dataset: String,
        #[arg(long, default_value_t = 1.)]
        interval: f64,
        #[arg(long)]
        price_per_sample: Option<f64>,
    },
    Run {
        dataset: String,
        #[arg(long, default_value_t = 1.0)]
        interval: f64,
        #[arg(long, default_value_t = 0.5)]
        threshold: f64,
        #[arg(long)]
        python: PathBuf,
    },
    Status {
        id: i64,
    },
    Results {
        id: i64,
        #[arg(long, default_value_t = 0)]
        after: i64,
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
}
#[derive(Subcommand)]
enum McpCommand {
    Serve {
        #[arg(long)]
        python: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum ArtifactCommand {
    List {
        #[arg(long, default_value_t = 100)]
        limit: u32,
    },
    Get {
        id: i64,
    },
}

#[derive(Subcommand)]
enum AnnotationCommand {
    Find {
        dataset: String,
        label: String,
        #[arg(long, default_value_t = 0.5)]
        min_score: f64,
        #[arg(long, default_value_t = 100)]
        limit: u32,
    },
    Export {
        dataset: String,
        #[arg(long)]
        output: PathBuf,
    },
}

#[derive(Subcommand)]
enum DatasetCommand {
    /// Find public dataset repositories on the Hugging Face Hub.
    SearchHub {
        query: String,
        #[arg(long, default_value_t = 10)]
        limit: u32,
    },
    /// Export a portable tar archive with media, records and an offline review page.
    Snapshot {
        name: String,
        output: PathBuf,
        #[arg(long)]
        tag: Option<String>,
    },
    /// Copy supported media from an operator-configured rclone remote (1 GiB transfer limit).
    ImportRemote {
        name: String,
        remote: String,
        #[arg(default_value = "")]
        prefix: String,
    },
    /// Download a video from a public Hugging Face dataset at an immutable revision.
    ImportHub {
        name: String,
        repo: String,
        revision: String,
        path: String,
    },

    Create {
        name: String,
    },
    List,
    Inspect {
        name: String,
    },
    Import {
        name: String,
        source: PathBuf,
    },
    Verify {
        name: String,
    },
    Export {
        name: String,
        #[arg(long)]
        output: PathBuf,
    },
    Query {
        name: String,
        #[arg(long, default_value_t = 100)]
        limit: u32,
    },
    Frames {
        name: String,
        hash: String,
        #[arg(long)]
        at: f64,
        #[arg(long)]
        output: PathBuf,
    },
    Clip {
        name: String,
        hash: String,
        #[arg(long)]
        start: f64,
        #[arg(long)]
        end: f64,
        #[arg(long)]
        output: PathBuf,
    },
}

#[derive(Subcommand)]
enum InferenceCommand {
    List {
        dataset: String,
        #[arg(long, default_value_t = 100)]
        limit: u32,
    },
    Get {
        id: i64,
    },
}

#[derive(Subcommand)]
enum VideoCommand {
    Inspect {
        path: PathBuf,
    },
    Frame {
        path: PathBuf,
        #[arg(long)]
        at: f64,
        #[arg(long)]
        output: PathBuf,
    },
    Clip {
        path: PathBuf,
        #[arg(long)]
        start: f64,
        #[arg(long)]
        end: f64,
        #[arg(long)]
        output: PathBuf,
    },
}

fn print_json(value: impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(())
}

fn execute(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Recipe {
            dataset,
            hash,
            script,
            at,
        } => print_json(
            Workspace::open(&cli.workspace)?.run_frame_recipe(&dataset, &hash, at, &script)?,
        )?,
        Command::Curate { command } => print_json(command.run(&Workspace::open(&cli.workspace)?)?)?,
        Command::Sql { query } => {
            print_json(Workspace::open(&cli.workspace)?.query_metadata(&query)?)?
        }
        Command::TrackMask {
            dataset,
            hash,
            start,
            end,
            x,
            y,
            interval,
            threshold,
            python,
        } => {
            let ws = Workspace::open(&cli.workspace)?;
            let input = ws.video_path(&dataset, &hash)?;
            let duration = video::inspect(&input)?.duration;
            let count = ((end - start) / interval).ceil();
            if !(start >= 0.
                && end > start
                && end <= duration
                && interval > 0.
                && (1. ..=64.).contains(&count)
                && [x, y, threshold].iter().all(|v| (0. ..=1.).contains(v)))
            {
                return Err(framekernel_core::Error::Invalid("expected a valid video interval, at most 64 samples and normalized coordinates".into()));
            }
            let temp = tempfile::tempdir()?;
            for i in 0..count as usize {
                video::extract_frame(
                    &input,
                    start + i as f64 * interval,
                    &temp.path().join(format!("{i:02}.jpg")),
                )?;
            }
            for (name, source) in [
                ("track.py", include_str!("../../../workers/python/track.py")),
                ("masks.py", include_str!("../../../workers/python/masks.py")),
                (
                    "weights.py",
                    include_str!("../../../workers/python/weights.py"),
                ),
            ] {
                std::fs::write(temp.path().join(name), source)?;
            }
            let output = tempfile::Builder::new()
                .prefix("track-")
                .suffix(".zip")
                .tempfile_in(ws.root().join(".framekernel/artifacts"))?;
            framekernel_core::process::run(
                std::process::Command::new(python)
                    .arg(temp.path().join("track.py"))
                    .arg(temp.path())
                    .arg(output.path())
                    .args([start, interval, x, y, threshold].map(|v| v.to_string())),
                std::time::Duration::from_secs(600),
                65536,
            )?;
            print_json(ws.save_mask_archive(&hash, start, Some(end), output)?)?;
        }
        Command::Masks {
            dataset,
            hash,
            at,
            threshold,
            python,
        } => print_json(
            Workspace::open(&cli.workspace)?
                .segment_frame(&dataset, &hash, at, threshold, &python)?,
        )?,
        Command::Experiment { python, command } => {
            let ws = Workspace::open(&cli.workspace)?;
            let temp = tempfile::tempdir()?;
            for (name, source) in [
                (
                    "experiment.py",
                    include_str!("../../../workers/python/experiment.py"),
                ),
                ("infer.py", include_str!("../../../workers/python/infer.py")),
                (
                    "weights.py",
                    include_str!("../../../workers/python/weights.py"),
                ),
            ] {
                std::fs::write(temp.path().join(name), source)?;
            }
            let mut proc = std::process::Command::new(python);
            proc.arg(temp.path().join("experiment.py"))
                .arg("--workspace")
                .arg(ws.root());
            match command {
                ExperimentCommand::Train {
                    training,
                    validation,
                    epochs,
                    seed,
                } => proc.args([
                    "train",
                    &training,
                    &validation,
                    "--epochs",
                    &epochs.to_string(),
                    "--seed",
                    &seed.to_string(),
                ]),
                ExperimentCommand::Segment {
                    experiment,
                    dataset,
                    hash,
                    interval,
                    threshold,
                } => proc.args([
                    "segment",
                    &experiment,
                    &dataset,
                    &hash,
                    "--interval",
                    &interval.to_string(),
                    "--threshold",
                    &threshold.to_string(),
                ]),
                ExperimentCommand::Compare { left, right } => proc.args(["compare", &left, &right]),
                ExperimentCommand::Predict {
                    experiment,
                    hash,
                    at,
                } => proc.args(["predict", &experiment, &hash, &at.to_string()]),
            };
            let output = framekernel_core::process::run(
                &mut proc,
                std::time::Duration::from_secs(1800),
                131072,
            )?;
            print_json(serde_json::from_slice::<serde_json::Value>(&output.stdout)?)?;
        }
        Command::Init => {
            Workspace::init(&cli.workspace)?;
            println!("initialized {}", cli.workspace.canonicalize()?.display());
        }
        Command::Dataset { command } => {
            let mut ws = Workspace::open(&cli.workspace)?;
            match command {
                DatasetCommand::SearchHub { query, limit } => {
                    print_json(framekernel_core::sources::search_hub(&query, limit)?)?
                }
                DatasetCommand::Create { name } => {
                    ws.create_dataset(&name)?;
                    println!("created {name}");
                }
                DatasetCommand::ImportRemote {
                    name,
                    remote,
                    prefix,
                } => print_json(ws.import_remote(&name, &remote, &prefix)?)?,
                DatasetCommand::ImportHub {
                    name,
                    repo,
                    revision,
                    path,
                } => print_json(ws.import_hub_video(&name, &repo, &revision, &path)?)?,
                DatasetCommand::Snapshot { name, output, tag } => {
                    print_json(ws.export_snapshot(&name, tag.as_deref(), &output)?)?
                }
                DatasetCommand::List => print_json(ws.list_datasets()?)?,
                DatasetCommand::Inspect { name } => print_json(ws.dataset(&name)?)?,
                DatasetCommand::Import { name, source } => print_json(ws.import(&name, &source)?)?,
                DatasetCommand::Verify { name } => {
                    let report = ws.verify_dataset(&name)?;
                    let valid = report.missing.is_empty() && report.mismatched.is_empty();
                    print_json(report)?;
                    if !valid {
                        std::process::exit(2);
                    }
                }
                DatasetCommand::Export { name, output } => {
                    let count = ws.export_jsonl(&name, &output)?;
                    println!("exported {count} records to {}", output.display());
                }
                DatasetCommand::Query { name, limit } => print_json(ws.videos(&name, limit)?)?,
                DatasetCommand::Frames {
                    name,
                    hash,
                    at,
                    output,
                } => {
                    video::extract_frame(&ws.video_path(&name, &hash)?, at, &output)?;
                    println!("{}", output.display());
                }
                DatasetCommand::Clip {
                    name,
                    hash,
                    start,
                    end,
                    output,
                } => {
                    video::clip(&ws.video_path(&name, &hash)?, start, end, &output)?;
                    println!("{}", output.display());
                }
            }
        }
        Command::Video { command } => match command {
            VideoCommand::Inspect { path } => print_json(video::inspect(&path)?)?,
            VideoCommand::Frame { path, at, output } => {
                video::extract_frame(&path, at, &output)?;
                println!("{}", output.display());
            }
            VideoCommand::Clip {
                path,
                start,
                end,
                output,
            } => {
                video::clip(&path, start, end, &output)?;
                println!("{}", output.display());
            }
        },
        Command::Artifact { command } => {
            let ws = Workspace::open(&cli.workspace)?;
            match command {
                ArtifactCommand::List { limit } => print_json(ws.artifacts(limit)?)?,
                ArtifactCommand::Get { id } => print_json(ws.artifact(id)?)?,
            }
        }
        Command::Annotation { command } => {
            let ws = Workspace::open(&cli.workspace)?;
            match command {
                AnnotationCommand::Find {
                    dataset,
                    label,
                    min_score,
                    limit,
                } => {
                    print_json(ws.find_annotations(&dataset, &label, min_score, limit)?)?;
                }
                AnnotationCommand::Export { dataset, output } => {
                    let count = ws.export_annotations_jsonl(&dataset, &output)?;
                    println!("exported {count} annotations to {}", output.display());
                }
            }
        }
        Command::Infer {
            dataset,
            hash,
            at,
            threshold,
            python,
        } => {
            let ws = Workspace::open(&cli.workspace)?;
            print_json(ws.infer(&dataset, &hash, at, threshold, &python)?)?;
        }
        Command::Inference { command } => {
            let ws = Workspace::open(&cli.workspace)?;
            match command {
                InferenceCommand::List { dataset, limit } => {
                    print_json(ws.inference_runs(&dataset, limit)?)?
                }
                InferenceCommand::Get { id } => print_json(ws.inference_run(id)?)?,
            }
        }
        Command::Mcp { command } => match command {
            McpCommand::Serve { python } => {
                let root = cli.workspace.canonicalize()?;
                let runtime = tokio::runtime::Runtime::new()?;
                runtime.block_on(mcp::serve(root, python))?;
            }
        },
        Command::Batch { command } => {
            let ws = Workspace::open(&cli.workspace)?;
            match command {
                BatchCommand::Run {
                    dataset,
                    interval,
                    threshold,
                    python,
                } => {
                    let id = ws.queue_batch(&dataset, interval, threshold)?;
                    eprintln!("batch {id}");
                    ws.execute_batch(id, &python)?;
                    print_json(ws.batch_status(id)?)?;
                }
                BatchCommand::Estimate {
                    dataset,
                    interval,
                    price_per_sample,
                } => print_json(ws.estimate_batch(&dataset, interval, price_per_sample)?)?,
                BatchCommand::Status { id } => print_json(ws.batch_status(id)?)?,
                BatchCommand::Results { id, after, limit } => {
                    print_json(ws.batch_results(id, after, limit)?)?
                }
            }
        }
        Command::Doctor => {
            let ffmpeg = std::process::Command::new("ffmpeg")
                .arg("-version")
                .output()?;
            let ffprobe = std::process::Command::new("ffprobe")
                .arg("-version")
                .output()?;
            print_json(
                serde_json::json!({"ffmpeg": ffmpeg.status.success(), "ffprobe": ffprobe.status.success()}),
            )?;
            if !ffmpeg.status.success() || !ffprobe.status.success() {
                std::process::exit(1);
            }
        }
    }
    Ok(())
}

fn main() {
    if let Err(error) = execute(Cli::parse()) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}
