use crate::policy::{PolicyDecision, RiskLevel};
use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

const MAX_ARGS_LOG_CHARS: usize = 512;

#[derive(Debug, Error)]
pub enum AuditError {
    #[error("failed to write audit log {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to serialize audit entry: {0}")]
    Serialize(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditEntry {
    pub timestamp_ms: u128,
    pub phase: String,
    pub tool: String,
    pub action_hash: String,
    pub risk: RiskLevel,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision: Option<PolicyDecision>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args_preview: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct AuditLog {
    path: PathBuf,
    lock: Arc<Mutex<()>>,
}

impl AuditLog {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn default_path() -> PathBuf {
        default_data_dir().join("audit.jsonl")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn log_before(
        &self,
        tool: &str,
        action_hash: &str,
        risk: RiskLevel,
        decision: PolicyDecision,
        args: &serde_json::Value,
    ) -> Result<(), AuditError> {
        let entry = AuditEntry {
            timestamp_ms: now_ms(),
            phase: "before".to_string(),
            tool: tool.to_string(),
            action_hash: action_hash.to_string(),
            risk,
            decision: Some(decision),
            args_preview: Some(redact_and_truncate_args(args)),
            outcome: None,
            duration_ms: None,
        };
        self.append(&entry)
    }

    pub fn log_after(
        &self,
        tool: &str,
        action_hash: &str,
        risk: RiskLevel,
        outcome: &str,
        duration_ms: u64,
    ) -> Result<(), AuditError> {
        let entry = AuditEntry {
            timestamp_ms: now_ms(),
            phase: "after".to_string(),
            tool: tool.to_string(),
            action_hash: action_hash.to_string(),
            risk,
            decision: None,
            args_preview: None,
            outcome: Some(outcome.to_string()),
            duration_ms: Some(duration_ms),
        };
        self.append(&entry)
    }

    fn append(&self, entry: &AuditEntry) -> Result<(), AuditError> {
        let _guard = self.lock.lock().expect("audit log mutex");
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|source| AuditError::Io {
                    path: self.path.clone(),
                    source,
                })?;
            }
        }
        let line = serde_json::to_string(entry)?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|source| AuditError::Io {
                path: self.path.clone(),
                source,
            })?;
        writeln!(file, "{line}").map_err(|source| AuditError::Io {
            path: self.path.clone(),
            source,
        })
    }
}

pub fn redact_and_truncate_args(args: &serde_json::Value) -> String {
    let redacted = redact_value(args);
    let serialized = serde_json::to_string(&redacted).unwrap_or_else(|_| "{}".to_string());
    if serialized.chars().count() <= MAX_ARGS_LOG_CHARS {
        serialized
    } else {
        let truncated: String = serialized.chars().take(MAX_ARGS_LOG_CHARS).collect();
        format!("{truncated}...[truncated]")
    }
}

fn redact_value(val: &serde_json::Value) -> serde_json::Value {
    match val {
        serde_json::Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                if is_sensitive_key(k) {
                    out.insert(
                        k.clone(),
                        serde_json::Value::String("[redacted]".to_string()),
                    );
                } else {
                    out.insert(k.clone(), redact_value(v));
                }
            }
            serde_json::Value::Object(out)
        }
        serde_json::Value::Array(arr) => {
            serde_json::Value::Array(arr.iter().map(redact_value).collect())
        }
        other => other.clone(),
    }
}

fn is_sensitive_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    lower.contains("password")
        || lower.contains("token")
        || lower.contains("secret")
        || lower.contains("key")
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn default_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("astra");
        }
        PathBuf::from("data")
    }

    #[cfg(not(windows))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("astra");
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("astra");
        }
        PathBuf::from("data")
    }
}
