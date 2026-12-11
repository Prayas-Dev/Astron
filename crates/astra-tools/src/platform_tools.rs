use crate::tool::{Tool, ToolError, ToolOutput, ToolSpec, Trust, Verification};
use astra_permissions::{CancelToken, RiskLevel};
use astra_platform::Platform;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn validate_empty_object(args: &serde_json::Value) -> Result<serde_json::Value, ToolError> {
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

fn validate_single_string_field(
    args: &serde_json::Value,
    field: &str,
) -> Result<serde_json::Value, ToolError> {
    let obj = args
        .as_object()
        .ok_or_else(|| ToolError::InvalidArgs("args must be a JSON object".to_string()))?;
    for k in obj.keys() {
        if k != field {
            return Err(ToolError::InvalidArgs(format!("unknown field: {k}")));
        }
    }
    let val = obj
        .get(field)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ToolError::InvalidArgs(format!("field '{field}' must be a non-empty string"))
        })?;
    Ok(serde_json::json!({ field: val }))
}

fn validate_single_int_range(
    args: &serde_json::Value,
    field: &str,
    min: i64,
    max: i64,
) -> Result<serde_json::Value, ToolError> {
    let obj = args
        .as_object()
        .ok_or_else(|| ToolError::InvalidArgs("args must be a JSON object".to_string()))?;
    for k in obj.keys() {
        if k != field {
            return Err(ToolError::InvalidArgs(format!("unknown field: {k}")));
        }
    }
    let num = obj
        .get(field)
        .and_then(|v| v.as_i64())
        .ok_or_else(|| ToolError::InvalidArgs(format!("field '{field}' must be an integer")))?;
    if !(min..=max).contains(&num) {
        return Err(ToolError::InvalidArgs(format!(
            "field '{field}' must be in {min}..={max}, got {num}"
        )));
    }
    Ok(serde_json::json!({ field: num }))
}

pub struct AppOpenTool {
    spec: ToolSpec,
    platform: Arc<dyn Platform>,
}

impl AppOpenTool {
    pub fn new(platform: Arc<dyn Platform>) -> Self {
        Self {
            spec: ToolSpec {
                name: "app.open".to_string(),
                description: "Launch an application on the desktop".to_string(),
                risk: RiskLevel::Reversible,
                timeout: Duration::from_secs(10),
                args_schema: serde_json::json!({
                    "type": "object",
                    "properties": { "app": { "type": "string" } },
                    "required": ["app"],
                    "additionalProperties": false
                }),
            },
            platform,
        }
    }
}

impl Tool for AppOpenTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    fn validate(&self, args: &serde_json::Value) -> Result<serde_json::Value, ToolError> {
        validate_single_string_field(args, "app")
    }

    fn execute(
        &self,
        args: &serde_json::Value,
        cancel: &CancelToken,
    ) -> Result<ToolOutput, ToolError> {
        if cancel.is_cancelled() {
            return Err(ToolError::Execution("cancelled".to_string()));
        }
        let app = args["app"]
            .as_str()
            .ok_or_else(|| ToolError::InvalidArgs("missing app".to_string()))?;
        self.platform
            .open_app(app)
            .map_err(|e| ToolError::Execution(e.to_string()))?;
        Ok(ToolOutput {
            text: format!("opened {app}"),
            trust: Trust::Trusted,
        })
    }

    fn verify(&self, args: &serde_json::Value, _output: &ToolOutput) -> Verification {
        let Some(app) = args["app"].as_str() else {
            return Verification::Unverified("missing app arg".to_string());
        };
        match self.platform.list_windows() {
            Ok(windows) => {
                let needle = app.to_ascii_lowercase();
                let found = windows.iter().any(|w| {
                    w.app.to_ascii_lowercase().contains(&needle)
                        || w.title.to_ascii_lowercase().contains(&needle)
                });
                if found {
                    Verification::Verified
                } else {
                    Verification::Unverified(format!("'{app}' not yet visible in window list"))
                }
            }
            Err(err) => Verification::Unverified(err.to_string()),
        }
    }
}

