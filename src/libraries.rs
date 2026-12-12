use std::sync::LazyLock;
use regex::Regex;
use semver::Version;

const MINECRAFT_VERSION_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    return Regex::new(r#"(\d+\.\d+)(\.\d+)?(?:-(pre|rc|snapshot)-?(\d+))?"#).unwrap()
});

pub const LOADERS: [&str; 4] = ["fabric", "neoforge", "forge", "quilt"];

pub const MINECRAFT_KEY: &str = "minecraft";
pub const KOTLIN_KEY: &str = "kotlin";
pub const ARCADE_KEY: &str = "arcade";

pub const MINECRAFT_MODULE: &str = "com.mojang:minecraft";
pub const FABRIC_KOTLIN_MODULE: &str = "net.fabricmc:fabric-language-kotlin";
pub const ARCADE_MODULE: &str = "net.casualchampionships:arcade";

pub const FABRIC_LOOM_PLUGIN_ID: &str = "net.fabricmc.fabric-loom";
pub const JOYSTICK_PLUGIN_ID: &str = "net.casualchampionships.joystick";

pub fn extract_minecraft_version(raw: &str) -> Option<&str> {
    MINECRAFT_VERSION_REGEX.find(raw).map(|m| m.as_str())
}

// Returns the version or whether it should have a version
pub fn extract_library_minecraft_version(
    module: &str,
    version: &Version,
) -> Result<String, bool> {
    // We implement all the funky edge cases that we care about here
    if module == "carpet:fabric-carpet" {
        if version.major >= 26 {
            // Carpet just follows Minecraft's versioning scheme >=26.1
            return Ok(format!("{}.{}", version.major, version.minor))
        }
    }
    if module == "com.terraformersmc:modmenu" {
        // Not entirely sure of how to solve this nicely
        // we just don't really have nice way to determine this
        // so this is basically just a guess

        // For 20.0.0 (26.2) onwards lets assume that
        // each major version corresponds to a drop
        if version.major >= 20 {
            let drops = version.major - 19;
            let years = drops / 4;
            let rem = drops % 4;
            return Ok(format!("{}.{}", 26 + years, rem + 1));
        }
        return Err(true)
    }

    extract_minecraft_version(&version.build).map(|v| v.to_owned()).ok_or(false)
}

pub fn parse_library_version(module: &str, raw_version: &str) -> Option<Version> {
    // More edge cases :)
    if module == "maven.modrinth:simple-voice-chat" {
        let (loader, version) = raw_version.split_once('-')?;
        let separator = if version.contains('+') { '-' } else { '+' };
        return lenient_semver::parse(&format!("{version}{separator}{loader}")).ok()
    }
    if module == "maven.modrinth:lithium" {
        let (minecraft, version) = raw_version.strip_prefix("mc")?.split_once('-')?;
        let (version, loader) = version.rsplit_once('-')
            .filter(|(_, loader)| LOADERS.contains(loader))
            .unwrap_or((version, "fabric"));
        return lenient_semver::parse(&format!("{version}+{minecraft}-{loader}")).ok()
    }

    lenient_semver::parse(raw_version).ok()
}