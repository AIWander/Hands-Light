use hands_light_core::{
    append_evidence, bytes_hash, exact_tool_coverage, now_ms, reject_caller_authority,
    runtime_data_dir, CancellationRegistry, Deadline, EvidenceRecord, OutcomeStatus, PolicyStore,
    RiskClass, StepOutcome, TicketStore, Verification, SCHEMA_VERSION,
};
use hands_light_windows as win;
use serde_json::{json, Value};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use uuid::Uuid;

#[derive(Clone)]
pub struct Server {
    data_dir: PathBuf,
    exe_dir: PathBuf,
    policy: PolicyStore,
    tickets: TicketStore,
    cancellations: CancellationRegistry,
    deterministic_test_mode: bool,
    forced_test_conflict: Arc<AtomicBool>,
    forced_test_uia_failure: Arc<AtomicBool>,
}

impl Server {
    pub fn new(data_dir: PathBuf, exe_dir: PathBuf) -> Result<Self, String> {
        let policy = PolicyStore::open_or_seed(&data_dir)?;
        let tickets = TicketStore::new(&data_dir)?;
        Ok(Self {
            data_dir,
            exe_dir,
            policy,
            tickets,
            cancellations: CancellationRegistry::default(),
            deterministic_test_mode: false,
            forced_test_conflict: Arc::new(AtomicBool::new(false)),
            forced_test_uia_failure: Arc::new(AtomicBool::new(false)),
        })
    }

    pub fn with_deterministic_test_mode(mut self) -> Self {
        self.deterministic_test_mode = true;
        self
    }

    pub fn from_environment() -> Result<Self, String> {
        let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
        let exe_dir = exe
            .parent()
            .ok_or_else(|| "executable has no parent directory".to_string())?
            .to_path_buf();
        Self::new(runtime_data_dir(), exe_dir)
    }

    pub fn tool_definitions() -> Vec<Value> {
        vec![
            tool("health", "Report Hands-Light capabilities and policy status.", json!({})),
            tool(
                "app_launch",
                "Launch a stored allowlisted application; arbitrary executable paths are unavailable.",
                json!({
                    "action_id":{"type":"string","enum":["app.fixture.launch"]},
                    "timeout_ms":{"type":"integer","minimum":0,"maximum":60000},
                    "cancel_token":{"type":"string"}
                }),
            ),
            tool(
                "window_list",
                "List server-issued stable window identities. Fixture scope is the default.",
                json!({
                    "scope":{"type":"string","enum":["fixture","all"],"default":"fixture"},
                    "timeout_ms":{"type":"integer","minimum":0,"maximum":60000},
                    "cancel_token":{"type":"string"}
                }),
            ),
            tool(
                "window_action",
                "Run a stored window action. Close returns a non-consumable ticket for a future OS-isolated broker.",
                json!({
                    "action_id":{"type":"string","enum":[
                        "window.fixture.focus","window.fixture.minimize","window.fixture.maximize",
                        "window.fixture.restore","window.fixture.close"
                    ]},
                    "timeout_ms":{"type":"integer","minimum":0,"maximum":60000},
                    "cancel_token":{"type":"string"}
                }),
            ),
            tool(
                "ui_query",
                "Discover a stable fixture UI object through Windows UI Automation.",
                json!({
                    "object_id":{"type":"string","enum":["fixture.editor","fixture.status"]},
                    "timeout_ms":{"type":"integer","minimum":0,"maximum":60000},
                    "cancel_token":{"type":"string"}
                }),
            ),
            tool(
                "ui_read",
                "Read a stable UI object through UIA ValuePattern or Name.",
                json!({
                    "object_id":{"type":"string","enum":["fixture.editor","fixture.status"]},
                    "timeout_ms":{"type":"integer","minimum":0,"maximum":60000},
                    "cancel_token":{"type":"string"}
                }),
            ),
            tool(
                "ui_action",
                "Run a stored UIA value/focus/named-shortcut action; caller raw controls are unavailable and set-value may use only its stored internal fallback.",
                json!({
                    "action_id":{"type":"string","enum":[
                        "ui.fixture.editor.set_value","ui.fixture.editor.focus",
                        "ui.fixture.editor.shortcut.save"
                    ]},
                    "value":{"type":"string","maxLength":4096},
                    "timeout_ms":{"type":"integer","minimum":0,"maximum":60000},
                    "cancel_token":{"type":"string"}
                }),
            ),
            tool(
                "capture",
                "Capture the stable fixture window to a server-owned PNG and return SHA-256 evidence.",
                json!({
                    "action_id":{"type":"string","enum":["capture.fixture.main"]},
                    "expected":{"type":"string","maxLength":4096},
                    "timeout_ms":{"type":"integer","minimum":0,"maximum":60000},
                    "cancel_token":{"type":"string"}
                }),
            ),
            tool(
                "batch",
                "Execute bounded Hands-Light steps with overall timeout, cancellation, conflict stop, and partial state.",
                json!({
                    "steps":{
                        "type":"array",
                        "minItems":1,
                        "maxItems":32,
                        "items":{
                            "type":"object",
                            "required":["tool","arguments"],
                            "properties":{
                                "tool":{"type":"string"},
                                "arguments":{"type":"object"}
                            },
                            "additionalProperties":false
                        }
                    },
                    "timeout_ms":{"type":"integer","minimum":0,"maximum":60000},
                    "cancel_token":{"type":"string"}
                }),
            ),
            tool(
                "cancel",
                "Mark an opaque run token cancelled. Active batches stop before their next side effect.",
                json!({"token":{"type":"string","minLength":1,"maxLength":128}}),
            ),
        ]
    }

