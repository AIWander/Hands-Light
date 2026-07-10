use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub const SCHEMA_VERSION: u32 = 1;
pub const POLICY_VERSION: u32 = 2;
pub const DEFAULT_TIMEOUT_MS: u64 = 10_000;
pub const MAX_TIMEOUT_MS: u64 = 60_000;

pub type CoreResult<T> = Result<T, String>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RiskClass {
    Safe,
    ConsequentialHandoff,
    DestructiveBlocked,
    UnknownBlocked,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PolicyRecord {
    pub action_id: String,
    pub stable_target: String,
    pub operation: String,
    pub risk: RiskClass,
    pub allowed_parameter_keys: Vec<String>,
    pub raw_input_allowed: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActionPolicyFile {
    pub schema_version: u32,
    pub policy_version: u32,
    pub actions: Vec<PolicyRecord>,
}

impl ActionPolicyFile {
    pub fn fixture_defaults() -> Self {
        let safe = RiskClass::Safe;
        Self {
            schema_version: SCHEMA_VERSION,
            policy_version: POLICY_VERSION,
            actions: vec![
                policy(
                    "app.fixture.launch",
                    "fixture.app",
                    "launch",
                    safe.clone(),
                    &[],
                ),
                policy(
                    "window.fixture.focus",
                    "fixture.main",
                    "focus",
                    safe.clone(),
                    &[],
                ),
                policy(
                    "window.fixture.minimize",
                    "fixture.main",
                    "minimize",
                    safe.clone(),
                    &[],
                ),
                policy(
                    "window.fixture.maximize",
                    "fixture.main",
                    "maximize",
                    safe.clone(),
                    &[],
                ),
                policy(
                    "window.fixture.restore",
                    "fixture.main",
                    "restore",
                    safe.clone(),
                    &[],
                ),
                policy(
                    "window.fixture.close",
                    "fixture.main",
                    "close",
                    RiskClass::ConsequentialHandoff,
                    &[],
                ),
                PolicyRecord {
                    action_id: "ui.fixture.editor.set_value".into(),
                    stable_target: "fixture.editor".into(),
                    operation: "set_value".into(),
                    risk: safe.clone(),
                    allowed_parameter_keys: vec!["value".into()],
                    // Server-owned permission for a bounded fallback after UIA failure.
                    // It is not a caller argument and cannot be changed through MCP.
                    raw_input_allowed: true,
                },
                policy(
                    "ui.fixture.editor.focus",
                    "fixture.editor",
                    "focus",
                    safe.clone(),
                    &[],
                ),
                policy(
                    "ui.fixture.editor.shortcut.save",
                    "fixture.editor",
                    "shortcut_save",
                    safe.clone(),
                    &[],
                ),
                policy(
                    "capture.fixture.main",
                    "fixture.main",
                    "capture",
                    safe,
                    &["expected"],
                ),
                PolicyRecord {
                    action_id: "raw.input.fallback".into(),
                    stable_target: "none".into(),
                    operation: "raw_input".into(),
                    risk: RiskClass::UnknownBlocked,
                    allowed_parameter_keys: vec![],
                    raw_input_allowed: false,
                },
            ],
        }
    }
}

fn policy(
    id: &str,
    target: &str,
    operation: &str,
    risk: RiskClass,
    allowed: &[&str],
) -> PolicyRecord {
    PolicyRecord {
        action_id: id.into(),
        stable_target: target.into(),
        operation: operation.into(),
        risk,
        allowed_parameter_keys: allowed.iter().map(|v| (*v).to_string()).collect(),
        raw_input_allowed: false,
    }
}

#[derive(Clone)]
pub struct PolicyStore {
    path: PathBuf,
    policy: ActionPolicyFile,
}

impl PolicyStore {
    pub fn open_or_seed(data_dir: &Path) -> CoreResult<Self> {
        fs::create_dir_all(data_dir).map_err(|e| format!("create data dir: {e}"))?;
        let path = data_dir.join("action_policy.json");
        if !path.exists() {
            let policy = ActionPolicyFile::fixture_defaults();
            atomic_write_json(&path, &policy)?;
        }
        let bytes = fs::read(&path).map_err(|e| format!("read policy: {e}"))?;
        let policy: ActionPolicyFile =
            serde_json::from_slice(&bytes).map_err(|e| format!("parse policy: {e}"))?;
        if policy.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "unsupported policy schema {}",
                policy.schema_version
            ));
        }
        if policy.policy_version != POLICY_VERSION {
            return Err(format!(
                "unsupported policy version {}; expected {}",
                policy.policy_version, POLICY_VERSION
            ));
        }
        Ok(Self { path, policy })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn version(&self) -> u32 {
        self.policy.policy_version
    }

    pub fn resolve(&self, action_id: &str, args: &Value) -> CoreResult<PolicyRecord> {
        reject_caller_authority(args)?;
        let Some(record) = self
            .policy
            .actions
            .iter()
            .find(|r| r.action_id == action_id)
        else {
            return Err("unknown_blocked: action_id is not positively allowlisted".into());
        };
        if matches!(
            record.risk,
            RiskClass::UnknownBlocked | RiskClass::DestructiveBlocked
        ) {
            return Err(format!(
                "{:?}: action is blocked by stored policy",
                record.risk
            ));
        }
        if let Some(obj) = args.as_object() {
            let infrastructure = ["action_id", "timeout_ms", "cancel_token"];
            for key in obj.keys() {
                if !infrastructure.contains(&key.as_str())
                    && !record.allowed_parameter_keys.iter().any(|v| v == key)
                {
                    return Err(format!("parameter '{key}' is not allowed for {action_id}"));
                }
            }
        }
        Ok(record.clone())
    }

    pub fn lookup(&self, action_id: &str) -> Option<PolicyRecord> {
        self.policy
            .actions
            .iter()
            .find(|r| r.action_id == action_id)
            .cloned()
    }
}

