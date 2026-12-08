//! `forkast`: command line front end of `forkast-engine`.

mod fail_on;
mod render;

use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use fail_on::Rules;
use forkast_engine::{
    host_version, replay_recording, replay_with, ContractId, DataLakeSource, FileSource, Hash,
    HistorySource, Progress, ReplayPlan, Report, RpcSource, SettingsOverride, DEFAULT_MAX_TXS,
    SUPPORTED_PROTOCOLS,
};
use indicatif::{ProgressBar, ProgressStyle};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Exit status when a `--fail-on` rule is broken. Errors exit with 2.
const THRESHOLD: u8 = 1;
const FAILURE: u8 = 2;

#[derive(Parser)]
#[command(
    name = "forkast",
    version,
    about = "Replay Soroban traffic against another protocol or network settings. Read-only."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Replay the traffic of one or more contracts over a ledger range.
    Replay(ReplayArgs),
    /// Replay specific transactions.
    Tx(TxArgs),
    /// Show built-in configuration.
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
}

#[derive(Subcommand)]
enum ConfigCommand {
    /// List the protocols this build can execute.
    Targets,
}

#[derive(Args)]
struct ReplayArgs {
    /// Contract ID (C...). Repeat or separate with commas.
    #[arg(long = "contract", required = true, value_delimiter = ',')]
    contracts: Vec<String>,
    /// First ledger.
    #[arg(long, requires = "to", conflicts_with = "last")]
    from: Option<u32>,
    /// Last ledger.
    #[arg(long, requires = "from")]
    to: Option<u32>,
    /// Replay the most recent N ledgers instead of --from/--to.
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
    last: Option<u32>,
    #[command(flatten)]
    common: Common,
}

#[derive(Args)]
struct TxArgs {
    /// Transaction hashes (hex).
    #[arg(required = true)]
    hashes: Vec<String>,
    #[command(flatten)]
    common: Common,
}

#[derive(Clone, Copy, ValueEnum)]
enum SourceKind {
    Rpc,
    Datalake,
    File,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Table,
    Json,
    Markdown,
}