    pub fn call_tool(&self, name: &str, args: Value) -> Result<Value, String> {
        reject_caller_authority(&args)?;
        let deadline = Deadline::from_args(&args);
        let cancel_token = args
            .get("cancel_token")
            .and_then(Value::as_str)
            .map(str::to_string);
        self.guard(&deadline, cancel_token.as_deref())?;
        match name {
            "health" => self.health(),
            "app_launch" => self.app_launch(args, &deadline, cancel_token.as_deref()),
            "window_list" => self.window_list(args, &deadline, cancel_token.as_deref()),
            "window_action" => self.window_action(args, &deadline, cancel_token.as_deref()),
            "ui_query" => self.ui_query(args, &deadline, cancel_token.as_deref()),
            "ui_read" => self.ui_read(args, &deadline, cancel_token.as_deref()),
            "ui_action" => self.ui_action(args, &deadline, cancel_token.as_deref()),
            "capture" => self.capture(args, &deadline, cancel_token.as_deref()),
            "batch" => self.batch(args, &deadline, cancel_token.as_deref()),
            "cancel" => {
                let token = required_str(&args, "token")?;
                self.cancellations.cancel(token);
                Ok(json!({"status":"cancelled","token":token}))
            }
            _ => Err(format!("unknown MCP tool '{name}'")),
        }
    }

    fn guard(&self, deadline: &Deadline, token: Option<&str>) -> Result<(), String> {
        deadline.check()?;
        if self.cancellations.is_cancelled(token) {
            return Err("cancelled".into());
        }
        Ok(())
    }

    fn input_conflict(&self, baseline: u32) -> Result<bool, String> {
        if self.forced_test_conflict.load(Ordering::SeqCst) {
            return Ok(true);
        }
        if self.deterministic_test_mode {
            return Ok(false);
        }
        win::conflicting_input(baseline)
    }

    fn health(&self) -> Result<Value, String> {
        let definitions = Self::tool_definitions();
        let names: Vec<String> = definitions
            .iter()
            .filter_map(|v| v.get("name").and_then(Value::as_str).map(str::to_string))
            .collect();
        Ok(json!({
            "status":"ok",
            "product":"hands-light",
            "version":env!("CARGO_PKG_VERSION"),
            "schema_version":SCHEMA_VERSION,
            "architecture":win::COMPILE_ARCH,
            "target":win::COMPILE_TARGET,
            "policy_version":self.policy.version(),
            "policy_path":self.policy.path(),
            "tool_coverage":exact_tool_coverage(&names),
            "capabilities":{
                "window":true,"uia":true,"capture":true,"cancellation":true,
                "conflicting_input":"native_get_last_input_info",
                "raw_input":"internal_policy_fallback_only",
                "ocr":"windows_media_ocr",
                "template":"staged"
            },
            "donors":{
                "uia_mcp":"9662d9e74eecf4b3431ca81c91ff565960d6687e",
                "vision_core":"8b443004c625b8d5426e2b535f1001046fbebe05"
            }
        }))
    }

