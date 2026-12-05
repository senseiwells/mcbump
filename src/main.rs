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

use anyhow::{Result, Context};
use clap::Parser;
use rayon::prelude::*;
use crate::catalog::{find_catalog, Library};
use crate::errors::{AppError, UserError};
use crate::fetcher::{fetch_minecraft_versions, WebFetcher};
use crate::libraries::MINECRAFT_MODULE;
use crate::repositories::find_repositories;
use crate::update::{MinecraftTarget, UpdateResult};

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

    let results: Vec<(&String, UpdateResult)> = catalog_file.data.libraries.par_iter()
        .filter(|(_, library): &(_, &Library)| library.module != MINECRAFT_MODULE)
        .filter(|(_, library): &(_, &Library)| !catalog_file.data.is_pinned(&library.version))
        .filter_map(|(name, library): (&String, &Library)| {
            let version = catalog_file.data.resolve(&library.version)?;
            let semver = lenient_semver::parse(version).ok();
            let target = MinecraftTarget::from(&semver, &target_version, known);
            let result = repositories.search_for_library_updates(fetcher, &library.module, &semver, target);
            Some((name, result))
        })
        .collect();

    for (name, result) in results {
        println!("Update result for {name}, {:?}", result)
    }
    Ok(())
}