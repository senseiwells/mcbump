mod fetcher;
mod style;
mod repositories;
mod catalog;
mod utils;
mod errors;
mod update;
mod libraries;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{anyhow, Result, Context};
use clap::Parser;
use crate::catalog::{find_catalog};
use crate::errors::{AppError, UserError};
use crate::fetcher::{fetch_minecraft_versions, WebFetcher};
use crate::libraries::MINECRAFT_MODULE;
use crate::repositories::find_repositories;
use crate::update::MinecraftTarget;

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
}

fn bump(args: &Args, dir: &Path, fetcher: &WebFetcher, known: &[String]) -> Result<(), AppError> {
    let catalog_file = find_catalog(dir)?;
    let repositories = find_repositories(dir, &catalog_file.data)?;

    let target_version = match args.minecraft.as_ref().map(|v| v.as_str()) {
        Some("latest") => known.first().cloned().context("unable to fetch latest version")?,
        Some(raw) => {
            let version = raw.to_string();
            if known.contains(&version) { version } else {
                Err(UserError::InvalidArgument(format!("unknown target version '{raw}'")))?
            }
        }
        _ => catalog_file.data.resolve_minecraft_version().map(|v| v.to_owned())
            .ok_or_else(|| UserError::InvalidFile(catalog_file.path.clone(), "unable to find minecraft version".into()))?
    };

    println!("Target version {:?}", target_version);
    println!("Repositories {:?}", repositories);

    for (name, library) in catalog_file.data.libraries.iter() {
        let module = &library.module;
        if module == MINECRAFT_MODULE {
            continue
        }

        let Some(version) = catalog_file.data.resolve(&library.version) else { continue };
        let semver = lenient_semver::parse(version).ok();
        let target = MinecraftTarget::from(&semver, &target_version, known);
        let result = repositories.search_for_library_updates(fetcher, module, &semver, target);
        println!("Update result for {name}, {:?}", result)
    }
    Ok(())
}