#[derive(Args)]
struct Common {
    /// Where ledger history comes from.
    #[arg(long, value_enum, default_value = "rpc")]
    source: SourceKind,
    /// Stellar RPC endpoint (rpc and datalake sources).
    #[arg(long, env = "STELLAR_RPC_URL", hide_env_values = true)]
    rpc_url: Option<String>,
    /// Galexie data lake URL or directory (datalake source).
    #[arg(long, env = "FORKAST_DATALAKE_URL", hide_env_values = true)]
    datalake_url: Option<String>,
    /// Replay bundle written by --record (file source).
    #[arg(long)]
    file: Option<PathBuf>,
    /// "next" (the newest linked host) or a protocol number.
    #[arg(long, default_value = "next")]
    target: String,
    /// JSON file with network settings changes for the target run.
    #[arg(long)]
    settings_override: Option<PathBuf>,
    /// Stop selecting after this many transactions.
    #[arg(long, default_value_t = DEFAULT_MAX_TXS)]
    max_txs: usize,
    /// What to print on stdout.
    #[arg(long, value_enum, default_value = "table")]
    format: Format,
    /// Also write the JSON report here.
    #[arg(long)]
    out: Option<PathBuf>,
    /// Also write the Markdown report here.
    #[arg(long)]
    markdown_out: Option<PathBuf>,
    /// Write a bundle that replays this run offline.
    #[arg(long)]
    record: Option<PathBuf>,
    /// Exit 1 when a rule is broken, e.g. "fee:+20%,new-failure".
    #[arg(long)]
    fail_on: Option<Rules>,
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("FORKAST_LOG")
                .unwrap_or_else(|_| "forkast=warn".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::from(FAILURE)
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Command::Config {
            command: ConfigCommand::Targets,
        } => {
            println!("PROTOCOL  SOROBAN-ENV-HOST");
            let newest = SUPPORTED_PROTOCOLS.iter().max().copied().unwrap_or(0);
            for protocol in SUPPORTED_PROTOCOLS {
                let note = if protocol == newest { "  (next)" } else { "" };
                let version = host_version(protocol).unwrap_or("?");
                println!("{protocol:<10}{version}{note}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Replay(args) => {
            let contracts = args
                .contracts
                .iter()
                .map(|c| {
                    c.trim()
                        .parse::<ContractId>()
                        .ok()
                        .with_context(|| format!("invalid contract ID {c:?}"))
                })
                .collect::<Result<Vec<_>>>()?;
            let ledgers = match (args.from, args.to, args.last) {
                (Some(from), Some(to), None) => Some((from, to)),
                (None, None, Some(_)) => None,
                // A bundle already knows its own range.
                (None, None, None) if matches!(args.common.source, SourceKind::File) => None,
                _ => bail!("give --from and --to, or --last"),
            };
            let plan = ReplayPlan {
                contracts,
                ledgers: ledgers.map(|(from, to)| from..=to),
                ..ReplayPlan::default()
            };
            execute(plan, args.last, args.common)
        }
        Command::Tx(args) => {
            let tx_hashes = args
                .hashes
                .iter()
                .map(|h| {
                    h.parse::<Hash>()
                        .ok()
                        .with_context(|| format!("invalid transaction hash {h:?}"))
                })
                .collect::<Result<Vec<_>>>()?;
            let plan = ReplayPlan {
                tx_hashes,
                ..ReplayPlan::default()
            };
            execute(plan, None, args.common)
        }
    }
}

fn target_protocol(text: &str) -> Result<Option<u32>> {
    if text == "next" {
        return Ok(None);
    }
    let protocol: u32 = text
        .parse()
        .ok()
        .with_context(|| format!("--target must be \"next\" or a protocol number, got {text:?}"))?;
    if host_version(protocol).is_none() {
        bail!("protocol {protocol} is not supported; see `forkast config targets`");
    }
    Ok(Some(protocol))
}

fn read_override(path: &Path) -> Result<SettingsOverride> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    serde_json::from_str(&text)
        .with_context(|| format!("invalid settings override {}", path.display()))
}

fn rpc_source(url: Option<&String>) -> Result<RpcSource> {
    let url = url
        .filter(|u| !u.trim().is_empty())
        .context("set --rpc-url or STELLAR_RPC_URL")?;
    Ok(RpcSource::new(url.trim()))
}

fn execute(mut plan: ReplayPlan, last: Option<u32>, args: Common) -> Result<ExitCode> {
    plan.target_protocol = target_protocol(&args.target)?;
    plan.max_txs = args.max_txs;
    if let Some(path) = &args.settings_override {
        plan.settings_override = read_override(path)?;
    }

    let source: Box<dyn HistorySource> = match args.source {
        SourceKind::Rpc => {
            let rpc = rpc_source(args.rpc_url.as_ref())?;
            if let Some(count) = last {
                let latest = rpc.latest_ledger()?;
                plan.ledgers = Some(latest.saturating_sub(count - 1).max(1)..=latest);
            }
            Box::new(rpc)
        }
        SourceKind::Datalake => {
            if last.is_some() {
                bail!("--last needs the rpc source");
            }
            let base = args
                .datalake_url
                .as_ref()
                .context("set --datalake-url or FORKAST_DATALAKE_URL")?;
            Box::new(DataLakeSource::new(
                base,
                rpc_source(args.rpc_url.as_ref())?,
            ))
        }
        SourceKind::File => {
            if last.is_some() {
                bail!("--last needs the rpc source");
            }
            let path = args.file.as_ref().context("set --file")?;
            let file = FileSource::open(path)?;
            if plan.ledgers.is_none() && plan.tx_hashes.is_empty() {
                let (from, to) = file.range().context("the bundle has no ledgers")?;
                plan.ledgers = Some(from..=to);
            }
            Box::new(file)
        }
    };

    let report = replay_reporting(&plan, source.as_ref(), args.record.as_deref())?;

    let json = serde_json::to_string_pretty(&report)?;
    if let Some(path) = &args.out {
        write(path, &json)?;
    }
    if let Some(path) = &args.markdown_out {
        write(path, &render::markdown(&report))?;
    }
    match args.format {
        Format::Table => print!("{}", render::table(&report)),
        Format::Json => println!("{json}"),
        Format::Markdown => print!("{}", render::markdown(&report)),
    }

    let violations = args.fail_on.unwrap_or_default().violations(&report);
    for violation in &violations {
        eprintln!("fail-on {violation}");
    }
    Ok(if violations.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(THRESHOLD)
    })
}

fn write(path: &Path, contents: &str) -> Result<()> {
    std::fs::write(path, contents).with_context(|| format!("cannot write {}", path.display()))
}

fn replay_reporting(
    plan: &ReplayPlan,
    source: &dyn HistorySource,
    record: Option<&Path>,
) -> Result<Report> {
    let bar = ProgressBar::new(0);
    bar.set_style(ProgressStyle::with_template(
        "{msg:<10} {wide_bar} {pos}/{len}",
    )?);
    let mut progress = |event: Progress| {
        let (message, done, total) = match event {
            Progress::Scanned { done, total } => ("scanning", done as u64, total as u64),
            Progress::Replayed { done, total } => ("replaying", done as u64, total as u64),
        };
        bar.set_message(message);
        bar.set_length(total);
        bar.set_position(done);
    };
    tracing::debug!(ledgers = ?plan.ledgers, "starting replay");
    let report = match record {
        Some(path) => {
            let (report, bundle) = replay_recording(plan, source, &mut progress)?;
            write(path, &serde_json::to_string(&bundle)?)?;
            report
        }
        None => replay_with(plan, source, &mut progress)?,
    };
    bar.finish_and_clear();
    Ok(report)
}
