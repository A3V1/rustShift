use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use rustshift::{config::Config, storage, ui, workflow};
use serde::Serialize;
use std::{fs::OpenOptions, path::PathBuf};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Config path. Searches rustshift.yaml, rustshift.yml, then rustshift.json by default.
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a default configuration file.
    Init,
    /// Start a temporary local demo with a deliberate pagination mismatch.
    Demo {
        #[arg(long, default_value_t = 8484)]
        port: u16,
    },
    /// Convert HAR or Postman JSON into a request corpus.
    Import {
        file: PathBuf,
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Exercise a JSON sequence against both live APIs with separate extracted IDs.
    Scenario { file: PathBuf },
    /// Remove query parameters and JSON fields while preserving the failure fingerprint.
    Minimize {
        #[command(flatten)]
        selection: FailureSelection,
        #[arg(long, default_value_t=32,value_parser=clap::value_parser!(u16).range(1..=256))]
        max_trials: u16,
        #[arg(long)]
        allow_writes: bool,
    },
    /// Serve a loopback, read-only traffic mirror. Only the source response reaches clients.
    Shadow {
        #[arg(long, default_value_t = 8485)]
        port: u16,
        #[arg(long, required = true)]
        path: Vec<String>,
        #[arg(long)]
        query: Vec<String>,
        #[arg(long,default_value_t=100,value_parser=clap::value_parser!(u8).range(0..=100))]
        sample: u8,
    },
    /// Generate cases with the bundled Python generator.
    Generate {
        #[arg(long, default_value_t = 100)]
        count: usize,
        #[arg(long, default_value_t = 0)]
        seed: u64,
        #[arg(long, default_value = "python")]
        python: String,
        #[arg(long, default_value = "tools/corpus_generator/generate.py")]
        generator: PathBuf,
        #[arg(long, requires_all = ["method", "path"])]
        openapi: Option<PathBuf>,
        #[arg(long, requires = "openapi")]
        method: Option<String>,
        #[arg(long, requires = "openapi")]
        path: Option<String>,
        #[arg(long, requires = "openapi")]
        negative: bool,
    },
    /// Capture the source API against the current corpus.
    Baseline,
    /// Compare the target API with the baseline.
    Verify,
    /// List mismatch fingerprints and counts from a verification run.
    Mismatches {
        /// Use this run instead of the latest one.
        #[arg(long)]
        run_id: Option<i64>,
    },
    /// Read a saved failing request and its differences without calling the target.
    Inspect(FailureSelection),
    /// Rerun a representative request against the target.
    Reproduce(FailureSelection),
    /// Measure both APIs sequentially on the same corpus.
    Benchmark {
        #[arg(long, default_value_t = 3)]
        repeats: usize,
        #[arg(long)]
        service: Option<Service>,
        /// Exit with code 1 if any measured response differs from the baseline.
        #[arg(long)]
        require_parity: bool,
    },
    /// List the 50 most recent runs, including older workspace versions.
    History,
    /// Print migration readiness and per-endpoint latency for a saved run.
    #[command(alias = "readiness")]
    Report {
        /// Use this run instead of the latest one.
        #[arg(long)]
        run_id: Option<i64>,
        /// Choose a machine-readable or a human-readable report.
        #[arg(long, value_enum, default_value = "json")]
        format: ReportFormat,
    },
    /// Serve verification tools over MCP stdio.
    Mcp,
    /// Serve the configured migration as a local browser workspace.
    Ui {
        #[arg(long, default_value_t = 8484)]
        port: u16,
    },
    /// Record or replay finite upstream HTTP responses.
    Replay {
        #[arg(long, default_value = "127.0.0.1:4000")]
        listen: std::net::SocketAddr,
        #[arg(long)]
        cassette: PathBuf,
        #[arg(long)]
        upstream: Option<String>,
        #[arg(long)]
        label: Option<String>,
    },
    /// Compare outbound request counts from two labeled replay sessions.
    ReplayDiff {
        #[arg(long)]
        cassette: PathBuf,
        #[arg(long, default_value = "source")]
        source_label: String,
        #[arg(long, default_value = "target")]
        target_label: String,
    },
}

#[derive(Args)]
struct FailureSelection {
    #[arg(required_unless_present = "case", conflicts_with = "case")]
    fingerprint: Option<String>,
    /// Select a failing request by its exact corpus case ID.
    #[arg(long, value_name = "CASE_ID")]
    case: Option<String>,
    /// Use this run instead of the latest one.
    #[arg(long)]
    run_id: Option<i64>,
}

impl FailureSelection {
    async fn read(self, config: &Config) -> Result<storage::Failure> {
        if let Some(case) = self.case {
            storage::run_case_failure(&config.database, self.run_id, &case).await
        } else {
            let fingerprint = self
                .fingerprint
                .context("expected a fingerprint or --case")?;
            storage::run_failure(&config.database, self.run_id, &fingerprint).await
        }
    }
}

#[derive(Clone, ValueEnum)]
enum ReportFormat {
    Json,
    Terminal,
    Html,
    Junit,
}

#[derive(Clone, ValueEnum)]
enum Service {
    Source,
    Target,
}

