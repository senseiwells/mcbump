use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use anyhow::{Result, Context};
use serde::Deserialize;
use crate::errors::{AppError, UserError};
use crate::libraries::MINECRAFT_MODULE;

const VERSION_CATALOG: &str = "libs.versions.toml";

pub struct VersionCatalogFile {
    pub path: PathBuf,
    pub raw: String,
    pub data: VersionCatalog
}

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
    pub version: CatalogVersion,
}

#[derive(Debug, Deserialize)]
pub struct Plugin {
    pub id: String,
    pub version: CatalogVersion,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum CatalogVersion {
    Ref {
        #[serde(rename = "ref")]
        reference: String,
    },
    Literal(String),
}

impl VersionCatalog {
    pub fn resolve<'a>(&'a self, version: &'a CatalogVersion) -> Option<&'a str> {
        match version {
            CatalogVersion::Literal(v) => Some(v),
            CatalogVersion::Ref { reference } => self.versions.get(reference).map(String::as_str),
        }
    }

    pub fn resolve_minecraft_version(&self) -> Option<&str> {
        if let Some(version) = self.versions.get("minecraft") {
            return Some(version)
        }
        let library = self.libraries.get("minecraft").or_else(|| {
            self.libraries.values().find(|library| library.module == MINECRAFT_MODULE)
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

pub fn find_catalog(dir: &Path) -> Result<VersionCatalogFile, AppError> {
    let mut current = dir.join(VERSION_CATALOG);
    if !current.exists() {
        current.pop();
        current.push("gradle");
        current.push(VERSION_CATALOG);
        if !current.exists() {
            return Err(UserError::InvalidProject(current, "no version catalog".into()).into());
        }
    }

    let content = fs::read_to_string(&current).context("failed to read version catalog")?;
    let catalog = toml::from_str::<VersionCatalog>(&content)
        .map_err(|e| UserError::InvalidFile(current.clone(), e.message().to_string()))?;
    Ok(VersionCatalogFile {
        path: current,
        raw: content,
        data: catalog,
    })
}