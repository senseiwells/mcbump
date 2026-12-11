use std::path::{self, Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::{env, fs, process};
use anyhow::{anyhow, Context, Result};
use regex::{Captures, Regex};
use crate::errors::{AppError, UserError};

const WRAPPER_PROPERTIES: &str = "gradle/wrapper/gradle-wrapper.properties";

const WRAPPER_FILES: [&str; 3] = ["gradlew", "gradlew.bat", "gradle/wrapper/gradle-wrapper.jar"];

static DISTRIBUTION_URL_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^(?<prefix>distributionUrl[ \t]*[=:].*/gradle-)(?<version>[^/\s]+)(?<suffix>-(?:bin|all)\.zip[ \t\r]*)$").unwrap()
});

pub struct WrapperFile {
    pub path: PathBuf,
    pub version: String,
    content: String,
}

impl WrapperFile {
    pub fn set_version(&mut self, version: &str) {
        self.content = DISTRIBUTION_URL_REGEX.replace(&self.content, |captures: &Captures| {
            format!("{}{version}{}", &captures["prefix"], &captures["suffix"])
        }).into_owned();
        self.version = version.to_string();
    }

    pub fn save(&self) -> Result<()> {
        let temp = self.path.with_extension("properties.tmp");
        fs::write(&temp, &self.content)
            .with_context(|| format!("failed to write {}", temp.display()))?;
        fs::rename(&temp, &self.path)
            .with_context(|| format!("failed to replace {}", self.path.display()))?;
        Ok(())
    }
}

pub fn find_wrapper(dir: &Path) -> Result<Option<WrapperFile>, AppError> {
    let path = dir.join(WRAPPER_PROPERTIES);
    if !path.exists() {
        return Ok(None)
    }

    let content = fs::read_to_string(&path).context("failed to read gradle wrapper properties")?;
    let Some(captures) = DISTRIBUTION_URL_REGEX.captures(&content) else {
        let message = "unable to find gradle version in distributionUrl, use --skip-wrapper to ignore it";
        return Err(UserError::InvalidFile(path, message.into()).into())
    };
    let version = captures["version"].to_string();
    Ok(Some(WrapperFile { path, version, content }))
}

pub fn regenerate_wrapper_files(dir: &Path, quiet: bool) -> Result<()> {
    let dir = path::absolute(dir).context("failed to resolve project directory")?;
    let temp = env::temp_dir().join(format!("mcbump-wrapper-{}", process::id()));
    let result = generate_into(&dir, &temp, quiet);
    let _ = fs::remove_dir_all(&temp);
    result
}

fn generate_into(dir: &Path, temp: &Path, quiet: bool) -> Result<()> {
    fs::create_dir_all(temp).with_context(|| format!("failed to create {}", temp.display()))?;
    fs::write(temp.join("settings.gradle"), "").context("failed to write temporary settings.gradle")?;

    let mut command = gradlew(dir)?;
    command.current_dir(temp)
        .arg("--no-daemon")
        .arg("--project-dir").arg(temp)
        .arg("wrapper");
    if quiet {
        command.arg("--quiet");
    }

    let status = command.status().context("failed to run the gradle wrapper")?;
    if !status.success() {
        return Err(anyhow!("gradle wrapper task failed ({status})"))
    }

    for file in WRAPPER_FILES {
        fs::copy(temp.join(file), dir.join(file))
            .with_context(|| format!("failed to copy generated {file}"))?;
    }
    Ok(())
}

fn gradlew(dir: &Path) -> Result<Command> {
    let script = dir.join(if cfg!(windows) { "gradlew.bat" } else { "gradlew" });
    if !script.is_file() {
        return Err(anyhow!("no wrapper script at {}", script.display()))
    }

    if cfg!(windows) {
        return Ok(Command::new(script))
    }
    let mut command = Command::new("sh");
    command.arg(script);
    Ok(command)
}