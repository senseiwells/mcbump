use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;
use anyhow::{Result, Context, anyhow};
use glob::glob;
use regex::Regex;
use semver::Version;
use serde::Deserialize;
use crate::catalog::VersionCatalog;
use crate::errors::AppError;
use crate::fetcher::WebFetcher;
use crate::update::{MinecraftTarget, UpdateResult};
use crate::utils::block_contents;

const CENTRAL_MAVEN: &str = "https://repo.maven.apache.org/maven2/";
const GOOGLE_MAVEN: &str = "https://dl.google.com/dl/android/maven2/";
const GRADLE_PLUGIN_MAVEN: &str = "https://plugins.gradle.org/m2/";
const FABRIC_MAVEN: &str = "https://maven.fabricmc.net/net";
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
        let normalized = module.replace('.', "/").replace(':', "/");
        
        let mut result = UpdateResult::Failed;
        for maven in self.libs.iter() {
            let Some(metadata) = Self::fetch_from_maven(fetcher, maven, &normalized) else { continue; };
            let mut parsed: Vec<(String, Version)> = metadata.versioning.version_list.entries.into_iter()
                .filter_map(|raw| lenient_semver::parse(&raw).ok().map(|v| (raw, v)))
                .collect();
            parsed.sort_by(|a, b| a.0.cmp(&b.0).reverse());

            for (raw, version) in parsed {
                if let Some(current) = current_version {
                    if current >= &version {
                        result = result.or(UpdateResult::UpToDate);
                        break
                    }
                }

                if let MinecraftTarget::Version(ref mc) = target {
                    if !version.build.contains(mc) {
                        result = result.or(UpdateResult::PotentialUpdate(version, raw));
                        continue
                    }
                }
                result = result.or(UpdateResult::Update(version, raw));
                break
            }
        }

        result
    }

    pub fn search_plugin(&self, id: &str, version: &str) {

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

fn find_repositories_in(path: &Path) -> Vec<String> {
    let Ok(build_file) = fs::read_to_string(path) else { return vec![] };
    let Some(content) = block_contents(&build_file, "repositories") else { return vec![] };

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
    let current = dir.join("**/*.gradle.kts");
    let pattern = current.to_str().context("failed to convert path to glob pattern")?;

    let mut libs: HashSet<String> = HashSet::new();
    let mut plugins: HashSet<String> = HashSet::new();
    let glob = glob(pattern).context("failed to search for build files")?;
    for path in glob.filter_map(Result::ok) {
        if path.is_file() {
            if path.file_name() == Some("settings.gradle.kts".as_ref()) {
                plugins.extend(find_repositories_in(&path))
            } else {
                libs.extend(find_repositories_in(&path))
            }
        }
    }

    if catalog.contains_plugin(FABRIC_LOOM_PLUGIN_ID) {
        libs.insert(FABRIC_MAVEN.to_string());
    }
    if catalog.contains_plugin(JOYSTICK_PLUGIN_ID) {
        libs.insert(CC_MAVEN.to_string());
    }

    Ok(Repositories::new(libs, plugins))
}