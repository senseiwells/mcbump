use std::sync::LazyLock;
use regex::Regex;
use semver::Version;

const MINECRAFT_VERSION_REGEX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(\d+\.\d+)(\.\d+)?(?:-(pre|rc|snapshot)-?(\d+))?"#).unwrap());

pub enum MinecraftTarget {
    None,
    Version(String)
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum UpdateResult {
    Failed,
    UpToDate,
    PotentialUpdate(Version, String),
    Update(Version, String)
}

impl MinecraftTarget {
    pub fn sanitize(version: &str) -> Option<String> {
        MINECRAFT_VERSION_REGEX.find(version).map(|m| m.as_str().to_owned())
    }

    pub fn from(version: &Option<Version>, target: &String, known: &[String]) -> MinecraftTarget {
        if let Some(current) = version {
            if let Some(build) = Self::sanitize(&current.build) && known.contains(&build) {
                return MinecraftTarget::Version(target.clone())
            }
        }
        MinecraftTarget::None
    }
}

impl UpdateResult {
    pub fn or(self, other: UpdateResult) -> UpdateResult {
        if self >= other { self } else { other }
    }
}