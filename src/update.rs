use semver::Version;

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
    pub fn from(version: &Option<Version>, target: &String, known: &[String]) -> MinecraftTarget {
        if let Some(current) = version {
            if known.iter().any(|k| current.build.contains(k)) {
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