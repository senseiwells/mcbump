use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;
use anyhow::{anyhow, Result};
use glob::glob;
use regex::Regex;
use crate::catalog::VersionCatalog;
use crate::utils::block_contents;

const CENTRAL_MAVEN: &str = "https://repo.maven.apache.org/maven2/";
const GOOGLE_MAVEN: &str = "https://dl.google.com/dl/android/maven2/";
const GRADLE_PLUGIN_MAVEN: &str = "https://plugins.gradle.org/m2/";
const CC_MAVEN: &str = "https://maven.casualchampionships.net/snapshots/";

const JOYSTICK_PLUGIN_ID: &str = "net.casualchampionships.joystick";

static HTTP_REGEX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"["'](https?://[^"'$]+)["']"#).unwrap());

#[derive(Debug)]
pub struct Repositories {
    libs: HashSet<String>,
    plugins: HashSet<String>
}

impl Repositories {
    fn new(libs: HashSet<String>, plugins: HashSet<String>) -> Repositories {
        Self { libs, plugins }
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
        repositories.push(maven.get(1).unwrap().as_str().to_string())
    }

    repositories
}

pub fn find_repositories(dir: &Path, catalog: &VersionCatalog) -> Result<Repositories> {
    let current = dir.join("**/*.gradle.kts");
    let pattern = current.to_str().ok_or(anyhow!("Can't search for build files"))?;

    let mut libs: HashSet<String> = HashSet::new();
    let mut plugins: HashSet<String> = HashSet::new();
    for path in glob(pattern)?.filter_map(Result::ok) {
        if path.is_file() {
            if path.file_name() == Some("settings.gradle.kts".as_ref()) {
                plugins.extend(find_repositories_in(&path))
            } else {
                libs.extend(find_repositories_in(&path))
            }
        }
    }

    if catalog.contains_plugin(JOYSTICK_PLUGIN_ID) {
        libs.insert(CC_MAVEN.to_string());
    }

    Ok(Repositories::new(libs, plugins))
}