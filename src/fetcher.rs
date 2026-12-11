use std::time::Duration;

use anyhow::{Context, Result};
use serde::Deserialize;
use ureq::{Agent, Error};

pub struct WebFetcher {
    agent: Agent,
}

impl WebFetcher {
    pub fn new() -> WebFetcher {
        let agent = Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(3)))
            .timeout_global(Some(Duration::from_secs(30)))
            .user_agent(concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        Self { agent }
    }

    pub fn get(&self, url: &str) -> Result<Option<String>> {
        match self.agent.get(url).call() {
            Ok(mut response) => {
                let body = response.body_mut()
                    .with_config()
                    .limit(64 << 20)
                    .read_to_string();
                Ok(Some(body.with_context(|| format!("GET {}", url))?))
            }
            Err(Error::StatusCode(401 | 403 | 404 | 410)) => Ok(None),
            Err(error) => Err(error).with_context(|| format!("GET {url}")),
        }
    }
}

pub fn fetch_minecraft_versions(fetcher: &WebFetcher) -> Result<Vec<String>> {
    #[derive(Deserialize)]
    struct Manifest {
        versions: Vec<Version>,
    }
    #[derive(Deserialize)]
    struct Version {
        id: String,
    }

    let body = fetcher.get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")?
        .context("version manifest not found")?;
    let manifest: Manifest = serde_json::from_str(&body)?;
    Ok(manifest.versions.into_iter().map(|v| v.id).collect())
}

pub fn fetch_latest_gradle_version(fetcher: &WebFetcher) -> Result<String> {
    #[derive(Deserialize)]
    struct Release {
        version: String,
    }

    let body = fetcher.get("https://services.gradle.org/versions/current")?
        .context("gradle version not found")?;
    let release: Release = serde_json::from_str(&body)?;
    Ok(release.version)
}