    fn app_launch(
        &self,
        args: Value,
        deadline: &Deadline,
        token: Option<&str>,
    ) -> Result<Value, String> {
        let action_id = required_str(&args, "action_id")?;
        let policy = self.policy.resolve(action_id, &args)?;
        if policy.risk != RiskClass::Safe {
            return Err("app launch policy is not safe".into());
        }
        self.guard(deadline, token)?;
        let baseline = win::last_input_tick()?;
        let path = self.exe_dir.join("hands-light-fixture.exe");
        if !path.exists() {
            return Err(format!("fixture executable missing: {}", path.display()));
        }
        if self.input_conflict(baseline)? {
            return Err("user_input_conflict".into());
        }
        let pid = win::launch_fixture(&path)?;
        let started = std::time::Instant::now();
        let window = loop {
            self.guard(deadline, token)?;
            if let Some(window) = win::list_windows(true)?.into_iter().find(|w| w.pid == pid) {
                break window;
            }
            if started.elapsed() > Duration::from_secs(8) {
                return Err("timed_out waiting for launched fixture identity".into());
            }
            thread::sleep(Duration::from_millis(50));
        };
        let result = json!({"status":"verified","pid":pid,"window":window});
        self.record(
            "app_launch",
            Some(action_id),
            Some(policy.risk),
            OutcomeStatus::Verified,
            None,
            Some(result.clone()),
            Some(Verification {
                passed: true,
                method: "pid_start_hwnd_revalidation".into(),
                expected: Some(pid.to_string()),
                actual: Some(window.pid.to_string()),
            }),
            None,
            vec![],
            None,
        )?;
        Ok(result)
    }

    fn window_list(
        &self,
        args: Value,
        deadline: &Deadline,
        token: Option<&str>,
    ) -> Result<Value, String> {
        self.guard(deadline, token)?;
        let fixture_only = args
            .get("scope")
            .and_then(Value::as_str)
            .unwrap_or("fixture")
            != "all";
        let windows = win::list_windows(fixture_only)?;
        self.guard(deadline, token)?;
        Ok(json!({"status":"ok","count":windows.len(),"windows":windows}))
    }

    fn window_action(
        &self,
        args: Value,
        deadline: &Deadline,
        token: Option<&str>,
    ) -> Result<Value, String> {
        let action_id = required_str(&args, "action_id")?;
        let policy = self.policy.resolve(action_id, &args)?;
        let window = win::fixture_window()?;
        let target = target_from_window(&window);
        let prior = serde_json::to_value(&window).map_err(|e| e.to_string())?;
        if policy.risk == RiskClass::ConsequentialHandoff {
            let fixture_path = self.exe_dir.join("hands-light-fixture.exe");
            let executable_hash = file_hash(&fixture_path)?;
            let request = json!({"tool":"window_action","arguments":args,"target":window});
            let ticket = self.tickets.issue(
                &policy,
                self.policy.version(),
                request,
                &prior,
                Some(target),
                executable_hash,
                "test_fixture_unsigned".into(),
                Duration::from_secs(120),
            )?;
            return Ok(json!({
                "status":"handoff_required",
                "ticket_id":ticket.ticket_id,
                "expires_at_ms":ticket.expires_at_ms,
                "executor":"future OS-isolated interactive broker (not present in this repository)"
            }));
        }
        self.guard(deadline, token)?;
        let baseline = win::last_input_tick()?;
        if self.input_conflict(baseline)? {
            return Err("user_input_conflict".into());
        }
        let after = win::window_action(&window, &policy.operation)?;
        self.guard(deadline, token)?;
        self.record(
            "window_action",
            Some(action_id),
            Some(policy.risk),
            OutcomeStatus::Verified,
            Some(prior),
            Some(after.clone()),
            Some(Verification {
                passed: true,
                method: "win32_state_and_foreground_check".into(),
                expected: Some(policy.operation),
                actual: Some("verified".into()),
            }),
            None,
            vec![],
            None,
        )?;
        Ok(json!({"status":"verified","result":after}))
    }

    fn ui_query(
        &self,
        args: Value,
        deadline: &Deadline,
        token: Option<&str>,
    ) -> Result<Value, String> {
        let object_id = required_str(&args, "object_id")?;
        require_object(object_id)?;
        self.guard(deadline, token)?;
        let (target, element) = win::query_element(object_id)?;
        self.guard(deadline, token)?;
        Ok(json!({"status":"ok","target":target,"element":element,"source":"windows_uia"}))
    }

