use semver::{Prerelease, Version};
use crate::libraries::extract_minecraft_version;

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
    pub fn from(
        version: &Option<Version>,
        target_mc_version: &String,
        known_mc_versions: &[String]
    ) -> MinecraftTarget {
        if let Some(version) = version {
            if let Some(build) = extract_minecraft_version(&version.build) {
                if known_mc_versions.contains(&build.to_string()) {
                    return MinecraftTarget::Version(target_mc_version.clone())
                }
            }
        }
        MinecraftTarget::None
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