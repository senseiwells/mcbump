mod fetcher;
mod style;
mod repositories;
mod catalog;
mod utils;
mod errors;
mod update;
mod libraries;
mod wrapper;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Result, Context, anyhow};
use clap::Parser;
use rayon::prelude::*;
use crate::catalog::{find_catalog, CatalogVersion, VersionCatalog, VersionCatalogFile, Library, Plugin};
use crate::errors::{AppError, UserError};
use crate::fetcher::{fetch_latest_gradle_version, fetch_minecraft_versions, WebFetcher};
use crate::libraries::{parse_library_version, FABRIC_KOTLIN_MODULE, KOTLIN_KEY, MINECRAFT_MODULE};
use crate::repositories::{find_repositories, Repositories};
use crate::update::{decide_shared, Conflict, MinecraftTarget, SharedDecision, UncheckedVersion, UpdateResult, UserKind, VersionUser, VersionBump};
use crate::wrapper::{find_wrapper, regenerate_wrapper_files, WrapperFile};

/// Automatically bump dependencies for your Minecraft projects!
#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    /// The target Minecraft version, use "latest" for the latest version,
    /// any valid Minecraft version (e.g. "26.4"), or leave blank to use the
    /// project's current version
    minecraft: Option<String>,

    /// The directory of your Minecraft project, defaults to the working directory
    #[arg(short, long)]
    dir: Option<PathBuf>,

    /// Whether to do a dry run, dry runs do not write to disk
    #[arg(short = 'n', long, visible_alias = "check")]
    dry_run: bool,

    /// Outputs additional logs
    #[arg(short, long)]
    verbose: bool,

    /// Don't bump or regenerate the Gradle wrapper
    #[arg(long)]
    skip_wrapper: bool,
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
    bumps: Vec<VersionBump>,
    failed_changes: Vec<VersionBump>,
    conflicts: Vec<Conflict>,
    unchecked: Vec<UncheckedVersion>,
    up_to_date: Vec<String>,
    pinned: Vec<String>,
    versions: BTreeMap<String, String>,
    wrapper: Option<WrapperReport>,
}

struct WrapperReport {
    path: PathBuf,
    from: String,
    result: Result<Option<String>>,
}

struct BumpPlan {
    bumps: Vec<VersionBump>,
    conflicts: Vec<Conflict>,
    unchecked: Vec<UncheckedVersion>,
    up_to_date: Vec<String>,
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

    println!("Target Minecraft version: {}", style::bold(&style::cyan(report.target_version.as_str())));
    if args.dry_run {
        println!("{}", style::dim("Dry run: no changes will be written"))
    }
    println!();

    if let Some(wrapper) = &report.wrapper  {
        println!("Bumping {}", style::bold(&wrapper.path.display().to_string()));
        let status = match &wrapper.result {
            Ok(Some(to)) => format!("-> {}", style::green(to)),
            Ok(None) => style::cyan("up to date"),
            Err(error) => style::yellow(&format!("couldn't bump: {error:#}")),
        };
        println!("  gradle  {}  {status}", style::dim(&wrapper.from));

        if !args.dry_run && matches!(&wrapper.result, Ok(Some(_))) {
            println!("{}", style::dim("Regenerating wrapper jar and scripts"));
            if let Err(error) = regenerate_wrapper_files(&dir, !args.verbose) {
                eprintln!("{} {error:#}", style::red("error:"));
                return ExitCode::FAILURE
            }
        }
        println!()
    }

    if args.verbose {
        let mut libs = report.repositories.libs.iter().cloned().collect::<Vec<_>>();
        libs.sort();
        let mut plugins = report.repositories.plugins.iter().cloned().collect::<Vec<_>>();
        plugins.sort();
        println!(
            "Searching for libraries at {{{}}}, and plugins at {{{}}}",
            libs.join(", "), plugins.join(", ")
        );
        println!();
    }

    println!("Bumping {}", style::bold(&report.catalog_path.display().to_string()));

    let current = |key: &str| report.versions.get(key).map_or("", String::as_str);
    let mut rows: Vec<(&str, &str, String)> = Vec::new();
    for change in &report.bumps {
        rows.push((&change.key, &change.from, format!("-> {}", style::green(&change.to))));
    }
    for change in &report.failed_changes {
        rows.push((&change.key, &change.from, style::red(&format!("couldn't write {}", change.to))));
    }
    for conflict in &report.conflicts {
        let status = format!("conflict: {}", describe_users(&conflict.key, &conflict.users));
        rows.push((&conflict.key, current(&conflict.key), style::yellow(&status)));
    }
    for unchecked in &report.unchecked {
        let status = format!("couldn't check: {}", describe_users(&unchecked.key, &unchecked.users));
        rows.push((&unchecked.key, current(&unchecked.key), style::yellow(&status)));
    }
    for key in &report.pinned {
        rows.push((key, current(key), style::dim("pinned")));
    }
    for key in &report.up_to_date {
        rows.push((key, current(key), style::cyan("up to date")));
    }