    fn ui_read(
        &self,
        args: Value,
        deadline: &Deadline,
        token: Option<&str>,
    ) -> Result<Value, String> {
        let object_id = required_str(&args, "object_id")?;
        require_object(object_id)?;
        self.guard(deadline, token)?;
        let value = win::read_element(object_id)?;
        self.guard(deadline, token)?;
        Ok(json!({"status":"ok","object_id":object_id,"value":value,"source":"windows_uia"}))
    }

    fn ui_action(
        &self,
        args: Value,
        deadline: &Deadline,
        token: Option<&str>,
    ) -> Result<Value, String> {
        let action_id = required_str(&args, "action_id")?;
        let policy = self.policy.resolve(action_id, &args)?;
        if policy.risk != RiskClass::Safe {
            return Err("stored UI action policy is not safe".into());
        }
        if policy.raw_input_allowed && policy.operation != "set_value" {
            return Err("raw fallback is valid only for stored set_value policy".into());
        }
        let before = win::read_element("fixture.editor")
            .ok()
            .map(|v| json!({"editor":v}));
        self.guard(deadline, token)?;
        let baseline = win::last_input_tick()?;
        if self.input_conflict(baseline)? {
            self.record(
                "ui_action",
                Some(action_id),
                Some(policy.risk),
                OutcomeStatus::AbortedUserConflict,
                before,
                None,
                None,
                None,
                vec![],
                Some(json!({"reason":"user_input_conflict","side_effect_seen":false})),
            )?;
            return Err("user_input_conflict".into());
        }
        let mut post_action_input_tick = baseline;
        let (action_backend, raw_input_used) = match policy.operation.as_str() {
            "set_value" => {
                let force_uia_failure = self.deterministic_test_mode
                    && self.forced_test_uia_failure.load(Ordering::SeqCst);
                let outcome = win::set_element_value_with_fallback(
                    "fixture.editor",
                    required_str(&args, "value")?,
                    policy.raw_input_allowed,
                    force_uia_failure,
                    baseline,
                )?;
                if outcome.raw_input_used {
                    post_action_input_tick = outcome.final_input_tick;
                }
                (outcome.backend, outcome.raw_input_used)
            }
            "focus" => {
                win::focus_element("fixture.editor")?;
                ("windows_uia_focus".to_string(), false)
            }
            "shortcut_save" => {
                win::fixture_save_shortcut()?;
                ("stored_win32_command".to_string(), false)
            }
            _ => return Err("unsupported stored UI operation".into()),
        };
        self.guard(deadline, token)?;
        if self.input_conflict(post_action_input_tick)? {
            return Err("user_input_conflict_after_possible_side_effect".into());
        }
        let actual = if policy.operation == "shortcut_save" {
            win::read_element("fixture.status")?
        } else {
            win::read_element("fixture.editor")?
        };
        let expected = if policy.operation == "set_value" {
            args.get("value")
                .and_then(Value::as_str)
                .map(str::to_string)
        } else {
            None
        };
        let passed = expected.as_ref().map(|v| v == &actual).unwrap_or(true);
        if !passed {
            return Err("post_action_verification_failed".into());
        }
        let result = json!({
            "status":"verified","action_id":action_id,"actual":actual,
            "backend":action_backend.clone(),"raw_input_used":raw_input_used
        });
        self.record(
            "ui_action",
            Some(action_id),
            Some(policy.risk),
            OutcomeStatus::Verified,
            before,
            Some(result.clone()),
            Some(Verification {
                passed,
                method: action_backend,
                expected,
                actual: Some(actual),
            }),
            None,
            vec![],
            None,
        )?;
        Ok(result)
    }

