mod fetcher;
mod style;
mod repositories;
mod catalog;
mod utils;
mod errors;
mod update;
mod libraries;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Result, Context};
use clap::Parser;
use rayon::prelude::*;
use crate::catalog::{find_catalog, VersionCatalog, VersionCatalogFile, Library, Plugin};
use crate::errors::{AppError, UserError};
use crate::fetcher::{fetch_minecraft_versions, WebFetcher};
use crate::libraries::MINECRAFT_MODULE;
use crate::repositories::{find_repositories, Repositories};
use crate::update::{decide_shared, Conflict, MinecraftTarget, SharedDecision, UpdateResult, UserKind, VersionBump, VersionUser};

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

    if (&args).verbose {
        println!("Running mcbump with args: {:?}", &args);
        println!()
    }

    run(&args)
}

struct BumpReport {
    catalog_path: PathBuf,
    target_version: String,
    repositories: Repositories,
    library_results: Vec<(String, UpdateResult)>,
    plugin_results: Vec<(String, UpdateResult)>,
    bumps: Vec<VersionBump>,
    failed_changes: Vec<VersionBump>,
    conflicts: Vec<Conflict>,
}

struct BumpPlan {
    bumps: Vec<VersionBump>,
    conflicts: Vec<Conflict>,
}

fn run(args: &Args) -> ExitCode {
    let fetcher = WebFetcher::new();

    let dir = args.dir.clone().unwrap_or_else(|| PathBuf::from("."));
    let known = fetch_minecraft_versions(&fetcher).unwrap_or_else(|error| {
        eprintln!("{} couldn't fetch Minecraft versions: {error:#}\n", style::yellow("warning:"));
        Vec::new()
    });

    let report = match bump(args, dir.as_path(), &fetcher, &known) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("{} {error:#}", style::red("error:"));
            return ExitCode::FAILURE
        }
    };

    println!("Target Minecraft version: {}", report.target_version);

    for conflict in &report.conflicts {
        let users: Vec<String> = conflict.users.iter()
            .map(|user: &VersionUser| {
                match &user.result {
                    Some(result) => format!("{user}: {result}"),
                    None => format!("{user}: not checked"),
                }
            })
            .collect();
        eprintln!(
            "{} not bumping {}, conflicts between: {}",
            style::yellow("warning:"), conflict.key, users.join(", ")
        );
    }
    for change in &report.failed_changes {
        eprintln!("{} couldn't write {} to {}", style::yellow("warning:"), change.to, change.key);
    }

    if report.bumps.is_empty() {
        println!("Everything is up to date");
        return ExitCode::SUCCESS
    }


    if args.dry_run {
        println!("Found the following updates for {}", report.catalog_path.display());
    } else {
        println!("Bumping the following for {}", report.catalog_path.display());
    }
    for change in &report.bumps {
        println!("  {}  {} -> {}", change.key, style::dim(&change.from), style::green(&change.to));
    }

    ExitCode::SUCCESS
}

fn bump(args: &Args, dir: &Path, fetcher: &WebFetcher, known: &[String]) -> Result<BumpReport, AppError> {
    let mut catalog_file = find_catalog(dir)?;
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

    let catalog = &catalog_file.data;
    let (library_results, plugin_results): (Vec<_>, Vec<_>) = rayon::join(
        || catalog.libraries.par_iter()
            .filter(|(_, library): &(&_, &Library)| library.module != MINECRAFT_MODULE)
            .filter(|(_, library): &(&_, &Library)| !catalog.is_pinned(&library.version))
            .filter_map(|(name, library): (&String, &Library)| {
                let rawver = catalog.resolve(&library.version)?;
                let semver = lenient_semver::parse(rawver).ok();
                let target = MinecraftTarget::from(&library.module, &semver, rawver, &target_version, known);
                let result = repositories.search_for_library_updates(fetcher, &library.module, &semver, target);
                Some((name.clone(), result))
            })
            .collect(),
        || catalog.plugins.par_iter()
            .filter(|(_, plugin): &(&_, &Plugin)| !catalog.is_pinned(&plugin.version))
            .filter_map(|(name, plugin): (&String, &Plugin)| {
                let semver = lenient_semver::parse(catalog.resolve(&plugin.version)?).ok();
                let result = repositories.search_for_plugin_updates(fetcher, &plugin.id, &semver, MinecraftTarget::None);
                Some((name.clone(), result))
            })
            .collect(),
    );

    let libraries = library_results.iter().map(|(name, result)| ((UserKind::Library, name.as_str()), result));
    let plugins = plugin_results.iter().map(|(name, result)| ((UserKind::Plugin, name.as_str()), result));
    let by_user: HashMap<(UserKind, &str), &UpdateResult> = libraries.chain(plugins).collect();
    let plan = plan_changes(catalog, &by_user);
    let (changes, failed_changes) = apply_changes(&mut catalog_file, plan.bumps, args.dry_run)?;

    Ok(BumpReport {
        catalog_path: catalog_file.path,
        target_version,
        repositories,
        library_results,
        plugin_results,
        bumps: changes,
        failed_changes,
        conflicts: plan.conflicts,
    })
}

fn plan_changes(catalog: &VersionCatalog, results: &HashMap<(UserKind, &str), &UpdateResult>) -> BumpPlan {
    let libraries = catalog.libraries.iter()
        .map(|(name, library)| (UserKind::Library, name, &library.version));
    let plugins = catalog.plugins.iter()
        .map(|(name, plugin)| (UserKind::Plugin, name, &plugin.version));

    let mut users: BTreeMap<&str, Vec<VersionUser>> = BTreeMap::new();
    for (kind, name, version) in libraries.chain(plugins) {
        let Some(key) = version.reference() else { continue };
        if catalog.is_pinned(version) {
            continue
        }
        users.entry(key).or_default().push(VersionUser {
            name: name.clone(),
            kind,
            result: results.get(&(kind, name.as_str())).map(|result| (*result).clone()),
        });
    }

    let mut plan = BumpPlan { bumps: Vec::new(), conflicts: Vec::new() };
    for (key, entries) in users {
        let entry_results: Vec<_> = entries.iter().map(|user| user.result.as_ref()).collect();
        match decide_shared(&entry_results) {
            SharedDecision::Unchanged => {}
            SharedDecision::Bump(to) => {
                let Some(from) = catalog.versions.get(key) else { continue };
                plan.bumps.push(VersionBump::new(key.to_string(), from.clone(), to));
            }
            SharedDecision::Conflict => {
                plan.conflicts.push(Conflict { key: key.to_string(), users: entries });
            }
        }
    }
    plan
}

fn apply_changes(
    catalog_file: &mut VersionCatalogFile,
    changes: Vec<VersionBump>,
    dry_run: bool
) -> Result<(Vec<VersionBump>, Vec<VersionBump>)> {
    let (applied, failed): (Vec<_>, Vec<_>) = changes.into_iter()
        .partition(|change| catalog_file.set_version(&change.key, &change.to));

    if !dry_run && !applied.is_empty() {
        catalog_file.save()?;
    }
    Ok((applied, failed))
}
