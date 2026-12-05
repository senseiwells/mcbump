use std::fmt;
use std::fmt::Formatter;
use semver::{Prerelease, Version};
use crate::libraries::extract_library_minecraft_version;

#[derive(Debug)]
pub enum MinecraftTarget {
    None,
    Version(String)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum UpdateResult {
    Failed,
    UpToDate,
    PotentialUpdate(Version, String),
    Update(Version, String)
}

#[derive(Debug)]
pub struct VersionBump {
    pub key: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug)]
pub struct Conflict {
    pub key: String,
    pub users: Vec<VersionUser>,
}

#[derive(Debug)]
pub struct UncheckedVersion {
    pub key: String,
    pub users: Vec<VersionUser>,
}

#[derive(Debug)]
pub struct VersionUser {
    pub name: String,
    pub kind: UserKind,
    pub result: Option<UpdateResult>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UserKind {
    Library,
    Plugin,
}

impl MinecraftTarget {
    pub fn from(
        module: &str,
        version: &Option<Version>,
        target_mc_version: &String,
        known_mc_versions: &[String]
    ) -> Option<MinecraftTarget> {
        if let Some(version) = version {
            match extract_library_minecraft_version(module, &version) {
                Ok(build) => {
                    if known_mc_versions.contains(&build.to_string()) {
                        return Some(MinecraftTarget::Version(target_mc_version.clone()))
                    }
                }
                Err(true) => return None,
                _ => {}
            }
        }
        Some(MinecraftTarget::None)
    }

    pub fn is_loosely_compatible(current: &str, target: &str) -> bool {
        let (Ok(current), Ok(target)) = (lenient_semver::parse(current), lenient_semver::parse(target)) else {
            return false;
        };
        Self::normalize(current) == Self::normalize(target)
    }

    fn normalize(version: Version) -> (u64, u64, Prerelease) {
        let pre = if Self::rounds_up(&version.pre) { Prerelease::EMPTY } else { version.pre };
        (version.major, version.minor, pre)
    }

    fn rounds_up(pre: &Prerelease) -> bool {
        let tag = pre.as_str().split('.').next().unwrap_or("")
            .split('-').next().unwrap_or("");
        let tag = tag.trim_end_matches(|c: char| c.is_ascii_digit());
        tag.eq_ignore_ascii_case("rc") || tag.eq_ignore_ascii_case("pre")
    }
}

impl UpdateResult {
    pub fn or(self, other: UpdateResult) -> UpdateResult {
        if self >= other { self } else { other }
    }
}

impl VersionBump {
    pub fn new(key: String, from: String, to: String) -> Self {
        Self { key, from, to }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum SharedDecision {
    Bump(String),
    UpToDate,
    Unchecked,
    Conflict,
}

pub fn decide_shared(results: &[Option<&UpdateResult>]) -> SharedDecision {
    let any_update = results.iter().any(|r| matches!(r, Some(UpdateResult::Update(..))));
    if !any_update {
        let all_up_to_date = results.iter().all(|r| matches!(r, Some(UpdateResult::UpToDate)));
        return if all_up_to_date { SharedDecision::UpToDate } else { SharedDecision::Unchecked };
    }

    let mut agreed: Option<&str> = None;
    for result in results {
        let Some(UpdateResult::Update(_, raw)) = result else { return SharedDecision::Conflict };
        match agreed {
            Some(previous) if previous != raw => return SharedDecision::Conflict,
            _ => agreed = Some(raw),
        }
    }
    agreed.map_or(SharedDecision::UpToDate, |a| SharedDecision::Bump(a.to_string()))
}

impl fmt::Display for UpdateResult {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            UpdateResult::Failed => write!(f, "failed"),
            UpdateResult::UpToDate => write!(f, "up to date"),
            UpdateResult::PotentialUpdate(_, raw) => write!(f, "{raw} (unverified)"),
            UpdateResult::Update(_, raw) => write!(f, "{raw}"),
        }
    }
}

impl fmt::Display for VersionUser {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.kind {
            UserKind::Library => write!(f, "{}", self.name),
            UserKind::Plugin => write!(f, "plugin {}", self.name),
        }
    }
}