pub struct AppCloseTool {
    spec: ToolSpec,
    platform: Arc<dyn Platform>,
}

impl AppCloseTool {
    pub fn new(platform: Arc<dyn Platform>) -> Self {
        Self {
            spec: ToolSpec {
                name: "app.close".to_string(),
                description: "Close a running application".to_string(),
                risk: RiskLevel::Consequential,
                timeout: Duration::from_secs(10),
                args_schema: serde_json::json!({
                    "type": "object",
                    "properties": { "app": { "type": "string" } },
                    "required": ["app"],
                    "additionalProperties": false
                }),
            },
            platform,
        }
    }
}

impl Tool for AppCloseTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    fn validate(&self, args: &serde_json::Value) -> Result<serde_json::Value, ToolError> {
        validate_single_string_field(args, "app")
    }

    fn execute(
        &self,
        args: &serde_json::Value,
        cancel: &CancelToken,
    ) -> Result<ToolOutput, ToolError> {
        if cancel.is_cancelled() {
            return Err(ToolError::Execution("cancelled".to_string()));
        }
        let app = args["app"]
            .as_str()
            .ok_or_else(|| ToolError::InvalidArgs("missing app".to_string()))?;
        self.platform
            .close_app(app)
            .map_err(|e| ToolError::Execution(e.to_string()))?;
        Ok(ToolOutput {
            text: format!("closed {app}"),
            trust: Trust::Trusted,
        })
    }

    fn verify(&self, _args: &serde_json::Value, _output: &ToolOutput) -> Verification {
        Verification::Unverified("close_app dispatched".to_string())
    }
}

pub struct WindowListTool {
    spec: ToolSpec,
    platform: Arc<dyn Platform>,
}

impl WindowListTool {
    pub fn new(platform: Arc<dyn Platform>) -> Self {
        Self {
            spec: ToolSpec {
                name: "window.list".to_string(),
                description: "List open desktop windows".to_string(),
                risk: RiskLevel::ReadOnly,
                timeout: Duration::from_secs(5),
                args_schema: serde_json::json!({
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }),
            },
            platform,
        }
    }
}

impl Tool for WindowListTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    fn validate(&self, args: &serde_json::Value) -> Result<serde_json::Value, ToolError> {
        validate_empty_object(args)
    }

    fn execute(
        &self,
        _args: &serde_json::Value,
        cancel: &CancelToken,
    ) -> Result<ToolOutput, ToolError> {
        if cancel.is_cancelled() {
            return Err(ToolError::Execution("cancelled".to_string()));
        }
        let windows = self
            .platform
            .list_windows()
            .map_err(|e| ToolError::Execution(e.to_string()))?;
        let text = serde_json::to_string_pretty(&windows)
            .map_err(|e| ToolError::Execution(e.to_string()))?;
        Ok(ToolOutput {
            text,
            trust: Trust::Untrusted,
        })
    }

    fn verify(&self, _args: &serde_json::Value, _output: &ToolOutput) -> Verification {
        Verification::Verified
    }
}

pub struct WorkspaceSwitchTool {
    spec: ToolSpec,
    platform: Arc<dyn Platform>,
}

impl WorkspaceSwitchTool {
    pub fn new(platform: Arc<dyn Platform>) -> Self {
        Self {
            spec: ToolSpec {
                name: "workspace.switch".to_string(),
                description: "Switch to workspace 1..=10".to_string(),
                risk: RiskLevel::Reversible,
                timeout: Duration::from_secs(5),
                args_schema: serde_json::json!({
                    "type": "object",
                    "properties": { "n": { "type": "integer", "minimum": 1, "maximum": 10 } },
                    "required": ["n"],
                    "additionalProperties": false
                }),
            },
            platform,
        }
    }
}