fn config_path(explicit: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(path) = explicit {
        return Ok(path);
    }
    for name in ["rustshift.yaml", "rustshift.yml", "rustshift.json"] {
        let path = PathBuf::from(name);
        if path.try_exists()? {
            return Ok(path);
        }
    }
    Ok(PathBuf::from("rustshift.yaml"))
}

fn print_json(value: &impl Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    match run(Cli::parse()).await {
        Ok(code) => code,
        Err(error) => {
            eprintln!("Error: {error:#}");
            std::process::ExitCode::from(2)
        }
    }
}

async fn run(cli: Cli) -> Result<std::process::ExitCode> {
    if let Command::Demo { port } = cli.command {
        rustshift::demo::run(port).await?;
        return Ok(std::process::ExitCode::SUCCESS);
    }
    let path = config_path(cli.config)?;
    if matches!(cli.command, Command::Init) {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .with_context(|| format!("creating {}", path.display()))?;
        Config::default().write(&path, file)?;
        return Ok(std::process::ExitCode::SUCCESS);
    }
    let config = Config::load(&path)?;
    match cli.command {
        Command::Init | Command::Demo { .. } => unreachable!(),
        Command::Import { file, output } => {
            let out = output.as_deref().unwrap_or(&config.corpus);
            anyhow::ensure!(
                !out.try_exists()?,
                "Output already exists. Choose another --output file."
            );
            println!("Imported {} cases", rustshift::extras::import(&file, out)?);
        }
        Command::Minimize {
            selection,
            max_trials,
            allow_writes,
        } => print_json(
            &rustshift::extras::minimize(
                &config,
                selection.read(&config).await?,
                max_trials.into(),
                allow_writes,
            )
            .await?,
        )?,
        Command::Scenario { file } => {
            let (matched, result) = rustshift::extras::scenario(&config, &file).await?;
            print_json(&result)?;
            if !matched {
                return Ok(std::process::ExitCode::from(1));
            }
        }
        Command::Shadow {
            port,
            path,
            query,
            sample,
        } => rustshift::shadow::serve(config, port, path, query, sample).await?,
        Command::Generate {
            count,
            seed,
            python,
            generator,
            openapi,
            method,
            path,
            negative,
        } => {
            if count == 0 {
                bail!("count must be positive");
            }
            let mut command = std::process::Command::new(&python);
            command
                .arg(generator)
                .arg("--output")
                .arg(&config.corpus)
                .arg("--count")
                .arg(count.to_string())
                .arg("--seed")
                .arg(seed.to_string());
            if let (Some(openapi), Some(method), Some(path)) = (openapi, method, path) {
                command
                    .arg("--openapi")
                    .arg(openapi)
                    .arg("--method")
                    .arg(method)
                    .arg("--path")
                    .arg(path);
                if negative {
                    command.arg("--negative");
                }
            }
            let status = command
                .status()
                .with_context(|| format!("launching {python}"))?;
            if !status.success() {
                bail!("corpus generator exited with {status}");
            }
        }
        Command::Baseline => println!("Captured {} cases", workflow::baseline(&config).await?),
        Command::Verify => {
            let summary = workflow::verify(&config).await?;
            print_json(&summary)?;
            if summary.passed != summary.total {
                return Ok(std::process::ExitCode::from(1));
            }
        }
        Command::Mismatches { run_id } => {
            print_json(&storage::run_summary(&config.database, run_id).await?.groups)?
        }
        Command::Inspect(selection) => print_json(&selection.read(&config).await?)?,
        Command::Reproduce(selection) => print_json(
            &workflow::reproduce_failure(&config, selection.read(&config).await?).await?,
        )?,
        Command::Benchmark {
            repeats,
            service,
            require_parity,
        } => {
            if repeats == 0 {
                bail!("repeats must be positive");
            }
            let service = service.map(|service| match service {
                Service::Source => "source",
                Service::Target => "target",
            });
            let results = workflow::benchmark(&config, repeats, service).await?;
            print_json(&results)?;
            if require_parity && results.iter().any(|row| row.unexpected_responses > 0) {
                return Ok(std::process::ExitCode::from(1));
            }
        }
        Command::History => print_json(&storage::history(&config.database).await?)?,
        Command::Report { run_id, format } => {
            let summary = storage::run_summary(&config.database, run_id).await?;
            match format {
                ReportFormat::Json => print_json(&summary)?,
                ReportFormat::Terminal => print!("{}", rustshift::report::terminal(&summary)),
                ReportFormat::Html => println!("{}", rustshift::report::html(&summary)),
                ReportFormat::Junit => {
                    println!("{}", storage::junit(&config.database, &summary).await?)
                }
            }
        }
        Command::Mcp => rustshift::mcp::serve(config).await?,
        Command::Ui { port } => ui::serve(config, path, port).await?,
        Command::Replay {
            listen,
            cassette,
            upstream,
            label,
        } => {
            rustshift::replay::serve(&config, listen, &cassette, upstream, label).await?;
        }
        Command::ReplayDiff {
            cassette,
            source_label,
            target_label,
        } => {
            let differences =
                rustshift::replay::diff(&cassette, &source_label, &target_label).await?;
            print_json(&differences)?;
            if !differences.is_empty() {
                return Ok(std::process::ExitCode::from(1));
            }
        }
    }
    Ok(std::process::ExitCode::SUCCESS)
}