    let key_width = rows.iter().map(|(key, ..)| key.len()).max().unwrap_or(0);
    let version_width = rows.iter().map(|(_, version, _)| version.len()).max().unwrap_or(0);
    for (key, version, status) in &rows {
        println!("  {key:key_width$}  {}  {status}", style::dim(&format!("{version:version_width$}")));
    }

    println!(
        "{} bumps, {} up to date, {} pinned, {} unchecked, and {} conflicts",
        report.bumps.len(), report.up_to_date.len(), report.pinned.len(),
        report.unchecked.len(), report.conflicts.len()
    );

    ExitCode::SUCCESS
}

fn bump(args: &Args, dir: &Path, fetcher: &WebFetcher, known: &[String]) -> Result<BumpReport, AppError> {
    let mut catalog_file = find_catalog(dir)?;
    let repositories = find_repositories(dir, &catalog_file.data)?;
    let wrapper_file = if args.skip_wrapper { None } else { find_wrapper(dir)? };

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

    let kotlin_derived = fabric_kotlin_key(catalog).is_some();
    let is_searched = |version: &CatalogVersion| {
        !catalog.is_pinned(version) && !(kotlin_derived && version.reference() == Some(KOTLIN_KEY))
    };

    let (library_results, plugin_results): (Vec<_>, Vec<_>) = rayon::join(
        || catalog.libraries.par_iter()
            .filter(|(_, library): &(&_, &Library)| library.module != MINECRAFT_MODULE)
            .filter(|(_, library): &(&_, &Library)| is_searched(&library.version))
            .filter_map(|(name, library): (&String, &Library)| {
                let semver = parse_library_version(&library.module, catalog.resolve(&library.version)?);
                let Some(target) = MinecraftTarget::from(&library.module, &semver, &target_version, known) else {
                    return Some((name.clone(), UpdateResult::Failed))
                };
                let result = repositories.search_for_library_updates(fetcher, &library.module, &semver, target);
                Some((name.clone(), result))
            })
            .collect(),
        || catalog.plugins.par_iter()
            .filter(|(_, plugin): &(&_, &Plugin)| is_searched(&plugin.version))
            .filter_map(|(name, plugin): (&String, &Plugin)| {
                let semver = lenient_semver::parse(catalog.resolve(&plugin.version)?).ok();
                let result = repositories.search_for_plugin_updates(fetcher, &plugin.id, &semver, MinecraftTarget::None);
                Some((name.clone(), result))
            })
            .collect(),
    );

    let mut pinned: Vec<String> = catalog.pinned_versions.iter().cloned().collect();
    pinned.sort();

    let libraries = library_results.iter()
        .map(|(name, result)| ((UserKind::Library, name.as_str()), result));
    let plugins = plugin_results.iter()
        .map(|(name, result)| ((UserKind::Plugin, name.as_str()), result));
    let by_user: HashMap<(UserKind, &str), &UpdateResult> = libraries.chain(plugins).collect();
    let plan = plan_changes(catalog, &by_user, &target_version);
    let (changes, failed_changes) = apply_changes(&mut catalog_file, plan.bumps, args.dry_run)?;
    let wrapper = wrapper_file.map(|wrapper| bump_wrapper(wrapper, fetcher, args.dry_run));

    Ok(BumpReport {
        catalog_path: catalog_file.path,
        target_version,
        repositories,
        bumps: changes,
        failed_changes,
        conflicts: plan.conflicts,
        unchecked: plan.unchecked,
        up_to_date: plan.up_to_date,
        pinned,
        versions: catalog_file.data.versions,
        wrapper,
    })
}

fn bump_wrapper(mut wrapper: WrapperFile, fetcher: &WebFetcher, dry_run: bool) -> WrapperReport {
    let from = wrapper.version.clone();
    let result = update_wrapper(&mut wrapper, fetcher, dry_run);
    WrapperReport { path: wrapper.path, from, result }
}

fn update_wrapper(wrapper: &mut WrapperFile, fetcher: &WebFetcher, dry_run: bool) -> Result<Option<String>> {
    let latest = fetch_latest_gradle_version(fetcher)?;
    let (Ok(current_version), Ok(latest_version)) = (lenient_semver::parse(&wrapper.version), lenient_semver::parse(&latest)) else {
        return Err(anyhow!("unable to compare {} with {latest}", wrapper.version));
    };
    if latest_version <= current_version {
        return Ok(None)
    }

    wrapper.set_version(&latest);
    if !dry_run {
        wrapper.save()?;
    }
    Ok(Some(latest))
}

