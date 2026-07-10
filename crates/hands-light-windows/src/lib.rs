#![allow(non_upper_case_globals)]

use hands_light_core::{bytes_hash, EvidenceRef, TargetIdentity};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

pub const FIXTURE_TITLE: &str = "Hands-Light Fixture {7D90E8B7-FA78-4F66-9856-4EA768943A28}";
pub const FIXTURE_EDITOR_ID: &str = "1001";
pub const FIXTURE_STATUS_ID: &str = "1003";
pub const FIXTURE_SAVE_COMMAND: usize = 1002;
pub const COMPILE_ARCH: &str = std::env::consts::ARCH;

#[cfg(target_arch = "aarch64")]
pub const COMPILE_TARGET: &str = "aarch64-pc-windows-msvc";
#[cfg(target_arch = "x86_64")]
pub const COMPILE_TARGET: &str = "x86_64-pc-windows-msvc";
#[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
pub const COMPILE_TARGET: &str = "unsupported-pc-windows-msvc";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SetValueOutcome {
    pub backend: String,
    pub raw_input_used: bool,
    pub final_input_tick: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OcrEvidence {
    pub backend: String,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WindowRecord {
    pub stable_id: String,
    pub title: String,
    pub class_name: String,
    pub pid: u32,
    pub process_start_ticks: u64,
    pub hwnd: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub visible: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ElementRecord {
    pub stable_id: String,
    pub name: String,
    pub automation_id: String,
    pub control_type: String,
    pub class_name: String,
    pub enabled: bool,
    pub visible: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[cfg(windows)]
mod imp {
    use super::*;
    use screenshots::Screen;
    use windows::{
        core::BSTR,
        Graphics::Imaging::BitmapDecoder,
        Media::Ocr::OcrEngine,
        Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
        Win32::Foundation::*,
        Win32::System::Com::*,
        Win32::System::Threading::*,
        Win32::UI::Accessibility::*,
        Win32::UI::Input::KeyboardAndMouse::*,
        Win32::UI::WindowsAndMessaging::*,
    };

    fn process_start_ticks(pid: u32) -> u64 {
        unsafe {
            let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return 0;
            };
            let mut created = FILETIME::default();
            let mut exited = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            let result = GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user);
            let _ = CloseHandle(handle);
            if result.is_ok() {
                ((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64
            } else {
                0
            }
        }
    }

    unsafe extern "system" fn enum_callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let records = &mut *(lparam.0 as *mut Vec<WindowRecord>);
        if !IsWindowVisible(hwnd).as_bool() {
            return TRUE;
        }
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return TRUE;
        }
        let mut title = vec![0u16; len as usize + 1];
        let actual = GetWindowTextW(hwnd, &mut title);
        let title = String::from_utf16_lossy(&title[..actual as usize]);
        if title.is_empty() {
            return TRUE;
        }
        let mut class_buf = [0u16; 256];
        let class_len = GetClassNameW(hwnd, &mut class_buf);
        let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);
        let mut rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let start = process_start_ticks(pid);
        records.push(WindowRecord {
            stable_id: if title == FIXTURE_TITLE {
                "fixture.main".into()
            } else {
                format!("window:{pid}:{start}:{:X}", hwnd.0 as usize)
            },
            title,
            class_name,
            pid,
            process_start_ticks: start,
            hwnd: format!("{:X}", hwnd.0 as usize),
            x: rect.left,
            y: rect.top,
            width: rect.right - rect.left,
            height: rect.bottom - rect.top,
            visible: true,
        });
        TRUE
    }

    pub fn list_windows(fixture_only: bool) -> Result<Vec<WindowRecord>, String> {
        let mut records: Vec<WindowRecord> = Vec::new();
        unsafe {
            EnumWindows(Some(enum_callback), LPARAM(&mut records as *mut _ as isize))
                .map_err(|e| format!("EnumWindows: {e}"))?;
        }
        if fixture_only {
            records.retain(|w| w.title == FIXTURE_TITLE);
        }
        Ok(records)
    }

    fn parse_hwnd(record: &WindowRecord) -> Result<HWND, String> {
        let raw = usize::from_str_radix(&record.hwnd, 16)
            .map_err(|e| format!("invalid stored hwnd: {e}"))?;
        let hwnd = HWND(raw as *mut std::ffi::c_void);
        unsafe {
            if !IsWindow(hwnd).as_bool() {
                return Err("stale_window_id: HWND no longer exists".into());
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid != record.pid || process_start_ticks(pid) != record.process_start_ticks {
                return Err("stale_window_id: process identity changed".into());
            }
        }
        Ok(hwnd)
    }

    pub fn fixture_window() -> Result<WindowRecord, String> {
        list_windows(true)?
            .into_iter()
            .next()
            .ok_or_else(|| "fixture window not found".into())
    }

    pub fn wait_for_fixture(timeout: Duration) -> Result<WindowRecord, String> {
        let start = Instant::now();
        loop {
            if let Ok(window) = fixture_window() {
                return Ok(window);
            }
            if start.elapsed() >= timeout {
                return Err("timed_out waiting for fixture window".into());
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    pub fn launch_fixture(path: &Path) -> Result<u32, String> {
        let child = Command::new(path)
            .spawn()
            .map_err(|e| format!("launch fixture: {e}"))?;
        Ok(child.id())
    }

    pub fn window_action(record: &WindowRecord, operation: &str) -> Result<Value, String> {
        let hwnd = parse_hwnd(record)?;
        unsafe {
            match operation {
                "focus" => {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let current_thread = GetCurrentThreadId();
                    let target_thread = GetWindowThreadProcessId(hwnd, None);
                    let foreground = GetForegroundWindow();
                    let foreground_thread = if foreground.0.is_null() {
                        0
                    } else {
                        GetWindowThreadProcessId(foreground, None)
                    };
                    let attached_target = target_thread != 0
                        && target_thread != current_thread
                        && AttachThreadInput(current_thread, target_thread, true).as_bool();
                    let attached_foreground = foreground_thread != 0
                        && foreground_thread != current_thread
                        && foreground_thread != target_thread
                        && AttachThreadInput(current_thread, foreground_thread, true).as_bool();
                    let _ = BringWindowToTop(hwnd);
                    let _ = SetForegroundWindow(hwnd);
                    let _ = SetFocus(hwnd);
                    if attached_foreground {
                        let _ = AttachThreadInput(current_thread, foreground_thread, false);
                    }
                    if attached_target {
                        let _ = AttachThreadInput(current_thread, target_thread, false);
                    }
                    thread::sleep(Duration::from_millis(50));
                    if GetForegroundWindow() != hwnd {
                        return Err("focus_verification_failed".into());
                    }
                }
                "minimize" => {
                    let _ = ShowWindow(hwnd, SW_MINIMIZE);
                }
                "maximize" => {
                    let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                }
                "restore" => {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                "close" => {
                    PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0))
                        .map_err(|e| format!("PostMessageW(close): {e}"))?;
                }
                _ => return Err("unsupported window operation".into()),
            }
        }
        Ok(
            json!({"operation":operation,"verified":operation != "close" || fixture_window().is_err()}),
        )
    }

    fn automation() -> Result<IUIAutomation, String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("CoCreateInstance(CUIAutomation): {e}"))
        }
    }

    fn fixture_element(object_id: &str) -> Result<(WindowRecord, IUIAutomationElement), String> {
        let window = fixture_window()?;
        let hwnd = parse_hwnd(&window)?;
        let automation = automation()?;
        let root = unsafe {
            automation
                .ElementFromHandle(hwnd)
                .map_err(|e| format!("ElementFromHandle: {e}"))?
        };
        let condition = unsafe {
            automation
                .CreateTrueCondition()
                .map_err(|e| format!("CreateTrueCondition: {e}"))?
        };
        let elements = unsafe {
            root.FindAll(TreeScope_Descendants, &condition)
                .map_err(|e| format!("FindAll: {e}"))?
        };
        let count = unsafe { elements.Length().map_err(|e| format!("Length: {e}"))? };
        for index in 0..count {
            let element = unsafe {
                elements
                    .GetElement(index)
                    .map_err(|e| format!("GetElement: {e}"))?
            };
            let control = unsafe {
                element
                    .CurrentControlType()
                    .unwrap_or(UIA_CONTROLTYPE_ID(0))
            };
            let automation_id = unsafe {
                element
                    .CurrentAutomationId()
                    .map(|s| s.to_string())
                    .unwrap_or_default()
            };
            let wanted = match object_id {
                "fixture.editor" => {
                    control == UIA_EditControlTypeId || automation_id == FIXTURE_EDITOR_ID
                }
                "fixture.status" => automation_id == FIXTURE_STATUS_ID,
                _ => false,
            };
            if wanted {
                return Ok((window, element));
            }
        }
        Err(format!("stable object '{object_id}' not found through UIA"))
    }

    fn control_type_name(id: UIA_CONTROLTYPE_ID) -> &'static str {
        match id {
            UIA_EditControlTypeId => "Edit",
            UIA_TextControlTypeId => "Text",
            UIA_ButtonControlTypeId => "Button",
            UIA_WindowControlTypeId => "Window",
            _ => "Other",
        }
    }

    pub fn query_element(object_id: &str) -> Result<(TargetIdentity, ElementRecord), String> {
        let (window, element) = fixture_element(object_id)?;
        unsafe {
            let name = element
                .CurrentName()
                .map(|s| s.to_string())
                .unwrap_or_default();
            let automation_id = element
                .CurrentAutomationId()
                .map(|s| s.to_string())
                .unwrap_or_default();
            let class_name = element
                .CurrentClassName()
                .map(|s| s.to_string())
                .unwrap_or_default();
            let ct = element
                .CurrentControlType()
                .unwrap_or(UIA_CONTROLTYPE_ID(0));
            let rect = element
                .CurrentBoundingRectangle()
                .map_err(|e| format!("CurrentBoundingRectangle: {e}"))?;
            let record = ElementRecord {
                stable_id: object_id.into(),
                name,
                automation_id: automation_id.clone(),
                control_type: control_type_name(ct).into(),
                class_name,
                enabled: element
                    .CurrentIsEnabled()
                    .map(|b| b.as_bool())
                    .unwrap_or(false),
                visible: !element
                    .CurrentIsOffscreen()
                    .map(|b| b.as_bool())
                    .unwrap_or(true),
                x: rect.left,
                y: rect.top,
                width: rect.right - rect.left,
                height: rect.bottom - rect.top,
            };
            let target = TargetIdentity {
                stable_id: object_id.into(),
                pid: window.pid,
                process_start_ticks: window.process_start_ticks,
                hwnd: window.hwnd,
                automation_id: Some(automation_id),
                control_type: Some(record.control_type.clone()),
            };
            Ok((target, record))
        }
    }

    pub fn read_element(object_id: &str) -> Result<String, String> {
        let (_, element) = fixture_element(object_id)?;
        unsafe {
            if let Ok(pattern) =
                element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            {
                return pattern
                    .CurrentValue()
                    .map(|s| s.to_string())
                    .map_err(|e| format!("CurrentValue: {e}"));
            }
            element
                .CurrentName()
                .map(|s| s.to_string())
                .map_err(|e| format!("CurrentName: {e}"))
        }
    }

    fn set_element_value_uia(object_id: &str, value: &str) -> Result<(), String> {
        let (_, element) = fixture_element(object_id)?;
        unsafe {
            let pattern = element
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .map_err(|e| format!("ValuePattern: {e}"))?;
            pattern
                .SetValue(&BSTR::from(value))
                .map_err(|e| format!("SetValue: {e}"))?;
        }
        if read_element(object_id)? != value {
            return Err("set_value verification failed".into());
        }
        Ok(())
    }

    /// Set a stable edit value through UIA, with a bounded raw-input fallback.
    /// The caller cannot request raw input: `allow_raw_fallback` comes only from
    /// the persisted action policy, and fallback is entered only after UIA fails.
    pub fn set_element_value_with_fallback(
        object_id: &str,
        value: &str,
        allow_raw_fallback: bool,
        force_uia_failure_for_test: bool,
        input_baseline: u32,
    ) -> Result<SetValueOutcome, String> {
        let uia_result = if force_uia_failure_for_test {
            Err("deterministic_test_uia_failure".to_string())
        } else {
            set_element_value_uia(object_id, value)
        };
        match uia_result {
            Ok(()) => Ok(SetValueOutcome {
                backend: "windows_uia_value_pattern".into(),
                raw_input_used: false,
                final_input_tick: last_input_tick()?,
            }),
            Err(_uia_error) if allow_raw_fallback => {
                if conflicting_input(input_baseline)? {
                    return Err("user_input_conflict_before_raw_fallback".into());
                }
                let final_input_tick = raw_set_edit_value(object_id, value, input_baseline)?;
                Ok(SetValueOutcome {
                    backend: "internal_guarded_sendinput_unicode".into(),
                    raw_input_used: true,
                    final_input_tick,
                })
            }
            Err(uia_error) => Err(format!(
                "UIA set_value failed and stored policy forbids raw fallback: {uia_error}"
            )),
        }
    }

    fn raw_set_edit_value(
        object_id: &str,
        value: &str,
        input_baseline: u32,
    ) -> Result<u32, String> {
        focus_element(object_id)?;
        if conflicting_input(input_baseline)? {
            return Err("user_input_conflict_before_raw_input".into());
        }

        // A bare Win32 EDIT control does not consistently implement Ctrl+A.
        // Home followed by Shift+End is the native, bounded selection path.
        let select_all = [
            keyboard_input(VK_HOME, 0, KEYBD_EVENT_FLAGS(0)),
            keyboard_input(VK_HOME, 0, KEYEVENTF_KEYUP),
            keyboard_input(VK_SHIFT, 0, KEYBD_EVENT_FLAGS(0)),
            keyboard_input(VK_END, 0, KEYBD_EVENT_FLAGS(0)),
            keyboard_input(VK_END, 0, KEYEVENTF_KEYUP),
            keyboard_input(VK_SHIFT, 0, KEYEVENTF_KEYUP),
        ];
        send_inputs(&select_all)?;
        let mut expected_tick = last_input_tick()?;

        for unit in value.encode_utf16() {
            if last_input_tick()? != expected_tick {
                return Err("user_input_conflict_during_raw_input".into());
            }
            let inputs = [
                keyboard_input(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE),
                keyboard_input(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
            ];
            send_inputs(&inputs)?;
            expected_tick = last_input_tick()?;
        }
        let verify_started = Instant::now();
        loop {
            if read_element(object_id)? == value {
                break;
            }
            if verify_started.elapsed() >= Duration::from_millis(500) {
                return Err("raw_set_value verification failed after bounded wait".into());
            }
            thread::sleep(Duration::from_millis(25));
        }
        Ok(expected_tick)
    }

    fn keyboard_input(key: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn send_inputs(inputs: &[INPUT]) -> Result<(), String> {
        let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
        if sent != inputs.len() as u32 {
            return Err(format!(
                "SendInput inserted {sent} of {} keyboard events",
                inputs.len()
            ));
        }
        Ok(())
    }

    pub fn focus_element(object_id: &str) -> Result<(), String> {
        let (window, element) = fixture_element(object_id)?;
        window_action(&window, "focus")?;
        unsafe {
            element
                .SetFocus()
                .map_err(|e| format!("UIA SetFocus: {e}"))?;
        }
        thread::sleep(Duration::from_millis(25));
        let has_keyboard_focus = unsafe {
            element
                .CurrentHasKeyboardFocus()
                .map_err(|e| format!("UIA CurrentHasKeyboardFocus: {e}"))?
                .as_bool()
        };
        if !has_keyboard_focus {
            return Err("element_focus_verification_failed".into());
        }
        Ok(())
    }

    pub fn fixture_save_shortcut() -> Result<(), String> {
        let window = fixture_window()?;
        let hwnd = parse_hwnd(&window)?;
        unsafe {
            PostMessageW(hwnd, WM_COMMAND, WPARAM(FIXTURE_SAVE_COMMAND), LPARAM(0))
                .map_err(|e| format!("PostMessageW(save shortcut): {e}"))?;
        }
        thread::sleep(Duration::from_millis(50));
        Ok(())
    }

    pub fn last_input_tick() -> Result<u32, String> {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        unsafe {
            if !GetLastInputInfo(&mut info).as_bool() {
                return Err("GetLastInputInfo failed".into());
            }
        }
        Ok(info.dwTime)
    }

    pub fn conflicting_input(baseline: u32) -> Result<bool, String> {
        Ok(last_input_tick()? != baseline)
    }

    pub fn capture_fixture(evidence_dir: &Path) -> Result<EvidenceRef, String> {
        fs::create_dir_all(evidence_dir).map_err(|e| format!("create capture dir: {e}"))?;
        let window = fixture_window()?;
        let screens = Screen::all().map_err(|e| format!("enumerate screens: {e}"))?;
        let screen = screens
            .iter()
            .find(|s| {
                let d = &s.display_info;
                window.x >= d.x
                    && window.y >= d.y
                    && window.x < d.x + d.width as i32
                    && window.y < d.y + d.height as i32
            })
            .or_else(|| screens.first())
            .ok_or_else(|| "no screen available".to_string())?;
        let full = screen
            .capture()
            .map_err(|e| format!("capture screen: {e}"))?;
        let d = &screen.display_info;
        // GetWindowRect is virtualized to logical pixels when the caller is not
        // per-monitor DPI aware, while screenshots returns physical pixels.
        // Normalize the stable window bounds into the captured bitmap space.
        let scale = d.scale_factor.max(1.0) as f64;
        let x = (((window.x - d.x).max(0) as f64) * scale).round() as u32;
        let y = (((window.y - d.y).max(0) as f64) * scale).round() as u32;
        let requested_width = ((window.width.max(1) as f64) * scale).round() as u32;
        let requested_height = ((window.height.max(1) as f64) * scale).round() as u32;
        let width = requested_width.min(full.width().saturating_sub(x));
        let height = requested_height.min(full.height().saturating_sub(y));
        let cropped = image::imageops::crop_imm(&full, x, y, width, height).to_image();
        let path = evidence_dir.join(format!("fixture-{}.png", uuid::Uuid::new_v4()));
        cropped
            .save(&path)
            .map_err(|e| format!("save screenshot: {e}"))?;
        let bytes = fs::read(&path).map_err(|e| format!("hash screenshot: {e}"))?;
        Ok(EvidenceRef {
            path: path.to_string_lossy().into_owned(),
            sha256: bytes_hash(&bytes),
            width: Some(width),
            height: Some(height),
        })
    }

    /// Bounded local OCR copied from vision-core v0.3.0 at
    /// 8b443004c625b8d5426e2b535f1001046fbebe05. No network backend is linked.
    pub fn ocr_image(image_path: &Path) -> Result<OcrEvidence, String> {
        if !image_path.exists() {
            return Err(format!("Image not found: {}", image_path.display()));
        }
        let image_bytes = fs::read(image_path).map_err(|e| format!("read OCR image: {e}"))?;
        let stream =
            InMemoryRandomAccessStream::new().map_err(|e| format!("create OCR stream: {e}"))?;
        let writer =
            DataWriter::CreateDataWriter(&stream).map_err(|e| format!("create OCR writer: {e}"))?;
        writer
            .WriteBytes(&image_bytes)
            .map_err(|e| format!("write OCR bytes: {e}"))?;
        writer
            .StoreAsync()
            .map_err(|e| format!("store OCR bytes: {e}"))?
            .get()
            .map_err(|e| format!("complete OCR store: {e}"))?;
        writer
            .FlushAsync()
            .map_err(|e| format!("flush OCR bytes: {e}"))?
            .get()
            .map_err(|e| format!("complete OCR flush: {e}"))?;
        stream
            .Seek(0)
            .map_err(|e| format!("seek OCR stream: {e}"))?;
        let decoder = BitmapDecoder::CreateAsync(&stream)
            .map_err(|e| format!("create OCR decoder: {e}"))?
            .get()
            .map_err(|e| format!("complete OCR decoder: {e}"))?;
        let bitmap = decoder
            .GetSoftwareBitmapAsync()
            .map_err(|e| format!("get OCR bitmap: {e}"))?
            .get()
            .map_err(|e| format!("complete OCR bitmap: {e}"))?;
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()
            .map_err(|e| format!("create Windows.Media.Ocr engine: {e}"))?;
        let result = engine
            .RecognizeAsync(&bitmap)
            .map_err(|e| format!("start native OCR: {e}"))?
            .get()
            .map_err(|e| format!("complete native OCR: {e}"))?;
        let text = result
            .Text()
            .map_err(|e| format!("read native OCR text: {e}"))?
            .to_string();
        Ok(OcrEvidence {
            backend: "windows_media_ocr".into(),
            text,
        })
    }
}

#[cfg(windows)]
pub use imp::*;

#[cfg(not(windows))]
compile_error!("hands-light-windows only supports Windows targets");
