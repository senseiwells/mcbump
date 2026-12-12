use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use anyhow::{Result, Context};
use serde::Deserialize;
use toml_edit::{DocumentMut, Item, Value};
use crate::errors::{AppError, UserError};
use crate::libraries::{ARCADE_KEY, ARCADE_MODULE, JOYSTICK_PLUGIN_ID, MINECRAFT_KEY, MINECRAFT_MODULE};

const VERSION_CATALOG: &str = "libs.versions.toml";
const IGNORE_MARKER: &str = "mcbump:ignore";

pub struct VersionCatalogFile {
    pub path: PathBuf,
    pub data: VersionCatalog,
    pub document: DocumentMut,
}

#[derive(Debug, Deserialize)]
pub struct VersionCatalog {
    #[serde(default)]
    pub versions: BTreeMap<String, String>,
    #[serde(default)]
    pub libraries: BTreeMap<String, Library>,
    #[serde(default)]
    pub plugins: BTreeMap<String, Plugin>,

    #[serde(skip)]
    pub pinned_versions: HashSet<String>,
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
    #[allow(dead_code)]
    Literal(String),
}

impl CatalogVersion {
    pub fn reference(&self) -> Option<&str> {
        match self {
            CatalogVersion::Ref { reference } => Some(reference),
            CatalogVersion::Literal(_) => None,
        }
    }
}

impl VersionCatalog {
    pub fn resolve(&self, version: &CatalogVersion) -> Option<&str> {
        self.versions.get(version.reference()?).map(String::as_str)
    }

    pub fn resolve_minecraft_version(&self) -> Option<&str> {
        self.versions.get(self.minecraft_version_key()?).map(String::as_str)
    }

    pub fn minecraft_version_key(&self) -> Option<&str> {
        if let Some((key, _)) = self.versions.get_key_value(MINECRAFT_KEY) {
            return Some(key)
        }
        let library = self.libraries.get(MINECRAFT_KEY).or_else(|| {
            self.libraries.values().find(|library| library.module == MINECRAFT_MODULE)
        })?;
        library.version.reference()
    }

    pub fn is_pinned(&self, version: &CatalogVersion) -> bool {
        version.reference().is_some_and(|key| self.pinned_versions.contains(key))
    }

    // pub fn contains_library(&self, module: &str) -> bool {
    //     self.libraries.values().any(|library| library.module == module)
    // }
    
    pub fn contains_plugin(&self, id: &str) -> bool {
        self.plugins.values().any(|plugin| plugin.id == id)
    }
}

impl VersionCatalogFile {
    pub fn set_version(&mut self, key: &str, version: &str) -> bool {
        let item = self.document.get_mut("versions").and_then(|versions| versions.get_mut(key));
        let Some(Item::Value(old)) = item else { return false };
        let decor = old.decor().clone();
        *old = Value::from(version);
        *old.decor_mut() = decor;
        true
    }

    pub fn save(&self) -> Result<()> {
        let temp = self.path.with_extension("toml.tmp");
        fs::write(&temp, self.document.to_string())
            .with_context(|| format!("failed to write {}", temp.display()))?;
        fs::rename(&temp, &self.path)
            .with_context(|| format!("failed to replace {}", self.path.display()))?;
        Ok(())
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
    let mut catalog = toml::from_str::<VersionCatalog>(&content)
        .map_err(|e| UserError::InvalidFile(current.clone(), e.message().to_string()))?;
    let document = content.parse::<DocumentMut>()
        .map_err(|e| UserError::InvalidFile(current.clone(), e.message().to_string()))?;
    catalog.pinned_versions = find_pinned_versions(&document);
    add_implicit_libraries(&mut catalog);
    Ok(VersionCatalogFile {
        path: current,
        data: catalog,
        document,
    })
}

fn add_implicit_libraries(catalog: &mut VersionCatalog) {
    if catalog.contains_plugin(JOYSTICK_PLUGIN_ID) && catalog.versions.contains_key(ARCADE_KEY) {
        add_implicit_library(catalog, ARCADE_KEY, ARCADE_MODULE);
    }
}

fn add_implicit_library(catalog: &mut VersionCatalog, key: &str, module: &str) {
    let references = |version: &CatalogVersion| {
        version.reference() == Some(key)
    };
    let is_used = catalog.libraries.values().any(|library| references(&library.version))
        || catalog.plugins.values().any(|plugin| references(&plugin.version));
    if is_used {
        return
    }
    catalog.libraries.entry(key.to_string()).or_insert_with(|| Library {
        module: module.to_string(),
        version: CatalogVersion::Ref { reference: key.to_string() },
    });
}

fn find_pinned_versions(document: &DocumentMut) -> HashSet<String> {
    let Some(versions) = document.get("versions").and_then(Item::as_table_like) else {
        return HashSet::new()
    };
    versions.iter()
        .filter(|(_, item)| item.as_value().is_some_and(has_ignore_marker))
        .map(|(key, _)| key.to_string())
        .collect()
}

fn has_ignore_marker(value: &Value) -> bool {
    value.decor().suffix()
        .and_then(|suffix| suffix.as_str())
        .is_some_and(|comment| comment.contains(IGNORE_MARKER))
}