fn plan_changes(
    catalog: &VersionCatalog,
    results: &HashMap<(UserKind, &str), &UpdateResult>,
    target_version: &str
) -> BumpPlan {
    let fabric_kotlin_key = fabric_kotlin_key(catalog);
    let minecraft_key = catalog.minecraft_version_key();
    let libraries = catalog.libraries.iter()
        .map(|(name, library)| (UserKind::Library, name, &library.version));
    let plugins = catalog.plugins.iter()
        .map(|(name, plugin)| (UserKind::Plugin, name, &plugin.version));

    let mut users: BTreeMap<&str, Vec<VersionUser>> = BTreeMap::new();
    for (kind, name, version) in libraries.chain(plugins) {
        let Some(key) = version.reference() else { continue };
        if catalog.is_pinned(version) || (fabric_kotlin_key.is_some() && key == KOTLIN_KEY) {
            continue
        }
        if minecraft_key == Some(key) {
            continue
        }
        users.entry(key).or_default().push(VersionUser {
            name: name.clone(),
            kind,
            result: results.get(&(kind, name.as_str())).map(|result| (*result).clone()),
        });
    }

    let mut plan = BumpPlan { bumps: Vec::new(), conflicts: Vec::new(), unchecked: Vec::new(), up_to_date: Vec::new() };
    for (key, entries) in users {
        let entry_results: Vec<_> = entries.iter().map(|user| user.result.as_ref()).collect();
        match decide_shared(&entry_results) {
            SharedDecision::UpToDate => plan.up_to_date.push(key.to_string()),
            SharedDecision::Unchecked => {
                plan.unchecked.push(UncheckedVersion { key: key.to_string(), users: entries });
            }
            SharedDecision::Bump(to) => {
                let Some(from) = catalog.versions.get(key) else { continue };
                plan.bumps.push(VersionBump::new(key.to_string(), from.clone(), to));
            }
            SharedDecision::Conflict => {
                plan.conflicts.push(Conflict { key: key.to_string(), users: entries });
            }
        }
    }

    if let Some(key) = minecraft_key {
        if let Some(current) = catalog.versions.get(key).filter(|current| *current != target_version) {
            insert_sorted(&mut plan.bumps, VersionBump::new(key.to_string(), current.clone(), target_version.to_string()));
        }
    }

    // Kotlin is a special case where we just derive the kotlin version
    // from the fabric language kotlin version
    if let Some(fabric_kotlin_key) = fabric_kotlin_key {
        let fabric_kotlin = plan.bumps.iter()
            .find(|bump| bump.key == fabric_kotlin_key)
            .map(|bump| bump.to.as_str())
            .or_else(|| catalog.versions.get(fabric_kotlin_key).map(String::as_str));
        let kotlin = fabric_kotlin.and_then(kotlin_version_of);
        let current = catalog.versions.get(KOTLIN_KEY);
        if let (Some(kotlin), Some(current)) = (kotlin, current) {
            if kotlin != current {
                let bump = VersionBump::new(KOTLIN_KEY.to_string(), current.clone(), kotlin.to_string());
                insert_sorted(&mut plan.bumps, bump);
            }
        }
    }
    plan
}

fn describe_users(key: &str, users: &[VersionUser]) -> String {
    fn result(user: &VersionUser) -> String {
        match &user.result {
            Some(result) => result.to_string(),
            None => "not checked".to_string(),
        }
    }

    if let [user] = users {
        if user.kind == UserKind::Library && user.name == key {
            return result(user)
        }
    }
    let described: Vec<String> = users.iter()
        .map(|user| format!("{user}: {}", result(user)))
        .collect();
    described.join(", ")
}

fn insert_sorted(bumps: &mut Vec<VersionBump>, bump: VersionBump) {
    let index = bumps.partition_point(|existing| existing.key < bump.key);
    bumps.insert(index, bump);
}

fn fabric_kotlin_key(catalog: &VersionCatalog) -> Option<&str> {
    if !catalog.versions.contains_key(KOTLIN_KEY) || catalog.pinned_versions.contains(KOTLIN_KEY) {
        return None
    }
    let key = catalog.libraries.values()
        .find(|library| library.module == FABRIC_KOTLIN_MODULE)?
        .version.reference()?;
    kotlin_version_of(catalog.versions.get(key)?)?;
    Some(key)
}

fn kotlin_version_of(fabric_kotlin: &str) -> Option<&str> {
    fabric_kotlin.split_once("+kotlin.").map(|(_, kotlin)| kotlin)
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