impl Tool for WorkspaceSwitchTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    fn validate(&self, args: &serde_json::Value) -> Result<serde_json::Value, ToolError> {
        validate_single_int_range(args, "n", 1, 10)
    }

    fn execute(
        &self,
        args: &serde_json::Value,
        cancel: &CancelToken,
    ) -> Result<ToolOutput, ToolError> {
        if cancel.is_cancelled() {
            return Err(ToolError::Execution("cancelled".to_string()));
        }
        let n = args["n"]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| ToolError::InvalidArgs("invalid workspace number".to_string()))?;
        self.platform
            .switch_workspace(n)
            .map_err(|e| ToolError::Execution(e.to_string()))?;
        Ok(ToolOutput {
            text: format!("switched to workspace {n}"),
            trust: Trust::Trusted,
        })
    }

    fn verify(&self, _args: &serde_json::Value, _output: &ToolOutput) -> Verification {
        Verification::Unverified("workspace switch dispatched".to_string())
    }
}

pub struct VolumeSetTool {
    spec: ToolSpec,
    platform: Arc<dyn Platform>,
}

impl VolumeSetTool {
    pub fn new(platform: Arc<dyn Platform>) -> Self {
        Self {
            spec: ToolSpec {
                name: "volume.set".to_string(),
                description: "Set output volume percentage (0..=100)".to_string(),
                risk: RiskLevel::Reversible,
                timeout: Duration::from_secs(5),
                args_schema: serde_json::json!({
                    "type": "object",
                    "properties": { "percent": { "type": "integer", "minimum": 0, "maximum": 100 } },
                    "required": ["percent"],
                    "additionalProperties": false
                }),
            },
            platform,
        }
    }
}

impl Tool for VolumeSetTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    fn validate(&self, args: &serde_json::Value) -> Result<serde_json::Value, ToolError> {
        validate_single_int_range(args, "percent", 0, 100)
    }

    fn execute(
        &self,
        args: &serde_json::Value,
        cancel: &CancelToken,
    ) -> Result<ToolOutput, ToolError> {
        if cancel.is_cancelled() {
            return Err(ToolError::Execution("cancelled".to_string()));
        }
        let percent = args["percent"]
            .as_u64()
            .and_then(|v| u8::try_from(v).ok())
            .ok_or_else(|| ToolError::InvalidArgs("invalid volume percent".to_string()))?;
        self.platform
            .set_volume(percent)
            .map_err(|e| ToolError::Execution(e.to_string()))?;
        Ok(ToolOutput {
            text: format!("volume set to {percent}%"),
            trust: Trust::Trusted,
        })
    }

    fn verify(&self, args: &serde_json::Value, _output: &ToolOutput) -> Verification {
        let Some(expected) = args["percent"].as_u64().and_then(|v| u8::try_from(v).ok()) else {
            return Verification::Unverified("missing percent arg".to_string());
        };
        match self.platform.get_volume() {
            Ok(actual) if actual == expected => Verification::Verified,
            Ok(actual) => Verification::Failed(format!("expected {expected}%, got {actual}%")),
            Err(err) => Verification::Unverified(err.to_string()),
        }
    }
}

pub struct ScreenshotTakeTool {
    spec: ToolSpec,
    platform: Arc<dyn Platform>,
}

impl ScreenshotTakeTool {
    pub fn new(platform: Arc<dyn Platform>) -> Self {
        Self {
            spec: ToolSpec {
                name: "screenshot.take".to_string(),
                description: "Capture a desktop screenshot into the data directory".to_string(),
                risk: RiskLevel::ReadOnly,
                timeout: Duration::from_secs(10),
                args_schema: serde_json::json!({
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }),
            },
            platform,
        }
    }
}

impl Tool for ScreenshotTakeTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    fn validate(&self, args: &serde_json::Value) -> Result<serde_json::Value, ToolError> {
        validate_empty_object(args)
    }

    fn execute(
        &self,
        _args: &serde_json::Value,
        cancel: &CancelToken,
    ) -> Result<ToolOutput, ToolError> {
        if cancel.is_cancelled() {
            return Err(ToolError::Execution("cancelled".to_string()));
        }
        let screenshots_dir = default_screenshots_dir();
        std::fs::create_dir_all(&screenshots_dir)
            .map_err(|e| ToolError::Execution(e.to_string()))?;
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let path = screenshots_dir.join(format!("screenshot-{ts}.png"));
        self.platform
            .take_screenshot(&path)
            .map_err(|e| ToolError::Execution(e.to_string()))?;
        Ok(ToolOutput {
            text: path.display().to_string(),
            trust: Trust::Trusted,
        })
    }

    fn verify(&self, _args: &serde_json::Value, output: &ToolOutput) -> Verification {
        if std::path::Path::new(&output.text).is_file() {
            Verification::Verified
        } else {
            Verification::Unverified("screenshot file not found on disk".to_string())
        }
    }
}