    fn capture(
        &self,
        args: Value,
        deadline: &Deadline,
        token: Option<&str>,
    ) -> Result<Value, String> {
        let action_id = required_str(&args, "action_id")?;
        let policy = self.policy.resolve(action_id, &args)?;
        self.guard(deadline, token)?;
        let artifact = win::capture_fixture(&self.data_dir.join("evidence"))?;
        self.guard(deadline, token)?;
        let expected = args
            .get("expected")
            .and_then(Value::as_str)
            .map(str::to_string);
        let actual = win::read_element("fixture.editor").ok();
        let passed = expected
            .as_ref()
            .map(|wanted| actual.as_ref().map(|v| v.contains(wanted)).unwrap_or(false))
            .unwrap_or(true);
        let verification = Verification {
            passed,
            method: "uia_state_plus_window_png".into(),
            expected,
            actual,
        };
        let status = if passed {
            OutcomeStatus::Verified
        } else {
            OutcomeStatus::Failed
        };
        self.record(
            "capture",
            Some(action_id),
            Some(policy.risk),
            status,
            None,
            None,
            Some(verification.clone()),
            Some(artifact.clone()),
            vec![],
            None,
        )?;
        if !passed {
            return Err("capture verification failed".into());
        }
        Ok(json!({"status":"verified","artifact":artifact,"verification":verification}))
    }

    fn batch(
        &self,
        args: Value,
        deadline: &Deadline,
        token: Option<&str>,
    ) -> Result<Value, String> {
        let steps = args
            .get("steps")
            .and_then(Value::as_array)
            .ok_or_else(|| "steps array required".to_string())?;
        if steps.is_empty() || steps.len() > 32 {
            return Err("batch must contain 1..32 steps".into());
        }
        let baseline = win::last_input_tick()?;
        let mut outcomes = Vec::new();
        for (index, step) in steps.iter().enumerate() {
            let stop = if let Err(e) = self.guard(deadline, token) {
                Some((OutcomeStatus::Cancelled, e))
            } else if self.input_conflict(baseline)? {
                Some((
                    OutcomeStatus::AbortedUserConflict,
                    "user_input_conflict".into(),
                ))
            } else {
                None
            };
            if let Some((status, reason)) = stop {
                let partial = json!({"status":status,"reason":reason,"completed_steps":outcomes});
                self.record(
                    "batch",
                    None,
                    None,
                    OutcomeStatus::Partial,
                    None,
                    None,
                    None,
                    None,
                    outcomes.clone(),
                    Some(partial.clone()),
                )?;
                return Ok(partial);
            }
            let name = required_str(step, "tool")?;
            if matches!(name, "batch" | "cancel") {
                return Err("nested batch/cancel steps are not allowed".into());
            }
            let mut step_args = step.get("arguments").cloned().unwrap_or_else(|| json!({}));
            if let Some(token) = token {
                step_args
                    .as_object_mut()
                    .ok_or_else(|| "step arguments must be an object".to_string())?
                    .insert("cancel_token".into(), Value::String(token.into()));
            }
            match self.call_tool(name, step_args) {
                Ok(detail) => outcomes.push(StepOutcome {
                    index,
                    tool: name.into(),
                    status: OutcomeStatus::Verified,
                    side_effect_seen: matches!(name, "app_launch" | "window_action" | "ui_action"),
                    side_effect_unknown: false,
                    detail,
                }),
                Err(error) => {
                    outcomes.push(StepOutcome {
                        index,
                        tool: name.into(),
                        status: map_error_status(&error),
                        side_effect_seen: false,
                        side_effect_unknown: matches!(name, "window_action" | "ui_action"),
                        detail: json!({"error":error}),
                    });
                    let partial = json!({"status":"partial","completed_steps":outcomes});
                    self.record(
                        "batch",
                        None,
                        None,
                        OutcomeStatus::Partial,
                        None,
                        None,
                        None,
                        None,
                        outcomes.clone(),
                        Some(partial.clone()),
                    )?;
                    return Ok(partial);
                }
            }
        }
        self.record(
            "batch",
            None,
            None,
            OutcomeStatus::Verified,
            None,
            None,
            None,
            None,
            outcomes.clone(),
            None,
        )?;
        Ok(json!({"status":"verified","steps":outcomes}))
    }

    #[allow(clippy::too_many_arguments)]
    fn record(
        &self,
        tool: &str,
        action_id: Option<&str>,
        risk: Option<RiskClass>,
        status: OutcomeStatus,
        before_state: Option<Value>,
        after_state: Option<Value>,
        verification: Option<Verification>,
        evidence: Option<hands_light_core::EvidenceRef>,
        completed_steps: Vec<StepOutcome>,
        partial_state: Option<Value>,
    ) -> Result<(), String> {
        let now = now_ms();
        append_evidence(
            &self.data_dir,
            &EvidenceRecord {
                schema_version: SCHEMA_VERSION,
                run_id: Uuid::new_v4().to_string(),
                tool: tool.into(),
                action_id: action_id.map(str::to_string),
                policy_version: self.policy.version(),
                risk,
                target: win::fixture_window().ok().map(|w| target_from_window(&w)),
                status,
                started_at_ms: now,
                ended_at_ms: now_ms(),
                before_state,
                after_state,
                verification,
                evidence,
                completed_steps,
                partial_state,
                redacted_error: None,
            },
        )
    }

