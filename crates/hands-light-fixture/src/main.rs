#![windows_subsystem = "windows"]

use hands_light_windows::{FIXTURE_SAVE_COMMAND, FIXTURE_TITLE};
use std::ptr::null_mut;
use windows::{
    core::*, Win32::Foundation::*, Win32::Graphics::Gdi::UpdateWindow,
    Win32::System::LibraryLoader::GetModuleHandleW, Win32::UI::WindowsAndMessaging::*,
};

const EDIT_ID: usize = 1001;
const STATUS_ID: usize = 1003;
static mut EDIT: HWND = HWND(null_mut());
static mut STATUS: HWND = HWND(null_mut());

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "system" fn wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_CREATE => {
            EDIT = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                w!("initial"),
                WS_CHILD | WS_VISIBLE | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                20,
                30,
                440,
                32,
                hwnd,
                HMENU(EDIT_ID as *mut _),
                None,
                None,
            )
            .unwrap_or_default();
            let _button = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("BUTTON"),
                w!("Save fixture (Ctrl+S)"),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                20,
                80,
                180,
                32,
                hwnd,
                HMENU(FIXTURE_SAVE_COMMAND as *mut _),
                None,
                None,
            );
            STATUS = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("saved:initial"),
                WS_CHILD | WS_VISIBLE,
                20,
                130,
                440,
                32,
                hwnd,
                HMENU(STATUS_ID as *mut _),
                None,
                None,
            )
            .unwrap_or_default();
            LRESULT(0)
        }
        WM_COMMAND => {
            if wparam.0 & 0xFFFF == FIXTURE_SAVE_COMMAND {
                let len = GetWindowTextLengthW(EDIT);
                let mut value = vec![0u16; len.max(0) as usize + 1];
                let actual = GetWindowTextW(EDIT, &mut value);
                let text = String::from_utf16_lossy(&value[..actual as usize]);
                let status = wide(&format!("saved:{text}"));
                let _ = SetWindowTextW(STATUS, PCWSTR(status.as_ptr()));
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            DestroyWindow(hwnd).ok();
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn main() -> Result<()> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        let class_name = w!("HandsLightFixtureWindowV1");
        let class = WNDCLASSW {
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hInstance: module.into(),
            lpszClassName: class_name,
            lpfnWndProc: Some(wndproc),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(Error::from_win32());
        }
        let title = wide(FIXTURE_TITLE);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            500,
            240,
            None,
            None,
            module,
            None,
        )?;
        let _ = ShowWindow(hwnd, SW_SHOW);
        if !UpdateWindow(hwnd).as_bool() {
            return Err(Error::from_win32());
        }

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}