fn default_screenshots_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("astra").join("screenshots");
        }
        PathBuf::from("data").join("screenshots")
    }

    #[cfg(not(windows))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("astra").join("screenshots");
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("astra")
                .join("screenshots");
        }
        PathBuf::from("data").join("screenshots")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::executor::{Executor, RunOutcome};
    use crate::registry::Registry;
    use astra_permissions::{
        Action, ApprovalProvider, ApprovalRequest, AuditLog, Decision, EmergencyStop, Policy,
    };
    use astra_platform::FakePlatform;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Self {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("astra_pt_{label}_{}_{n}", std::process::id()));
            std::fs::create_dir_all(&path).expect("create test dir");
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct CountingApproveProvider {
        calls: AtomicUsize,
    }

    impl CountingApproveProvider {
        fn new() -> Self {
            Self {
                calls: AtomicUsize::new(0),
            }
        }
    }

    impl ApprovalProvider for CountingApproveProvider {
        fn request(&self, _req: &ApprovalRequest) -> Decision {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Decision::Approve
        }
    }

    // h. with FakePlatform, executing app.open via Executor calls open_app once and volume.set calls set_volume and verify returns Verified
    #[test]
    fn fake_platform_app_open_and_volume_set_verify() {
        let dir = TestDir::new("fake_exec");
        let fake = Arc::new(FakePlatform::new());
        let reg = Registry::with_platform(fake.clone());
        let exec = Executor::with_estop(
            reg,
            Policy::default(),
            AuditLog::new(dir.0.join("audit.jsonl")),
            EmergencyStop::isolated(),
        );
        let provider = CountingApproveProvider::new();

        let open_res = exec.run(
            Action::new("app.open", serde_json::json!({"app": "firefox"})),
            &provider,
        );
        assert_eq!(
            open_res.outcome,
            RunOutcome::Completed {
                output: ToolOutput {
                    text: "opened firefox".to_string(),
                    trust: Trust::Trusted,
                },
                verification: Verification::Verified,
            }
        );

        let vol_res = exec.run(
            Action::new("volume.set", serde_json::json!({"percent": 30})),
            &provider,
        );
        assert_eq!(
            vol_res.outcome,
            RunOutcome::Completed {
                output: ToolOutput {
                    text: "volume set to 30%".to_string(),
                    trust: Trust::Trusted,
                },
                verification: Verification::Verified,
            }
        );

        let calls = fake.calls();
        assert_eq!(calls.iter().filter(|c| *c == "open_app:firefox").count(), 1);
        assert_eq!(calls.iter().filter(|c| *c == "set_volume:30").count(), 1);
    }

    // i. volume.set {percent: 150} is rejected by validate before any approval
    #[test]
    fn volume_set_out_of_range_rejected_before_approval() {
        let dir = TestDir::new("vol_150");
        let fake = Arc::new(FakePlatform::new());
        let reg = Registry::with_platform(fake);
        let exec = Executor::with_estop(
            reg,
            Policy::new(true),
            AuditLog::new(dir.0.join("audit.jsonl")),
            EmergencyStop::isolated(),
        );
        let provider = CountingApproveProvider::new();

        let res = exec.run(
            Action::new("volume.set", serde_json::json!({"percent": 150})),
            &provider,
        );

        assert!(matches!(res.outcome, RunOutcome::InvalidArgs(_)));
        assert_eq!(provider.calls.load(Ordering::SeqCst), 0);
    }
}
