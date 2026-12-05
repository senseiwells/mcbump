use std::sync::LazyLock;
use regex::Regex;
use semver::Version;

const MINECRAFT_VERSION_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    return Regex::new(r#"(\d+\.\d+)(\.\d+)?(?:-(pre|rc|snapshot)-?(\d+))?"#).unwrap()
});

pub const MINECRAFT_KEY: &str = "minecraft";
pub const KOTLIN_KEY: &str = "kotlin";

pub const MINECRAFT_MODULE: &str = "com.mojang:minecraft";
pub const FABRIC_KOTLIN_MODULE: &str = "net.fabricmc:fabric-language-kotlin";

pub fn extract_minecraft_version(raw: &str) -> Option<&str> {
    MINECRAFT_VERSION_REGEX.find(raw).map(|m| m.as_str())
}

pub fn extract_library_minecraft_version<'a>(
    module: &str,
    version: &'a Version,
    raw_version: &'a str
) -> Option<&'a str> {
    // We implement all the funky edge cases that we care about here
    if module == "carpet:fabric-carpet" {
        if version.major >= 26 {
            // Carpet just follows Minecraft's versioning scheme >=26.1
            let version = raw_version.split('-').next().unwrap_or(raw_version)
                .split('+').next().unwrap_or(raw_version);
            return Some(version)
        }
    }
    extract_minecraft_version(&version.build)
}