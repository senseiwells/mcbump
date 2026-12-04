use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use anyhow::{anyhow, Result};
use serde::Deserialize;

const VERSION_CATALOG: &str = "libs.versions.toml";

#[derive(Debug, Deserialize)]
pub struct VersionCatalog {
    #[serde(default)]
    pub versions: BTreeMap<String, String>,
    #[serde(default)]
    pub libraries: BTreeMap<String, Library>,
    #[serde(default)]
    pub plugins: BTreeMap<String, Plugin>,
}

#[derive(Debug, Deserialize)]
pub struct Library {
    pub module: String,
    pub version: Version,
}

#[derive(Debug, Deserialize)]
pub struct Plugin {
    pub id: String,
    pub version: Version,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Version {
    Ref {
        #[serde(rename = "ref")]
        reference: String,
    },
    Literal(String),
}

impl VersionCatalog {
    pub fn resolve<'a>(&'a self, version: &'a Version) -> Option<&'a str> {
        match version {
            Version::Literal(v) => Some(v),
            Version::Ref { reference } => self.versions.get(reference).map(String::as_str),
        }
    }

    pub fn resolve_minecraft_version(&self) -> Option<&str> {
        if let Some(version) = self.versions.get("minecraft") {
            return Some(version)
        }
        let library = self.libraries.get("minecraft").or_else(|| {
            self.libraries.values().find(|library| library.module == "com.mojang:minecraft")
        });
        library.map(|lib| self.resolve(&lib.version)).flatten()
    }
    
    pub fn contains_library(&self, module: &str) -> bool {
        self.libraries.values().any(|library| library.module == module)
    }
    
    pub fn contains_plugin(&self, id: &str) -> bool {
        self.plugins.values().any(|plugin| plugin.id == id)
    }
}

pub fn find_catalog(dir: &Path) -> Result<VersionCatalog> {
    let mut current = dir.join(VERSION_CATALOG);
    if !current.exists() {
        current.pop();
        current.push("gradle");
        current.push(VERSION_CATALOG);
        if !current.exists() {
            return Err(anyhow!("No version catalog exists!"))
        }
    }

    let content = fs::read_to_string(current)?;
    let catalog = toml::from_str::<VersionCatalog>(&content)?;
    Ok(catalog)
}