    pub fn self_test(&self) -> Result<Value, String> {
        let health = self.health()?;
        if let Ok(expected_target) = std::env::var("HANDS_LIGHT_EXPECT_TARGET") {
            if health.get("target").and_then(Value::as_str) != Some(expected_target.as_str()) {
                return Err(format!(
                    "self-test target mismatch: expected {expected_target}, got {}",
                    health
                        .get("target")
                        .and_then(Value::as_str)
                        .unwrap_or("missing")
                ));
            }
        }
        let launch = self.call_tool("app_launch", json!({"action_id":"app.fixture.launch"}))?;
        let pid = launch
            .get("pid")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        let result = (|| {
            let windows = self.call_tool("window_list", json!({"scope":"fixture"}))?;
            let focus =
                self.call_tool("window_action", json!({"action_id":"window.fixture.focus"}))?;
            let query = self.call_tool("ui_query", json!({"object_id":"fixture.editor"}))?;
            let initial = self.call_tool("ui_read", json!({"object_id":"fixture.editor"}))?;
            let native_input_baseline = win::last_input_tick()?;
            let native_conflict_probe = win::conflicting_input(native_input_baseline)?;
            let set_uia = self.call_tool(
                "ui_action",
                json!({"action_id":"ui.fixture.editor.set_value","value":"vertical-slice"}),
            )?;
            let raw_value = format!("{} raw fallback Unicode Ω", win::COMPILE_ARCH);
            self.forced_test_uia_failure.store(true, Ordering::SeqCst);
            let raw_fallback_result = self.call_tool(
                "ui_action",
                json!({
                    "action_id":"ui.fixture.editor.set_value",
                    "value":raw_value.clone()
                }),
            );
            self.forced_test_uia_failure.store(false, Ordering::SeqCst);
            let raw_fallback = raw_fallback_result?;
            if raw_fallback.get("raw_input_used").and_then(Value::as_bool) != Some(true) {
                return Err("deterministic UIA fault did not enter guarded raw fallback".into());
            }
            let after_raw = self.call_tool("ui_read", json!({"object_id":"fixture.editor"}))?;
            if after_raw.get("value").and_then(Value::as_str) != Some(raw_value.as_str()) {
                return Err("guarded Unicode SendInput value verification failed".into());
            }
            let shortcut = self.call_tool(
                "ui_action",
                json!({"action_id":"ui.fixture.editor.shortcut.save"}),
            )?;
            let status = self.call_tool("ui_read", json!({"object_id":"fixture.status"}))?;
            let capture = self.call_tool(
                "capture",
                json!({
                    "action_id":"capture.fixture.main",
                    "expected":raw_value
                }),
            )?;
            let capture_path = capture
                .pointer("/artifact/path")
                .and_then(Value::as_str)
                .ok_or_else(|| "self-test capture path missing".to_string())?;
            let ocr = win::ocr_image(Path::new(capture_path))?;
            if ocr.backend != "windows_media_ocr" || ocr.text.trim().is_empty() {
                return Err("native Windows.Media.Ocr returned no fixture text".into());
            }
            if !ocr.text.to_ascii_lowercase().contains("fixture") {
                return Err(format!(
                    "native OCR did not contain expected fixture text: {}",
                    ocr.text
                ));
            }
            let batch = self.call_tool(
                "batch",
                json!({"steps":[
                    {"tool":"ui_read","arguments":{"object_id":"fixture.editor"}},
                    {"tool":"ui_read","arguments":{"object_id":"fixture.status"}}
                ]}),
            )?;
            let close_handoff =
                self.call_tool("window_action", json!({"action_id":"window.fixture.close"}))?;
            if close_handoff.get("status").and_then(Value::as_str) != Some("handoff_required") {
                return Err("consequential close did not stop at handoff".into());
            }
            let timeout = self
                .call_tool("window_list", json!({"timeout_ms":0}))
                .unwrap_err();
            self.cancellations.cancel("pre-cancelled");
            let cancelled = self
                .call_tool("window_list", json!({"cancel_token":"pre-cancelled"}))
                .unwrap_err();
            self.forced_test_conflict.store(true, Ordering::SeqCst);
            let conflict = self
                .call_tool(
                    "ui_action",
                    json!({"action_id":"ui.fixture.editor.set_value","value":"must-not-apply"}),
                )
                .unwrap_err();
            self.forced_test_conflict.store(false, Ordering::SeqCst);
            let after_conflict =
                self.call_tool("ui_read", json!({"object_id":"fixture.editor"}))?;
            Ok(json!({
                "health":health,"launch":launch,"windows":windows,"focus":focus,
                "query":query,"initial":initial,
                "native_input_probe":{
                    "baseline":native_input_baseline,"conflicting":native_conflict_probe,
                    "backend":"GetLastInputInfo"
                },
                "set_uia":set_uia,"raw_fallback":raw_fallback,"after_raw":after_raw,
                "shortcut":shortcut,"status":status,"capture":capture,"ocr":ocr,"batch":batch,
                "close_handoff":close_handoff,
                "timeout":timeout,"cancelled":cancelled,"conflict":conflict,"after_conflict":after_conflict
            }))
        })();
        if let Ok(window) = win::list_windows(true).and_then(|v| {
            v.into_iter()
                .find(|w| w.pid as u64 == pid)
                .ok_or_else(|| "fixture cleanup window missing".into())
        }) {
            let _ = win::window_action(&window, "close");
        }
        result.map(|details| json!({"status":"pass","details":details}))
    }
}