pub fn reject_caller_authority(value: &Value) -> CoreResult<()> {
    const FORBIDDEN: &[&str] = &[
        "confirm",
        "confirmed",
        "force",
        "approved",
        "approval",
        "risk",
        "allow_raw",
        "raw",
        "raw_input",
        "fallback_mode",
        "x",
        "y",
        "keys",
        "executable",
        "path",
        "selector",
        "hwnd",
    ];
    fn walk(v: &Value, forbidden: &[&str]) -> Option<String> {
        match v {
            Value::Object(map) => map.iter().find_map(|(k, v)| {
                if forbidden.contains(&k.as_str()) {
                    Some(k.clone())
                } else {
                    walk(v, forbidden)
                }
            }),
            Value::Array(values) => values.iter().find_map(|v| walk(v, forbidden)),
            _ => None,
        }
    }
    if let Some(key) = walk(value, FORBIDDEN) {
        return Err(format!(
            "caller_authority_rejected: parameter '{key}' cannot authorize or weaken policy"
        ));
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeStatus {
    Verified,
    Blocked,
    HandoffRequired,
    TimedOut,
    Cancelled,
    AbortedUserConflict,
    Partial,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TargetIdentity {
    pub stable_id: String,
    pub pid: u32,
    pub process_start_ticks: u64,
    pub hwnd: String,
    pub automation_id: Option<String>,
    pub control_type: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Verification {
    pub passed: bool,
    pub method: String,
    pub expected: Option<String>,
    pub actual: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EvidenceRef {
    pub path: String,
    pub sha256: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StepOutcome {
    pub index: usize,
    pub tool: String,
    pub status: OutcomeStatus,
    pub side_effect_seen: bool,
    pub side_effect_unknown: bool,
    pub detail: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EvidenceRecord {
    pub schema_version: u32,
    pub run_id: String,
    pub tool: String,
    pub action_id: Option<String>,
    pub policy_version: u32,
    pub risk: Option<RiskClass>,
    pub target: Option<TargetIdentity>,
    pub status: OutcomeStatus,
    pub started_at_ms: u64,
    pub ended_at_ms: u64,
    pub before_state: Option<Value>,
    pub after_state: Option<Value>,
    pub verification: Option<Verification>,
    pub evidence: Option<EvidenceRef>,
    pub completed_steps: Vec<StepOutcome>,
    pub partial_state: Option<Value>,
    pub redacted_error: Option<String>,
}

pub fn append_evidence(data_dir: &Path, record: &EvidenceRecord) -> CoreResult<()> {
    fs::create_dir_all(data_dir).map_err(|e| format!("create evidence dir: {e}"))?;
    let path = data_dir.join("evidence.jsonl");
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("open evidence: {e}"))?;
    serde_json::to_writer(&mut file, record).map_err(|e| format!("write evidence: {e}"))?;
    file.write_all(b"\n")
        .map_err(|e| format!("finish evidence: {e}"))?;
    file.sync_data().map_err(|e| format!("sync evidence: {e}"))
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TicketStatus {
    Pending,
    Consumed,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HandoffTicket {
    pub schema_version: u32,
    pub ticket_id: String,
    pub action_id: String,
    pub stable_target: String,
    pub target_identity: Option<TargetIdentity>,
    pub executable_sha256: String,
    pub signer_identity: String,
    pub parameter_hash: String,
    pub prior_state_hash: String,
    pub policy_version: u32,
    pub request: Value,
    pub created_at_ms: u64,
    pub expires_at_ms: u64,
    pub status: TicketStatus,
    pub executor: String,
    pub final_error: Option<String>,
}

#[derive(Clone)]
pub struct TicketStore {
    dir: PathBuf,
}

impl TicketStore {
    pub fn new(data_dir: &Path) -> CoreResult<Self> {
        let dir = data_dir.join("tickets");
        fs::create_dir_all(&dir).map_err(|e| format!("create ticket dir: {e}"))?;
        Ok(Self { dir })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn issue(
        &self,
        policy: &PolicyRecord,
        policy_version: u32,
        request: Value,
        prior_state: &Value,
        target_identity: Option<TargetIdentity>,
        executable_sha256: String,
        signer_identity: String,
        ttl: Duration,
    ) -> CoreResult<HandoffTicket> {
        let now = now_ms();
        let ticket = HandoffTicket {
            schema_version: SCHEMA_VERSION,
            ticket_id: Uuid::new_v4().to_string(),
            action_id: policy.action_id.clone(),
            stable_target: policy.stable_target.clone(),
            target_identity,
            executable_sha256,
            signer_identity,
            parameter_hash: value_hash(&request),
            prior_state_hash: value_hash(prior_state),
            policy_version,
            request,
            created_at_ms: now,
            expires_at_ms: now + ttl.as_millis() as u64,
            status: TicketStatus::Pending,
            executor: "future_os_isolated_interactive_broker_not_in_repo".into(),
            final_error: None,
        };
        let path = self.path(&ticket.ticket_id);
        atomic_write_json(&path, &ticket)?;
        Ok(ticket)
    }

    pub fn load(&self, ticket_id: &str) -> CoreResult<HandoffTicket> {
        let bytes = fs::read(self.path(ticket_id)).map_err(|e| format!("read ticket: {e}"))?;
        let ticket: HandoffTicket =
            serde_json::from_slice(&bytes).map_err(|e| format!("parse ticket: {e}"))?;
        if ticket.status != TicketStatus::Pending {
            return Err("ticket_not_pending".into());
        }
        if now_ms() > ticket.expires_at_ms {
            return Err("ticket_expired".into());
        }
        if value_hash(&ticket.request) != ticket.parameter_hash {
            return Err("ticket_parameter_hash_mismatch".into());
        }
        Ok(ticket)
    }

    fn path(&self, ticket_id: &str) -> PathBuf {
        self.dir.join(format!("{ticket_id}.json"))
    }
}

#[derive(Clone, Default)]
pub struct CancellationRegistry {
    cancelled: Arc<Mutex<HashSet<String>>>,
}

impl CancellationRegistry {
    pub fn cancel(&self, token: &str) {
        self.cancelled.lock().unwrap().insert(token.to_string());
    }

    pub fn is_cancelled(&self, token: Option<&str>) -> bool {
        token
            .map(|v| self.cancelled.lock().unwrap().contains(v))
            .unwrap_or(false)
    }
}

pub struct Deadline {
    started: Instant,
    limit: Duration,
}

impl Deadline {
    pub fn from_args(args: &Value) -> Self {
        let requested = args
            .get("timeout_ms")
            .and_then(Value::as_u64)
            .unwrap_or(DEFAULT_TIMEOUT_MS)
            .min(MAX_TIMEOUT_MS);
        Self {
            started: Instant::now(),
            limit: Duration::from_millis(requested),
        }
    }

    pub fn check(&self) -> CoreResult<()> {
        if self.started.elapsed() >= self.limit {
            Err("timed_out".into())
        } else {
            Ok(())
        }
    }
}

pub fn runtime_data_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("HANDS_LIGHT_DATA_DIR") {
        return PathBuf::from(path);
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Hands-Light")
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn value_hash(value: &Value) -> String {
    let bytes = serde_json::to_vec(value).unwrap_or_default();
    bytes_hash(&bytes)
}

pub fn bytes_hash(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect()
}

fn atomic_write_json<T: Serialize>(path: &Path, value: &T) -> CoreResult<()> {
    let parent = path
        .parent()
        .ok_or_else(|| "path has no parent".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("create parent: {e}"))?;
    let temp = parent.join(format!(".{}.tmp", Uuid::new_v4()));
    let mut file = File::create(&temp).map_err(|e| format!("create temp: {e}"))?;
    serde_json::to_writer_pretty(&mut file, value).map_err(|e| format!("write temp: {e}"))?;
    file.sync_all().map_err(|e| format!("sync temp: {e}"))?;
    fs::rename(&temp, path).map_err(|e| format!("rename temp: {e}"))
}

pub fn public_tool_names() -> Vec<&'static str> {
    vec![
        "health",
        "app_launch",
        "window_list",
        "window_action",
        "ui_query",
        "ui_read",
        "ui_action",
        "capture",
        "batch",
        "cancel",
    ]
}

pub fn exact_tool_coverage(actual: &[String]) -> BTreeMap<&'static str, usize> {
    let expected = public_tool_names();
    let expected_set: HashSet<_> = expected.iter().copied().collect();
    let actual_set: HashSet<_> = actual.iter().map(String::as_str).collect();
    BTreeMap::from([
        ("expected", expected.len()),
        ("actual", actual.len()),
        ("missing", expected_set.difference(&actual_set).count()),
        ("extra", actual_set.difference(&expected_set).count()),
        ("duplicate", actual.len().saturating_sub(actual_set.len())),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn policy_is_positive_allowlist_and_unknown_blocks() {
        let dir = tempfile::tempdir().unwrap();
        let store = PolicyStore::open_or_seed(dir.path()).unwrap();
        assert_eq!(
            store
                .resolve(
                    "ui.fixture.editor.set_value",
                    &json!({"action_id":"ui.fixture.editor.set_value","value":"ok"})
                )
                .unwrap()
                .risk,
            RiskClass::Safe
        );
        assert!(store.resolve("ui.anything.click", &json!({})).is_err());
        assert!(store.resolve("raw.input.fallback", &json!({})).is_err());
    }

    #[test]
    fn caller_authority_flags_are_rejected_recursively() {
        for key in ["confirm", "force", "approved", "risk", "raw", "x", "keys"] {
            let mut inner = serde_json::Map::new();
            inner.insert(key.into(), Value::Bool(true));
            assert!(reject_caller_authority(&json!({"nested":Value::Object(inner)})).is_err());
        }
    }

    #[test]
    fn ticket_is_bound_but_not_consumable_in_this_repo() {
        let dir = tempfile::tempdir().unwrap();
        let store = TicketStore::new(dir.path()).unwrap();
        let policy = policy(
            "window.fixture.close",
            "fixture.main",
            "close",
            RiskClass::ConsequentialHandoff,
            &[],
        );
        let ticket = store
            .issue(
                &policy,
                1,
                json!({"tool":"window_action"}),
                &json!({"open":true}),
                None,
                "fixture-hash".into(),
                "test_fixture_unsigned".into(),
                Duration::from_secs(30),
            )
            .unwrap();
        let loaded = store.load(&ticket.ticket_id).unwrap();
        assert_eq!(loaded.parameter_hash, value_hash(&loaded.request));
        assert_eq!(
            loaded.executor,
            "future_os_isolated_interactive_broker_not_in_repo"
        );
    }

    #[test]
    fn cancellation_and_zero_deadline_stop() {
        let registry = CancellationRegistry::default();
        registry.cancel("run-1");
        assert!(registry.is_cancelled(Some("run-1")));
        let deadline = Deadline::from_args(&json!({"timeout_ms":0}));
        assert!(deadline.check().is_err());
    }

    #[test]
    fn coverage_is_exact() {
        let actual: Vec<String> = public_tool_names()
            .into_iter()
            .map(str::to_string)
            .collect();
        let result = exact_tool_coverage(&actual);
        assert_eq!(result["missing"], 0);
        assert_eq!(result["extra"], 0);
        assert_eq!(result["duplicate"], 0);
        assert_eq!(result["actual"], 10);
    }
}
