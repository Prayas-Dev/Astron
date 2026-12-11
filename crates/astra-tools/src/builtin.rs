use crate::tool::{Tool, ToolError, ToolOutput, ToolSpec, Trust, Verification};
use astra_core::detect_capabilities;
use astra_permissions::{CancelToken, RiskLevel};
use std::time::Duration;

pub struct SystemInfoTool {
    spec: ToolSpec,
}

impl Default for SystemInfoTool {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemInfoTool {
    pub fn new() -> Self {
        Self {
            spec: ToolSpec {
                name: "system.info".to_string(),
                description: "Returns host OS, CPU, and RAM summary from astra-core".to_string(),
                risk: RiskLevel::ReadOnly,
                timeout: Duration::from_secs(5),
                args_schema: serde_json::json!({
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {}
                }),
            },
        }
    }
}

impl Tool for SystemInfoTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    fn validate(&self, args: &serde_json::Value) -> Result<serde_json::Value, ToolError> {
        match args {
            serde_json::Value::Null => Ok(serde_json::json!({})),
            serde_json::Value::Object(map) if map.is_empty() => Ok(serde_json::json!({})),
            serde_json::Value::Object(map) => {
                let keys: Vec<&str> = map.keys().map(String::as_str).collect();
                Err(ToolError::InvalidArgs(format!(
                    "unknown field(s): {}",
                    keys.join(", ")
                )))
            }
            _ => Err(ToolError::InvalidArgs(
                "expected an empty JSON object {}".to_string(),
            )),
        }
    }

    fn execute(
        &self,
        _args: &serde_json::Value,
        cancel: &CancelToken,
    ) -> Result<ToolOutput, ToolError> {
        if cancel.is_cancelled() {
            return Err(ToolError::Execution("cancelled".to_string()));
        }
        let caps = detect_capabilities();
        let summary = serde_json::json!({
            "os": caps.os,
            "cpu": caps.cpu,
            "memory": caps.memory,
        });
        let text = serde_json::to_string_pretty(&summary)
            .map_err(|e| ToolError::Execution(e.to_string()))?;
        Ok(ToolOutput {
            text,
            trust: Trust::Trusted,
        })
    }

    fn verify(&self, _args: &serde_json::Value, output: &ToolOutput) -> Verification {
        if output.text.is_empty() {
            Verification::Failed("empty system.info output".to_string())
        } else {
            Verification::Verified
        }
    }
}