fn tool(name: &str, description: &str, properties: Value) -> Value {
    json!({
        "name":name,
        "description":description,
        "inputSchema":{"type":"object","properties":properties,"additionalProperties":false}
    })
}

fn required_str<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("'{key}' string is required"))
}

fn require_object(object_id: &str) -> Result<(), String> {
    if matches!(object_id, "fixture.editor" | "fixture.status") {
        Ok(())
    } else {
        Err("unknown_blocked: object_id is not registered".into())
    }
}

fn target_from_window(window: &win::WindowRecord) -> hands_light_core::TargetIdentity {
    hands_light_core::TargetIdentity {
        stable_id: window.stable_id.clone(),
        pid: window.pid,
        process_start_ticks: window.process_start_ticks,
        hwnd: window.hwnd.clone(),
        automation_id: None,
        control_type: Some("Window".into()),
    }
}

fn file_hash(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("read {} for hash: {e}", path.display()))?;
    Ok(bytes_hash(&bytes))
}

fn map_error_status(error: &str) -> OutcomeStatus {
    if error.contains("timed_out") {
        OutcomeStatus::TimedOut
    } else if error.contains("cancelled") {
        OutcomeStatus::Cancelled
    } else if error.contains("user_input_conflict") {
        OutcomeStatus::AbortedUserConflict
    } else if error.contains("blocked") {
        OutcomeStatus::Blocked
    } else {
        OutcomeStatus::Failed
    }
}

pub fn run_stdio(server: Server) -> Result<(), String> {
    let stdout = Arc::new(Mutex::new(io::stdout()));
    let mut workers = Vec::new();
    for line in io::stdin().lock().lines() {
        let line = line.map_err(|e| format!("read stdin: {e}"))?;
        if line.trim().is_empty() {
            continue;
        }
        let request: Value = match serde_json::from_str(&line) {
            Ok(value) => value,
            Err(error) => {
                write_json(
                    &stdout,
                    &json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":error.to_string()}}),
                )?;
                continue;
            }
        };
        let method = request.get("method").and_then(Value::as_str).unwrap_or("");
        if method == "notifications/initialized" {
            continue;
        }
        if method == "notifications/cancelled" {
            if let Some(id) = request.pointer("/params/requestId") {
                server.cancellations.cancel(&id.to_string());
            }
            continue;
        }
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        match method {
            "initialize" => write_json(
                &stdout,
                &json!({
                    "jsonrpc":"2.0","id":id,"result":{
                        "protocolVersion":"2024-11-05","capabilities":{"tools":{}},
                        "serverInfo":{"name":"hands-light","version":env!("CARGO_PKG_VERSION")}
                    }
                }),
            )?,
            "tools/list" => write_json(
                &stdout,
                &json!({
                    "jsonrpc":"2.0","id":id,"result":{"tools":Server::tool_definitions()}
                }),
            )?,
            "tools/call" => {
                let server = server.clone();
                let stdout = stdout.clone();
                let request_id = id.clone();
                workers.push(thread::spawn(move || {
                    let name = request.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
                    let args = request.pointer("/params/arguments").cloned().unwrap_or_else(|| json!({}));
                    let response = match server.call_tool(name, args) {
                        Ok(result) => json!({"jsonrpc":"2.0","id":request_id,"result":{"content":[{"type":"text","text":result.to_string()}]}}),
                        Err(error) => json!({"jsonrpc":"2.0","id":request_id,"result":{"isError":true,"content":[{"type":"text","text":error}]}}),
                    };
                    let _ = write_json(&stdout, &response);
                }));
            }
            _ => write_json(
                &stdout,
                &json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"method not found"}}),
            )?,
        }
    }
    for worker in workers {
        let _ = worker.join();
    }
    Ok(())
}

