mod fetcher;
mod version;
mod style;
mod repositories;
mod catalog;
mod utils;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Result;
use clap::Parser;
use crate::catalog::{find_catalog};
use crate::fetcher::{fetch_minecraft_versions, WebFetcher};
use crate::repositories::find_repositories;

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    minecraft: Option<String>,

    #[arg(short, long)]
    dir: Option<PathBuf>,

    #[arg(short = 'n', long, visible_alias = "check")]
    dry_run: bool,

    #[arg(short, long)]
    verbose: bool,
}

fn main() -> ExitCode {
    let args: Args = Args::parse();
    println!("args: {:?}", args);
    run(&args);
    ExitCode::SUCCESS
}

fn run(args: &Args) {
    let fetcher = WebFetcher::new();

    let dir = args.dir.clone().unwrap_or_else(|| PathBuf::from("."));
    let known = fetch_minecraft_versions(&fetcher).unwrap_or_else(|error| {
        eprintln!("{} couldn't fetch Minecraft versions: {error:#}\n", style::yellow("warning: "));
        Vec::new()
    });

    let result = bump(args, dir.as_path(), &fetcher, &known);
    todo!()
}

fn bump(args: &Args, dir: &Path, fetcher: &WebFetcher, known: &[String]) -> Result<()> {
    let catalog = find_catalog(dir)?;
    let repositories = find_repositories(dir, &catalog)?;

    let target_version = match args.minecraft.as_ref().map(|v| v.as_str()) {
        Some("latest") => known.first().cloned().ok_or("Latest version of the game is unknown"),
        Some(raw) => {
            let version = raw.to_string();
            if known.contains(&version) { Ok(version) } else { Err("Unknown target version") }
        }
        _ => catalog.resolve_minecraft_version().map(|v| v.to_owned())
            .ok_or("Unable to find project's target version")
    };

    println!("Target version {:?}", target_version);
    println!("Repositories {:?}", repositories);
    todo!()
}