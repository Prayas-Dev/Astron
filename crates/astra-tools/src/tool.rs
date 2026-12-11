use astra_permissions::{CancelToken, RiskLevel};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use thiserror::Error;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub risk: RiskLevel,
    pub timeout: Duration,
    pub args_schema: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    Trusted,
    Untrusted,
}

/// Wrapper for untrusted tool/external data. Intentionally provides no conversion
/// into `astra_permissions::Action` or any tool invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Untrusted<T>(T);

impl<T> Untrusted<T> {
    pub fn new(value: T) -> Self {
        Self(value)
    }

    pub fn get(&self) -> &T {
        &self.0
    }

    pub fn into_inner(self) -> T {
        self.0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolOutput {
    pub text: String,
    pub trust: Trust,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verification {
    Verified,
    Unverified(String),
    Failed(String),
}

#[derive(Debug, Error)]
pub enum ToolError {
    #[error("invalid arguments: {0}")]
    InvalidArgs(String),
    #[error("execution failed: {0}")]
    Execution(String),
}

pub trait Tool: Send + Sync {
    fn spec(&self) -> &ToolSpec;

    /// Validates and normalizes arguments, rejecting unknown fields and wrong types.
    fn validate(&self, args: &serde_json::Value) -> Result<serde_json::Value, ToolError>;

    /// Executes the tool synchronously on a worker thread, honoring `cancel`.
    fn execute(
        &self,
        args: &serde_json::Value,
        cancel: &CancelToken,
    ) -> Result<ToolOutput, ToolError>;

    /// Verifies tool execution outcome.
    fn verify(&self, args: &serde_json::Value, output: &ToolOutput) -> Verification;
}
