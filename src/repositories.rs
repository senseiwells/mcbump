use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;
use anyhow::{Result};
use ignore::WalkBuilder;
use regex::Regex;
use semver::Version;
use serde::Deserialize;
use crate::catalog::VersionCatalog;
use crate::errors::AppError;
use crate::fetcher::WebFetcher;
use crate::libraries::{extract_library_minecraft_version, extract_minecraft_version};
use crate::update::{MinecraftTarget, UpdateResult};
use crate::utils::{find_blocks, strip_comments};

const CENTRAL_MAVEN: &str = "https://repo.maven.apache.org/maven2/";
const GOOGLE_MAVEN: &str = "https://dl.google.com/dl/android/maven2/";
const GRADLE_PLUGIN_MAVEN: &str = "https://plugins.gradle.org/m2/";
const FABRIC_MAVEN: &str = "https://maven.fabricmc.net/";
const CC_MAVEN: &str = "https://maven.casualchampionships.net/snapshots/";

const FABRIC_LOOM_PLUGIN_ID: &str = "net.fabricmc.fabric-loom";
const JOYSTICK_PLUGIN_ID: &str = "net.casualchampionships.joystick";

static HTTP_REGEX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"["'](https?://[^"'$]+)["']"#).unwrap());

#[derive(Debug)]
pub struct Repositories {
    libs: HashSet<String>,
    plugins: HashSet<String>
}

#[derive(Deserialize)]
struct MavenMetadata {
    versioning: Versioning,
}

#[derive(Deserialize)]
struct Versioning {
    #[serde(default, rename = "versions")]
    version_list: VersionList,
}

#[derive(Default, Deserialize)]
struct VersionList {
    #[serde(default, rename = "version")]
    entries: Vec<String>,
}

impl Repositories {
    fn new(libs: HashSet<String>, plugins: HashSet<String>) -> Repositories {
        Self { libs, plugins }
    }

    pub fn search_for_library_updates(
        &self,
        fetcher: &WebFetcher,
        module: &str,
        current_version: &Option<Version>,
        target: MinecraftTarget
    ) -> UpdateResult {
        let Some((group, artifact)) = module.split_once(':') else { return UpdateResult::Failed };
        Self::search_for_updates(fetcher, &self.libs, group, artifact, current_version, target)
    }

    pub fn search_for_plugin_updates(
        &self,
        fetcher: &WebFetcher,
        id: &str,
        current_version: &Option<Version>,
        target: MinecraftTarget
    ) -> UpdateResult {
        let marker = format!("{id}.gradle.plugin");
        Self::search_for_updates(fetcher, &self.plugins, id, &marker, current_version, target)
    }

    fn search_for_updates(
        fetcher: &WebFetcher,
        mavens: &HashSet<String>,
        group: &str,
        artifact: &str,
        current_version: &Option<Version>,
        target: MinecraftTarget
    ) -> UpdateResult {
        let path = format!("{}/{artifact}", group.replace('.', "/"));
        let module = format!("{group}:{artifact}");

        // TODO: This is pretty slow atm
        //   - We can parallelize it
        //   - We can short circuit if we're confident we've reached a solution
        //   - We can "guess" the mavens of specific modules,
        //     e.g. net.fabric modules probably live on the fabric maven
        let mut result = UpdateResult::Failed;
        for maven in mavens.iter() {
            let Some(metadata) = Self::fetch_from_maven(fetcher, maven, &path) else { continue; };
            let mut parsed: Vec<(Version, String)> = metadata.versioning.version_list.entries.into_iter()
                .filter_map(|raw| lenient_semver::parse(&raw).ok().map(|v| (v, raw)))
                .collect();
            parsed.sort_by(|a, b| a.0.cmp(&b.0).reverse());

            for (version, raw) in parsed {
                if let Some(current) = current_version {
                    if current >= &version {
                        result = result.or(UpdateResult::UpToDate);
                        break
                    }
                }

                if let MinecraftTarget::Version(ref target_mc_version) = target {
                    let sanitized = extract_library_minecraft_version(&module, &version, &raw);
                    if sanitized.is_none() {
                        result = result.or(UpdateResult::PotentialUpdate(version, raw));
                        continue
                    }
                    
                    if !MinecraftTarget::is_loosely_compatible(sanitized.unwrap(), target_mc_version) {
                        continue
                    }
                }
                result = result.or(UpdateResult::Update(version, raw));
                break
            }
        }

        result
    }

    fn fetch_from_maven(fetcher: &WebFetcher, maven: &str, module: &str) -> Option<MavenMetadata> {
        let url = format!("{maven}{module}/maven-metadata.xml");
        let fetched = fetcher.get(&url);
        if let Ok(Some(metadata)) = fetched {
            return quick_xml::de::from_str::<MavenMetadata>(&metadata).ok();
        }
        None
    }
}

fn find_repositories_in(path: &Path, libs: &mut HashSet<String>, plugins: &mut HashSet<String>) {
    let Ok(build_file) = fs::read_to_string(path) else { return };
    let build_file = strip_comments(&build_file);

    for block in find_blocks(&build_file, "repositories") {
        if block.is_inside("publishing") {
            continue;
        }
        let found = parse_repositories(block.contents);
        if block.is_inside("pluginManagement") || block.is_inside("buildscript") {
            plugins.extend(found)
        } else {
            libs.extend(found)
        }
    }
}

fn parse_repositories(content: &str) -> Vec<String> {
    let mut repositories: Vec<String> = Vec::new();
    if content.contains("mavenCentral()") {
        repositories.push(CENTRAL_MAVEN.to_string())
    }
    if content.contains("google()") {
        repositories.push(GOOGLE_MAVEN.to_string())
    }
    if content.contains("gradlePluginPortal()") {
        repositories.push(GRADLE_PLUGIN_MAVEN.to_string())
    }

    // This is very coarse...
    for maven in HTTP_REGEX.captures_iter(content) {
        let url = maven.get(1).unwrap().as_str();
        let normalized = if url.ends_with('/') { url.to_string() } else { format!("{url}/") };
        repositories.push(normalized)
    }

    repositories
}

pub fn find_repositories(dir: &Path, catalog: &VersionCatalog) -> Result<Repositories, AppError> {
    let mut libs: HashSet<String> = HashSet::new();
    let mut plugins: HashSet<String> = HashSet::new();

    let walker = WalkBuilder::new(dir)
        .require_git(false)
        .filter_entry(|entry| entry.file_name() != "build")
        .build();
    for entry in walker.filter_map(Result::ok) {
        let is_file = entry.file_type().is_some_and(|t| t.is_file());
        if is_file && entry.file_name().to_string_lossy().ends_with(".gradle.kts") {
            find_repositories_in(entry.path(), &mut libs, &mut plugins)
        }
    }

    if plugins.is_empty() {
        plugins.insert(GRADLE_PLUGIN_MAVEN.to_string());
    }

    if catalog.contains_plugin(FABRIC_LOOM_PLUGIN_ID) {
        libs.insert(FABRIC_MAVEN.to_string());
    }
    if catalog.contains_plugin(JOYSTICK_PLUGIN_ID) {
        libs.insert(CC_MAVEN.to_string());
    }

    Ok(Repositories::new(libs, plugins))
}