fn write_json(stdout: &Arc<Mutex<io::Stdout>>, value: &Value) -> Result<(), String> {
    let mut out = stdout.lock().unwrap();
    serde_json::to_writer(&mut *out, value).map_err(|e| format!("write JSON: {e}"))?;
    out.write_all(b"\n")
        .map_err(|e| format!("write newline: {e}"))?;
    out.flush().map_err(|e| format!("flush stdout: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_schema_is_exact_and_unique() {
        let definitions = Server::tool_definitions();
        let names: Vec<String> = definitions
            .iter()
            .map(|v| v["name"].as_str().unwrap().to_string())
            .collect();
        let coverage = exact_tool_coverage(&names);
        assert_eq!(coverage["actual"], 10);
        assert_eq!(coverage["missing"], 0);
        assert_eq!(coverage["extra"], 0);
        assert_eq!(coverage["duplicate"], 0);
        assert_eq!(hands_light_core::public_tool_names().len(), 10);
    }

    #[test]
    fn unknown_tool_and_authorization_fields_fail() {
        let dir = tempfile::tempdir().unwrap();
        let server = Server::new(dir.path().to_path_buf(), dir.path().to_path_buf()).unwrap();
        assert!(server.call_tool("shell", json!({})).is_err());
        assert!(server
            .call_tool(
                "window_action",
                json!({"action_id":"window.fixture.close","confirm":true})
            )
            .is_err());
        assert!(server
            .call_tool(
                "ui_action",
                json!({"action_id":"raw.input.fallback","raw":true})
            )
            .is_err());
    }

    #[test]
    fn approval_execution_surface_is_absent() {
        let main_source = include_str!("main.rs");
        let server_source = include_str!("lib.rs");
        assert!(!main_source.contains("Some(\"approve\")"));
        assert!(!main_source.contains(concat!("--", "ticket")));
        assert!(!server_source.contains(concat!("pub fn approve_", "interactive")));
        assert!(Server::tool_definitions()
            .iter()
            .all(|tool| tool.get("name").and_then(Value::as_str) != Some("approve")));
    }

    #[test]
    fn raw_fallback_permission_is_stored_and_not_caller_selectable() {
        let dir = tempfile::tempdir().unwrap();
        let server = Server::new(dir.path().to_path_buf(), dir.path().to_path_buf()).unwrap();
        let set_value = server.policy.lookup("ui.fixture.editor.set_value").unwrap();
        assert!(set_value.raw_input_allowed);
        assert_eq!(set_value.operation, "set_value");
        let schema = serde_json::to_string(&Server::tool_definitions()).unwrap();
        for forbidden in ["allow_raw", "raw_input", "force_uia_failure"] {
            assert!(!schema.contains(&format!("\"{forbidden}\"")));
        }
    }

    #[test]
    fn health_uses_compile_time_architecture_and_target() {
        let dir = tempfile::tempdir().unwrap();
        let server = Server::new(dir.path().to_path_buf(), dir.path().to_path_buf()).unwrap();
        let health = server.health().unwrap();
        assert_eq!(
            health.get("architecture").and_then(Value::as_str),
            Some(win::COMPILE_ARCH)
        );
        assert_eq!(
            health.get("target").and_then(Value::as_str),
            Some(win::COMPILE_TARGET)
        );
    }
}
