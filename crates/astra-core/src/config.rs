use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

pub const DEFAULT_CONFIG_PATH: &str = "config/astra.toml";

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to read config file {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse TOML config in {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: Box<toml::de::Error>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct AstraConfig {
    pub general: GeneralConfig,
    pub capabilities: CapabilitiesConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct GeneralConfig {
    pub log_level: String,
    pub local_first: bool,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            log_level: "info".to_string(),
            local_first: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct CapabilitiesConfig {
    pub enable_ai: bool,
    pub enable_voice: bool,
    pub enable_vision: bool,
}

impl AstraConfig {
    /// Loads `config/astra.toml` if present, otherwise returns `AstraConfig::default()`.
    pub fn load_default() -> Result<Self, ConfigError> {
        Self::load_or_default(Path::new(DEFAULT_CONFIG_PATH))
    }

    /// Loads configuration from `path`, returning `AstraConfig::default()` if the file does not exist.
    pub fn load_or_default(path: &Path) -> Result<Self, ConfigError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        Self::load_from_file(path)
    }

    /// Loads configuration from an existing TOML file at `path`.
    pub fn load_from_file(path: &Path) -> Result<Self, ConfigError> {
        let content = fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        toml::from_str(&content).map_err(|source| ConfigError::Parse {
            path: path.to_path_buf(),
            source: Box::new(source),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Self {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("astra_cfg_{label}_{}_{n}", std::process::id()));
            fs::create_dir_all(&path).expect("create temp test dir");
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn defaults_are_local_first_with_ai_off() {
        let cfg = AstraConfig::default();
        assert_eq!(cfg.general.log_level, "info");
        assert!(cfg.general.local_first);
        assert!(!cfg.capabilities.enable_ai);
        assert!(!cfg.capabilities.enable_voice);
        assert!(!cfg.capabilities.enable_vision);
    }

    #[test]
    fn load_or_default_does_not_panic_when_missing() {
        let dir = TestDir::new("missing");
        let missing = dir.0.join("astra.toml");
        let cfg = AstraConfig::load_or_default(&missing).expect("load_or_default");
        assert_eq!(cfg, AstraConfig::default());
    }

    #[test]
    fn load_from_file_parses_valid_toml() {
        let dir = TestDir::new("valid");
        let path = dir.0.join("astra.toml");
        fs::write(
            &path,
            "[general]\nlog_level = \"debug\"\nlocal_first = true\n[capabilities]\nenable_ai = true\n",
        )
        .expect("write config");

        let cfg = AstraConfig::load_from_file(&path).expect("load_from_file");
        assert_eq!(cfg.general.log_level, "debug");
        assert!(cfg.general.local_first);
        assert!(cfg.capabilities.enable_ai);
        assert!(!cfg.capabilities.enable_voice);
    }

    #[test]
    fn invalid_toml_returns_parse_error() {
        let dir = TestDir::new("invalid");
        let path = dir.0.join("bad.toml");
        fs::write(&path, "not = [valid toml").expect("write bad toml");

        let err = AstraConfig::load_from_file(&path).unwrap_err();
        assert!(matches!(err, ConfigError::Parse { .. }));
    }
}
