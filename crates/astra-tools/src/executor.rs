use crate::registry::Registry;
use crate::tool::{ToolOutput, Verification};
use astra_permissions::{
    Action, ApprovalProvider, AuditLog, EmergencyStop, Policy, PolicyDecision,
};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOutcome {
    NotFound(String),
    InvalidArgs(String),
    Refused(String),
    Denied,
    TimedOut,
    ExecutionFailed(String),
    Completed {
        output: ToolOutput,
        verification: Verification,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunResult {
    pub action_hash: String,
    pub outcome: RunOutcome,
    pub duration_ms: u64,
}

pub struct Executor {
    registry: Registry,
    policy: Policy,
    audit: AuditLog,
    estop: EmergencyStop,
}

impl Executor {
    pub fn new(registry: Registry, policy: Policy, audit: AuditLog) -> Self {
        Self::with_estop(registry, policy, audit, EmergencyStop::global())
    }

    pub fn with_estop(
        registry: Registry,
        policy: Policy,
        audit: AuditLog,
        estop: EmergencyStop,
    ) -> Self {
        Self {
            registry,
            policy,
            audit,
            estop,
        }
    }

    /// Fixed pipeline:
    /// lookup -> validate args -> e-stop check -> permission check/approval ->
    /// audit(before) -> execute on worker thread with recv_timeout(spec.timeout) ->
    /// on timeout set CancelToken and return TimedOut -> verify -> audit(after) -> result.
    pub fn run(&self, action: Action, provider: &dyn ApprovalProvider) -> RunResult {
        let started = Instant::now();

        // 1. Lookup
        let Some(tool) = self.registry.get(&action.tool) else {
            return RunResult {
                action_hash: action.hash(),
                outcome: RunOutcome::NotFound(action.tool),
                duration_ms: started.elapsed().as_millis() as u64,
            };
        };

        let spec = tool.spec().clone();

        // 2. Validate args (BEFORE any approval prompt)
        let normalized_args = match tool.validate(&action.args) {
            Ok(args) => args,
            Err(err) => {
                return RunResult {
                    action_hash: action.hash(),
                    outcome: RunOutcome::InvalidArgs(err.to_string()),
                    duration_ms: started.elapsed().as_millis() as u64,
                };
            }
        };

        let normalized_action = Action::new(action.tool.clone(), normalized_args.clone());
        let action_hash = normalized_action.hash();

        // 3. E-stop check
        if self.estop.is_tripped() {
            let _ = self.audit.log_before(
                &spec.name,
                &action_hash,
                spec.risk,
                PolicyDecision::Denied,
                &normalized_args,
            );
            let duration_ms = started.elapsed().as_millis() as u64;
            let _ = self.audit.log_after(
                &spec.name,
                &action_hash,
                spec.risk,
                "refused_estop",
                duration_ms,
            );
            return RunResult {
                action_hash,
                outcome: RunOutcome::Refused("emergency stop is tripped".to_string()),
                duration_ms,
            };
        }

        // 4. Permission check / approval (never cached)
        let decision = self.policy.evaluate(
            &normalized_action,
            &action_hash,
            spec.risk,
            &spec.description,
            provider,
        );

        // 5. Audit(before)
        let _ = self.audit.log_before(
            &spec.name,
            &action_hash,
            spec.risk,
            decision,
            &normalized_args,
        );

        if decision == PolicyDecision::Denied {
            let duration_ms = started.elapsed().as_millis() as u64;
            let _ =
                self.audit
                    .log_after(&spec.name, &action_hash, spec.risk, "denied", duration_ms);
            return RunResult {
                action_hash,
                outcome: RunOutcome::Denied,
                duration_ms,
            };
        }

        // 6. Execute on a worker thread with recv_timeout(spec.timeout)
        let cancel_token = self.estop.new_token();
        let worker_cancel = cancel_token.clone();
        let worker_tool = tool.clone();
        let worker_args = normalized_args.clone();
        let (tx, rx) = mpsc::channel();

        std::thread::spawn(move || {
            let res = worker_tool.execute(&worker_args, &worker_cancel);
            let _ = tx.send(res);
        });

        let exec_outcome = match rx.recv_timeout(spec.timeout) {
            Ok(Ok(output)) => {
                // 7. Verify
                let verification = tool.verify(&normalized_args, &output);
                let outcome_label = match &verification {
                    Verification::Verified => "verified",
                    Verification::Unverified(_) => "unverified",
                    Verification::Failed(_) => "verification_failed",
                };
                let duration_ms = started.elapsed().as_millis() as u64;
                // 8. Audit(after)
                let _ = self.audit.log_after(
                    &spec.name,
                    &action_hash,
                    spec.risk,
                    outcome_label,
                    duration_ms,
                );
                RunOutcome::Completed {
                    output,
                    verification,
                }
            }
            Ok(Err(err)) => {
                let duration_ms = started.elapsed().as_millis() as u64;
                let _ =
                    self.audit
                        .log_after(&spec.name, &action_hash, spec.risk, "error", duration_ms);
                RunOutcome::ExecutionFailed(err.to_string())
            }
            Err(RecvTimeoutError::Timeout) => {
                cancel_token.cancel();
                let duration_ms = started.elapsed().as_millis() as u64;
                let _ = self.audit.log_after(
                    &spec.name,
                    &action_hash,
                    spec.risk,
                    "timed_out",
                    duration_ms,
                );
                RunOutcome::TimedOut
            }
            Err(RecvTimeoutError::Disconnected) => {
                let duration_ms = started.elapsed().as_millis() as u64;
                let _ = self.audit.log_after(
                    &spec.name,
                    &action_hash,
                    spec.risk,
                    "worker_panicked",
                    duration_ms,
                );
                RunOutcome::ExecutionFailed("tool worker thread panicked".to_string())
            }
        };

        RunResult {
            action_hash,
            outcome: exec_outcome,
            duration_ms: started.elapsed().as_millis() as u64,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin::SystemInfoTool;
    use crate::tool::{Tool, ToolError, ToolSpec, Trust};
    use astra_permissions::{ApprovalProvider, ApprovalRequest, CancelToken, Decision, RiskLevel};
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    static TEST_COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct TestAuditFile {
        dir: PathBuf,
        path: PathBuf,
    }

    impl TestAuditFile {
        fn new(label: &str) -> Self {
            let n = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir =
                std::env::temp_dir().join(format!("astra_exec_{label}_{}_{n}", std::process::id()));
            fs::create_dir_all(&dir).expect("create test dir");
            let path = dir.join("audit.jsonl");
            Self { dir, path }
        }
    }

    impl Drop for TestAuditFile {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    struct RecordingTool {
        spec: ToolSpec,
        ran: Arc<AtomicBool>,
        sleep_for: Duration,
        last_cancel: Arc<Mutex<Option<CancelToken>>>,
    }

    impl RecordingTool {
        fn new(name: &str, risk: RiskLevel, timeout: Duration, sleep_for: Duration) -> Self {
            Self {
                spec: ToolSpec {
                    name: name.to_string(),
                    description: format!("test tool {name}"),
                    risk,
                    timeout,
                    args_schema: serde_json::json!({
                        "type": "object",
                        "properties": {
                            "target": { "type": "string" },
                            "password": { "type": "string" }
                        },
                        "additionalProperties": false
                    }),
                },
                ran: Arc::new(AtomicBool::new(false)),
                sleep_for,
                last_cancel: Arc::new(Mutex::new(None)),
            }
        }
    }

    impl Tool for RecordingTool {
        fn spec(&self) -> &ToolSpec {
            &self.spec
        }

        fn validate(&self, args: &serde_json::Value) -> Result<serde_json::Value, ToolError> {
            let obj = args
                .as_object()
                .ok_or_else(|| ToolError::InvalidArgs("args must be an object".to_string()))?;
            for (k, v) in obj {
                if k != "target" && k != "password" {
                    return Err(ToolError::InvalidArgs(format!("unknown field: {k}")));
                }
                if !v.is_string() {
                    return Err(ToolError::InvalidArgs(format!("field {k} must be string")));
                }
            }
            Ok(args.clone())
        }

        fn execute(
            &self,
            _args: &serde_json::Value,
            cancel: &CancelToken,
        ) -> Result<ToolOutput, ToolError> {
            self.ran.store(true, Ordering::SeqCst);
            *self.last_cancel.lock().unwrap() = Some(cancel.clone());
            if !self.sleep_for.is_zero() {
                std::thread::sleep(self.sleep_for);
            }
            Ok(ToolOutput {
                text: "ok".to_string(),
                trust: Trust::Trusted,
            })
        }

        fn verify(&self, _args: &serde_json::Value, _output: &ToolOutput) -> Verification {
            Verification::Verified
        }
    }

    struct ScriptedProvider {
        calls: AtomicUsize,
        seen_hashes: Mutex<Vec<String>>,
        response: Box<dyn Fn(&ApprovalRequest) -> Decision + Send + Sync>,
    }

    impl ScriptedProvider {
        fn new(response: impl Fn(&ApprovalRequest) -> Decision + Send + Sync + 'static) -> Self {
            Self {
                calls: AtomicUsize::new(0),
                seen_hashes: Mutex::new(Vec::new()),
                response: Box::new(response),
            }
        }
    }

    impl ApprovalProvider for ScriptedProvider {
        fn request(&self, req: &ApprovalRequest) -> Decision {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.seen_hashes
                .lock()
                .unwrap()
                .push(req.action_hash.clone());
            (self.response)(req)
        }
    }

    struct PanickingProvider;

    impl ApprovalProvider for PanickingProvider {
        fn request(&self, _req: &ApprovalRequest) -> Decision {
            panic!("provider failure");
        }
    }

    // 1. Level 3 with Deny: execute never runs, audit has a denied record.
    #[test]
    fn level3_deny_never_executes_and_audits_denied() {
        let audit_file = TestAuditFile::new("l3_deny");
        let tool = Arc::new(RecordingTool::new(
            "test.l3",
            RiskLevel::Consequential,
            Duration::from_secs(2),
            Duration::ZERO,
        ));
        let mut reg = Registry::new();
        reg.register(tool.clone()).unwrap();

        let exec = Executor::with_estop(
            reg,
            Policy::default(),
            AuditLog::new(&audit_file.path),
            EmergencyStop::isolated(),
        );
        let provider = ScriptedProvider::new(|_| Decision::Deny);
        let res = exec.run(
            Action::new("test.l3", serde_json::json!({"target": "a"})),
            &provider,
        );

        assert_eq!(res.outcome, RunOutcome::Denied);
        assert!(!tool.ran.load(Ordering::SeqCst));
        let log = fs::read_to_string(&audit_file.path).unwrap();
        assert!(log.contains("\"decision\":\"denied\""));
        assert!(log.contains("\"outcome\":\"denied\""));
    }

    // 2. Approval for args A does not authorize args B (provider is asked again).
    #[test]
    fn approval_for_args_a_does_not_authorize_args_b() {
        let audit_file = TestAuditFile::new("args_ab");
        let tool = Arc::new(RecordingTool::new(
            "test.l3",
            RiskLevel::Consequential,
            Duration::from_secs(2),
            Duration::ZERO,
        ));
        let mut reg = Registry::new();
        reg.register(tool).unwrap();

        let exec = Executor::with_estop(
            reg,
            Policy::default(),
            AuditLog::new(&audit_file.path),
            EmergencyStop::isolated(),
        );
        let provider = ScriptedProvider::new(|_| Decision::Approve);

        let res_a = exec.run(
            Action::new("test.l3", serde_json::json!({"target": "A"})),
            &provider,
        );
        let res_b = exec.run(
            Action::new("test.l3", serde_json::json!({"target": "B"})),
            &provider,
        );

        assert!(matches!(res_a.outcome, RunOutcome::Completed { .. }));
        assert!(matches!(res_b.outcome, RunOutcome::Completed { .. }));
        assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
        let hashes = provider.seen_hashes.lock().unwrap();
        assert_ne!(hashes[0], hashes[1]);
    }

    // 3. Approval is single-use: a second run of the same action asks again.
    #[test]
    fn approval_is_single_use() {
        let audit_file = TestAuditFile::new("single_use");
        let tool = Arc::new(RecordingTool::new(
            "test.l3",
            RiskLevel::Consequential,
            Duration::from_secs(2),
            Duration::ZERO,
        ));
        let mut reg = Registry::new();
        reg.register(tool).unwrap();

        let exec = Executor::with_estop(
            reg,
            Policy::default(),
            AuditLog::new(&audit_file.path),
            EmergencyStop::isolated(),
        );
        let provider = ScriptedProvider::new(|_| Decision::Approve);
        let action = Action::new("test.l3", serde_json::json!({"target": "same"}));

        let r1 = exec.run(action.clone(), &provider);
        let r2 = exec.run(action, &provider);

        assert!(matches!(r1.outcome, RunOutcome::Completed { .. }));
        assert!(matches!(r2.outcome, RunOutcome::Completed { .. }));
        assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
    }

    // 4. Critical with plain Approve is rejected; with ApproveTyped it runs.
    #[test]
    fn critical_requires_approve_typed() {
        let audit_file = TestAuditFile::new("critical");
        let tool = Arc::new(RecordingTool::new(
            "test.l4",
            RiskLevel::Critical,
            Duration::from_secs(2),
            Duration::ZERO,
        ));
        let mut reg = Registry::new();
        reg.register(tool.clone()).unwrap();

        let exec = Executor::with_estop(
            reg,
            Policy::default(),
            AuditLog::new(&audit_file.path),
            EmergencyStop::isolated(),
        );

        let plain = ScriptedProvider::new(|_| Decision::Approve);
        let denied = exec.run(
            Action::new("test.l4", serde_json::json!({"target": "x"})),
            &plain,
        );
        assert_eq!(denied.outcome, RunOutcome::Denied);
        assert!(!tool.ran.load(Ordering::SeqCst));

        let typed = ScriptedProvider::new(|req| Decision::ApproveTyped(req.tool.clone()));
        let allowed = exec.run(
            Action::new("test.l4", serde_json::json!({"target": "x"})),
            &typed,
        );
        assert!(matches!(allowed.outcome, RunOutcome::Completed { .. }));
        assert!(tool.ran.load(Ordering::SeqCst));
    }

    // 5. E-stop tripped: Level 1 tool is refused too.
    #[test]
    fn estop_refuses_level1_tool() {
        let audit_file = TestAuditFile::new("estop");
        let mut reg = Registry::new();
        reg.register(Arc::new(SystemInfoTool::new())).unwrap();

        let estop = EmergencyStop::isolated();
        estop.trip();

        let exec = Executor::with_estop(
            reg,
            Policy::default(),
            AuditLog::new(&audit_file.path),
            estop,
        );
        let provider = ScriptedProvider::new(|_| Decision::Approve);
        let res = exec.run(Action::new("system.info", serde_json::json!({})), &provider);

        assert!(matches!(res.outcome, RunOutcome::Refused(_)));
        assert_eq!(provider.calls.load(Ordering::SeqCst), 0);
        let log = fs::read_to_string(&audit_file.path).unwrap();
        assert!(log.contains("refused_estop"));
    }

    // 6. Invalid args: rejected, provider never called.
    #[test]
    fn invalid_args_rejected_before_provider() {
        let audit_file = TestAuditFile::new("invalid_args");
        let tool = Arc::new(RecordingTool::new(
            "test.l3",
            RiskLevel::Consequential,
            Duration::from_secs(2),
            Duration::ZERO,
        ));
        let mut reg = Registry::new();
        reg.register(tool.clone()).unwrap();

        let exec = Executor::with_estop(
            reg,
            Policy::default(),
            AuditLog::new(&audit_file.path),
            EmergencyStop::isolated(),
        );
        let provider = ScriptedProvider::new(|_| Decision::Approve);
        let res = exec.run(
            Action::new("test.l3", serde_json::json!({"unknown": 123})),
            &provider,
        );

        assert!(matches!(res.outcome, RunOutcome::InvalidArgs(_)));
        assert_eq!(provider.calls.load(Ordering::SeqCst), 0);
        assert!(!tool.ran.load(Ordering::SeqCst));
    }

    // 7. Timeout: a sleeping tool returns TimedOut and cancel token is set.
    #[test]
    fn timeout_returns_timed_out_and_sets_cancel_token() {
        let audit_file = TestAuditFile::new("timeout");
        let tool = Arc::new(RecordingTool::new(
            "test.slow",
            RiskLevel::ReadOnly,
            Duration::from_millis(50),
            Duration::from_millis(250),
        ));
        let mut reg = Registry::new();
        reg.register(tool.clone()).unwrap();

        let exec = Executor::with_estop(
            reg,
            Policy::default(),
            AuditLog::new(&audit_file.path),
            EmergencyStop::isolated(),
        );
        let provider = ScriptedProvider::new(|_| Decision::Approve);
        let res = exec.run(
            Action::new("test.slow", serde_json::json!({"target": "sleep"})),
            &provider,
        );

        assert_eq!(res.outcome, RunOutcome::TimedOut);
        let token = tool
            .last_cancel
            .lock()
            .unwrap()
            .clone()
            .expect("cancel token captured");
        assert!(token.is_cancelled());
    }

    // 8. Provider that errors/panics-equivalent => denied.
    #[test]
    fn panicking_provider_fails_closed_as_denied() {
        let audit_file = TestAuditFile::new("panic_provider");
        let tool = Arc::new(RecordingTool::new(
            "test.l3",
            RiskLevel::Consequential,
            Duration::from_secs(2),
            Duration::ZERO,
        ));
        let mut reg = Registry::new();
        reg.register(tool.clone()).unwrap();

        let exec = Executor::with_estop(
            reg,
            Policy::default(),
            AuditLog::new(&audit_file.path),
            EmergencyStop::isolated(),
        );
        let res = exec.run(
            Action::new("test.l3", serde_json::json!({"target": "p"})),
            &PanickingProvider,
        );

        assert_eq!(res.outcome, RunOutcome::Denied);
        assert!(!tool.ran.load(Ordering::SeqCst));
    }

    // 9. Audit redaction of a "password" key.
    #[test]
    fn audit_redacts_password_key() {
        let audit_file = TestAuditFile::new("redact");
        let tool = Arc::new(RecordingTool::new(
            "test.l1",
            RiskLevel::ReadOnly,
            Duration::from_secs(2),
            Duration::ZERO,
        ));
        let mut reg = Registry::new();
        reg.register(tool).unwrap();

        let exec = Executor::with_estop(
            reg,
            Policy::default(),
            AuditLog::new(&audit_file.path),
            EmergencyStop::isolated(),
        );
        let provider = ScriptedProvider::new(|_| Decision::Approve);
        let res = exec.run(
            Action::new(
                "test.l1",
                serde_json::json!({"target": "user", "password": "super-secret-value"}),
            ),
            &provider,
        );

        assert!(matches!(res.outcome, RunOutcome::Completed { .. }));
        let log = fs::read_to_string(&audit_file.path).unwrap();
        assert!(!log.contains("super-secret-value"));
        assert!(log.contains("[redacted]"));
    }
}
