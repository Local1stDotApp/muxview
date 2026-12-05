//! XFiles' Feishu bridge: Claude Code sessions in Herdr, one Feishu topic
//! each. See README.md.

mod bridge;
mod claude_home;
mod config;
mod herdr;
mod lark;
mod router;
mod screens;
mod setup;
mod spike;
mod state;
mod transcript;

use std::fs::File;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use tracing_subscriber::EnvFilter;

const USAGE: &str = "\
usage: feishu-bridge [--config PATH] <command>

commands:
  run     the bridge: Claude Code sessions in Herdr, one Feishu topic each
  setup   create the bridge's Feishu app by scanning a QR code with Feishu,
          and write the config; the person who scans becomes the owner
  grant   a QR code that gives the app what the bridge uses, when the app
          was made before the bridge needed it
  spike   connect to Feishu and answer the owner's messages, to check what
          the bridge relies on; touches no Herdr session

The config defaults to ~/.config/xfiles-feishu-bridge/config.toml.
RUST_LOG sets the log level (default: info).";

#[tokio::main]
async fn main() -> ExitCode {
    use std::io::IsTerminal as _;
    tracing_subscriber::fmt()
        .with_ansi(std::io::stderr().is_terminal())
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("feishu-bridge: {error:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<()> {
    let mut config_path = config::default_path();
    let mut command = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => {
                config_path = PathBuf::from(args.next().context("--config needs a path")?)
            }
            "-h" | "--help" | "help" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ if command.is_none() && !arg.starts_with('-') => command = Some(arg),
            _ => bail!("unexpected argument {arg:?}\n\n{USAGE}"),
        }
    }
    match command.as_deref() {
        Some("run") => {
            let config = config::load(&config_path)?;
            let _lock = single_instance()?;
            bridge::run(config, &config::state_dir()).await
        }
        Some("setup") => setup::run(&config_path).await,
        Some("grant") => setup::grant(&config::load(&config_path)?),
        Some("spike") => {
            let config = config::load(&config_path)?;
            let _lock = single_instance()?;
            spike::run(config).await
        }
        Some(other) => bail!("unknown command {other:?}\n\n{USAGE}"),
        None => bail!("{USAGE}"),
    }
}

/// Feishu is taken to hand each push to only one of an app's connections,
/// so a second bridge could take some of the messages and leave the first
/// one unaware.
fn single_instance() -> Result<File> {
    let dir = config::state_dir();
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join("bridge.lock");
    let file = File::create(&path).with_context(|| format!("opening {}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => {
            bail!(
                "another feishu-bridge is running (lock {} is held)",
                path.display()
            )
        }
        Err(std::fs::TryLockError::Error(error)) => Err(error).context("locking"),
    }
}
