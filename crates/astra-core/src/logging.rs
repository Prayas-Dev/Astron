use thiserror::Error;
use tracing_subscriber::EnvFilter;

#[derive(Debug, Error)]
pub enum LoggingError {
    #[error("invalid log filter '{filter}': {source}")]
    InvalidFilter {
        filter: String,
        #[source]
        source: tracing_subscriber::filter::ParseError,
    },
}

/// Builds an `EnvFilter` from `ASTRA_LOG` if set, otherwise from `default_level`.
pub fn build_env_filter(default_level: &str) -> Result<EnvFilter, LoggingError> {
    if let Ok(env_val) = std::env::var("ASTRA_LOG") {
        return EnvFilter::try_new(&env_val).map_err(|source| LoggingError::InvalidFilter {
            filter: env_val,
            source,
        });
    }
    EnvFilter::try_new(default_level).map_err(|source| LoggingError::InvalidFilter {
        filter: default_level.to_string(),
        source,
    })
}

/// Initializes the global `tracing` subscriber writing to stderr only.
/// Safe to call multiple times (subsequent calls are no-ops).
pub fn init_logging(default_level: &str) -> Result<(), LoggingError> {
    let filter = build_env_filter(default_level)?;
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_writer(std::io::stderr)
        .try_init();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_filter_parses() {
        assert!(build_env_filter("info").is_ok());
        assert!(build_env_filter("astra_core=debug,warn").is_ok());
    }

    #[test]
    fn init_logging_is_idempotent() {
        assert!(init_logging("info").is_ok());
        assert!(init_logging("debug").is_ok());
    }
}
