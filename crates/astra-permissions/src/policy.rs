use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum RiskLevel {
    ReadOnly = 1,
    Reversible = 2,
    Consequential = 3,
    Critical = 4,
}

impl RiskLevel {
    pub fn as_u8(self) -> u8 {
        self as u8
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Action {
    pub tool: String,
    pub args: serde_json::Value,
}

impl Action {
    pub fn new(tool: impl Into<String>, args: serde_json::Value) -> Self {
        Self {
            tool: tool.into(),
            args,
        }
    }

    /// Canonical SHA-256 hex digest over `{"tool", "args"}`.
    /// Because `serde_json` uses `BTreeMap` (without `preserve_order`), key ordering is canonical.
    pub fn hash(&self) -> String {
        let canonical = serde_json::json!({
            "tool": &self.tool,
            "args": &self.args,
        });
        let bytes = serde_json::to_vec(&canonical).expect("canonical JSON serialization");
        let digest = Sha256::digest(&bytes);
        hex_lower(&digest)
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[derive(Debug, Clone)]
pub struct ApprovalRequest {
    pub tool: String,
    pub args: serde_json::Value,
    pub risk: RiskLevel,
    pub action_hash: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Approve,
    ApproveTyped(String),
    Deny,
}

pub trait ApprovalProvider {
    fn request(&self, req: &ApprovalRequest) -> Decision;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyDecision {
    AutoAllowed,
    Approved,
    Denied,
}

#[derive(Debug, Clone, Default)]
pub struct Policy {
    pub ask_on_reversible: bool,
}

impl Policy {
    pub fn new(ask_on_reversible: bool) -> Self {
        Self { ask_on_reversible }
    }

    /// Evaluates policy for `action` without caching approvals.
    /// Fail-closed: provider panics or invalid decisions resolve to `PolicyDecision::Denied`.
    pub fn evaluate(
        &self,
        action: &Action,
        action_hash: &str,
        risk: RiskLevel,
        reason: &str,
        provider: &dyn ApprovalProvider,
    ) -> PolicyDecision {
        match risk {
            RiskLevel::ReadOnly => PolicyDecision::AutoAllowed,
            RiskLevel::Reversible if !self.ask_on_reversible => PolicyDecision::AutoAllowed,
            RiskLevel::Reversible | RiskLevel::Consequential => {
                let req = ApprovalRequest {
                    tool: action.tool.clone(),
                    args: action.args.clone(),
                    risk,
                    action_hash: action_hash.to_string(),
                    reason: reason.to_string(),
                };
                match call_provider_fail_closed(provider, &req) {
                    Decision::Approve => PolicyDecision::Approved,
                    Decision::ApproveTyped(typed) if typed == action.tool => {
                        PolicyDecision::Approved
                    }
                    Decision::ApproveTyped(_) | Decision::Deny => PolicyDecision::Denied,
                }
            }
            RiskLevel::Critical => {
                let req = ApprovalRequest {
                    tool: action.tool.clone(),
                    args: action.args.clone(),
                    risk,
                    action_hash: action_hash.to_string(),
                    reason: reason.to_string(),
                };
                match call_provider_fail_closed(provider, &req) {
                    Decision::ApproveTyped(typed) if typed == action.tool => {
                        PolicyDecision::Approved
                    }
                    Decision::Approve | Decision::ApproveTyped(_) | Decision::Deny => {
                        PolicyDecision::Denied
                    }
                }
            }
        }
    }
}

fn call_provider_fail_closed(provider: &dyn ApprovalProvider, req: &ApprovalRequest) -> Decision {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| provider.request(req)))
        .unwrap_or(Decision::Deny)
}
