use serde::{Deserialize, Serialize};
use std::{env, fs, path::PathBuf};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RuxConfig {
    #[serde(default)]
    pub runtime: RuntimeConfig,
    #[serde(default)]
    pub logging: LoggingConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeConfig {
    pub cpus: u32,
    pub memory_mb: u32,
    #[serde(default = "default_idle_shutdown_seconds")]
    pub idle_shutdown_seconds: u64,
    #[serde(default = "default_cache_max_mb")]
    pub cache_max_mb: u64,
}

fn default_idle_shutdown_seconds() -> u64 {
    300
}

fn default_cache_max_mb() -> u64 {
    1024
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            cpus: 1,
            memory_mb: 512,
            idle_shutdown_seconds: default_idle_shutdown_seconds(),
            cache_max_mb: default_cache_max_mb(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoggingConfig {
    pub level: String,
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            level: "info".to_string(),
        }
    }
}

impl RuxConfig {
    pub fn validate(&self) -> Result<(), ConfigError> {
        if !(1..=64).contains(&self.runtime.cpus) {
            return Err(ConfigError::Invalid(
                "runtime.cpus must be between 1 and 64".to_string(),
            ));
        }
        if !(256..=2048).contains(&self.runtime.memory_mb) {
            return Err(ConfigError::Invalid(
                "runtime.memory_mb must be between 256 and 2048".to_string(),
            ));
        }
        if !(10..=86_400).contains(&self.runtime.idle_shutdown_seconds) {
            return Err(ConfigError::Invalid(
                "runtime.idle_shutdown_seconds must be between 10 and 86400".to_string(),
            ));
        }
        if !(64..=16_384).contains(&self.runtime.cache_max_mb) {
            return Err(ConfigError::Invalid(
                "runtime.cache_max_mb must be between 64 and 16384".to_string(),
            ));
        }
        if !matches!(
            self.logging.level.as_str(),
            "trace" | "debug" | "info" | "warn" | "error"
        ) {
            return Err(ConfigError::Invalid(
                "logging.level must be trace, debug, info, warn, or error".to_string(),
            ));
        }
        Ok(())
    }

    pub fn load() -> Result<(Self, Option<PathBuf>), ConfigError> {
        let path = env::var_os("RUX_CONFIG").map(PathBuf::from).or_else(|| {
            env::var_os("LOCALAPPDATA").map(|base| {
                PathBuf::from(base)
                    .join("Rux")
                    .join("config")
                    .join("rux.toml")
            })
        });

        let Some(path) = path else {
            let config = Self::default();
            config.validate()?;
            return Ok((config, None));
        };

        if !path.exists() {
            let config = Self::default();
            config.validate()?;
            return Ok((config, Some(path)));
        }

        let text = fs::read_to_string(&path).map_err(|error| ConfigError::Io {
            path: path.clone(),
            source: error,
        })?;
        let config: Self =
            toml::from_str(&text).map_err(|error| ConfigError::Parse(error.to_string()))?;
        config.validate()?;
        Ok((config, Some(path)))
    }
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("invalid configuration: {0}")]
    Invalid(String),
    #[error("could not read {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("could not parse configuration: {0}")]
    Parse(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_valid() {
        assert!(RuxConfig::default().validate().is_ok());
    }

    #[test]
    fn rejects_invalid_resource_limits() {
        let mut config = RuxConfig::default();
        config.runtime.cpus = 0;
        assert!(config.validate().is_err());

        config = RuxConfig::default();
        config.runtime.memory_mb = 2049;
        assert!(config.validate().is_err());

        config.runtime.memory_mb = 255;
        assert!(config.validate().is_err());
    }
}
