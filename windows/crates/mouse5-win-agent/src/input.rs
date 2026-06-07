use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use std::time::Instant;

use anyhow::{anyhow, Result};
use mouse5_win_core::{GestureEvent, MouseButton};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, MOD_ALT, MOD_CONTROL, VK_F12};
use windows::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
    RIDEV_INPUTSINK, RID_INPUT, RIM_TYPEMOUSE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DispatchMessageW, GetCursorPos, GetMessageW, PostQuitMessage, RegisterClassW,
    SetForegroundWindow, SetWindowsHookExW, TrackPopupMenu, TranslateMessage, UnhookWindowsHookEx,
    HHOOK, HMENU, MENU_ITEM_FLAGS, MSG, MSLLHOOKSTRUCT, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    WH_MOUSE_LL, WINDOW_EX_STYLE, WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_INPUT, WM_RBUTTONUP,
    WM_XBUTTONDOWN, WM_XBUTTONUP, WNDCLASSW,
};

use crate::tray::WM_TRAY;

const HID_USAGE_PAGE_GENERIC: u16 = 0x01;
const HID_USAGE_GENERIC_MOUSE: u16 = 0x02;
const HOTKEY_ID_EMERGENCY_DISABLE: i32 = 0x5f12;
const MENU_ENABLE: usize = 0x1001;
const MENU_DISABLE: usize = 0x1002;
const MENU_DIAGNOSTICS: usize = 0x1003;
const MENU_EXIT: usize = 0x1004;

static EVENT_SENDER: OnceLock<Sender<InputEvent>> = OnceLock::new();
static START_TIME: OnceLock<Instant> = OnceLock::new();
static CAPTURE_ENABLED: AtomicBool = AtomicBool::new(true);

#[derive(Debug, Clone)]
pub enum InputEvent {
    Gesture(GestureEvent),
    SetEnabled(bool),
    DiagnosticsRequested,
    Shutdown,
}

pub struct InputRuntime {
    hwnd: HWND,
    hook: HHOOK,
}

impl InputRuntime {
    pub fn install(sender: Sender<InputEvent>, button: MouseButton) -> Result<Self> {
        let _ = START_TIME.set(Instant::now());
        let _ = EVENT_SENDER.set(sender);
        let hinstance = unsafe { GetModuleHandleW(None)? };
        let class_name = wide_null("Mouse5GestureInputWindow");

        let wc = WNDCLASSW {
            hInstance: HINSTANCE(hinstance.0),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            lpfnWndProc: Some(window_proc),
            ..Default::default()
        };
        let atom = unsafe { RegisterClassW(&wc) };
        if atom == 0 {
            let error = unsafe { GetLastError() };
            if error.0 != 1410 {
                return Err(anyhow!("RegisterClassW failed: {}", error.0));
            }
        }

        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class_name.as_ptr()),
                PCWSTR(class_name.as_ptr()),
                Default::default(),
                0,
                0,
                0,
                0,
                HWND::default(),
                HMENU::default(),
                HINSTANCE(hinstance.0),
                None,
            )
        }
        .map_err(|error| anyhow!("CreateWindowExW failed: {error}"))?;

        let raw_device = RAWINPUTDEVICE {
            usUsagePage: HID_USAGE_PAGE_GENERIC,
            usUsage: HID_USAGE_GENERIC_MOUSE,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        };
        let registered = unsafe {
            RegisterRawInputDevices(&[raw_device], std::mem::size_of::<RAWINPUTDEVICE>() as u32)
        };
        registered.map_err(|error| anyhow!("RegisterRawInputDevices failed: {error}"))?;

        let _ = unsafe {
            RegisterHotKey(
                hwnd,
                HOTKEY_ID_EMERGENCY_DISABLE,
                MOD_CONTROL | MOD_ALT,
                VK_F12.0 as u32,
            )
        };

        BUTTON_FILTER.set(button).ok();
        let hook = unsafe {
            SetWindowsHookExW(
                WH_MOUSE_LL,
                Some(mouse_hook_proc),
                HINSTANCE(hinstance.0),
                0,
            )
        }
        .map_err(|error| anyhow!("SetWindowsHookExW failed: {error}"))?;

        Ok(Self { hwnd, hook })
    }

    pub fn message_loop(&self) {
        let mut msg = MSG::default();
        while unsafe { GetMessageW(&mut msg, HWND::default(), 0, 0) }.as_bool() {
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

impl Drop for InputRuntime {
    fn drop(&mut self) {
        if !self.hook.0.is_null() {
            let _ = unsafe { UnhookWindowsHookEx(self.hook) };
        }
    }
}

static BUTTON_FILTER: OnceLock<MouseButton> = OnceLock::new();

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 || !CAPTURE_ENABLED.load(Ordering::Relaxed) {
        return unsafe { CallNextHookEx(HHOOK::default(), code, wparam, lparam) };
    }

    let message = wparam.0 as u32;
    if message != WM_XBUTTONDOWN && message != WM_XBUTTONUP {
        return unsafe { CallNextHookEx(HHOOK::default(), code, wparam, lparam) };
    }

    let hook = unsafe { *(lparam.0 as *const MSLLHOOKSTRUCT) };
    let xbutton = ((hook.mouseData >> 16) & 0xffff) as u16;
    let wanted = match BUTTON_FILTER
        .get()
        .copied()
        .unwrap_or(MouseButton::XButton2)
    {
        MouseButton::XButton1 => 1,
        MouseButton::XButton2 => 2,
    };
    if xbutton != wanted {
        return unsafe { CallNextHookEx(HHOOK::default(), code, wparam, lparam) };
    }

    if let Some(sender) = EVENT_SENDER.get() {
        let timestamp_ms = timestamp_ms();
        let event = if message == WM_XBUTTONDOWN {
            GestureEvent::ButtonDown { timestamp_ms }
        } else {
            GestureEvent::ButtonUp { timestamp_ms }
        };
        let _ = sender.send(InputEvent::Gesture(event));
    }

    LRESULT(1)
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_INPUT => {
            handle_raw_input(HRAWINPUT(lparam.0 as *mut std::ffi::c_void));
            LRESULT(0)
        }
        WM_HOTKEY => {
            if wparam.0 as i32 == HOTKEY_ID_EMERGENCY_DISABLE {
                set_capture_enabled(false);
                send_event(InputEvent::SetEnabled(false));
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            handle_menu_command(wparam, hwnd);
            LRESULT(0)
        }
        WM_TRAY => {
            if lparam.0 as u32 == WM_RBUTTONUP {
                show_tray_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn handle_raw_input(raw: HRAWINPUT) {
    let mut size = 0u32;
    let header_size = std::mem::size_of::<RAWINPUTHEADER>() as u32;
    unsafe {
        let _ = GetRawInputData(raw, RID_INPUT, None, &mut size, header_size);
    }
    if size == 0 {
        return;
    }
    let mut buffer = vec![0u8; size as usize];
    let read = unsafe {
        GetRawInputData(
            raw,
            RID_INPUT,
            Some(buffer.as_mut_ptr() as *mut _),
            &mut size,
            header_size,
        )
    };
    if read == u32::MAX {
        return;
    }
    let input = unsafe { &*(buffer.as_ptr() as *const RAWINPUT) };
    if input.header.dwType != RIM_TYPEMOUSE.0 {
        return;
    }
    let mouse = unsafe { input.data.mouse };
    let dx = mouse.lLastX;
    let dy = mouse.lLastY;
    if dx == 0 && dy == 0 {
        return;
    }
    send_event(InputEvent::Gesture(GestureEvent::RawDelta {
        dx,
        dy,
        timestamp_ms: timestamp_ms(),
        device: Some(format!("{:?}", input.header.hDevice)),
    }));
}

fn timestamp_ms() -> u64 {
    START_TIME
        .get()
        .map(|start| start.elapsed().as_millis() as u64)
        .unwrap_or(0)
}

fn wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn send_event(event: InputEvent) {
    if let Some(sender) = EVENT_SENDER.get() {
        let _ = sender.send(event);
    }
}

fn set_capture_enabled(enabled: bool) {
    CAPTURE_ENABLED.store(enabled, Ordering::SeqCst);
}

fn handle_menu_command(wparam: WPARAM, hwnd: HWND) {
    match wparam.0 & 0xffff {
        MENU_ENABLE => {
            set_capture_enabled(true);
            send_event(InputEvent::SetEnabled(true));
        }
        MENU_DISABLE => {
            set_capture_enabled(false);
            send_event(InputEvent::SetEnabled(false));
        }
        MENU_DIAGNOSTICS => {
            send_event(InputEvent::DiagnosticsRequested);
        }
        MENU_EXIT => {
            set_capture_enabled(false);
            send_event(InputEvent::Shutdown);
            unsafe { PostQuitMessage(0) };
        }
        _ => {
            let _ = hwnd;
        }
    }
}

fn show_tray_menu(hwnd: HWND) {
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
        return;
    };

    unsafe {
        let _ = AppendMenuW(
            menu,
            MENU_ITEM_FLAGS(0),
            MENU_ENABLE,
            PCWSTR(wide_null("Enable").as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MENU_ITEM_FLAGS(0),
            MENU_DISABLE,
            PCWSTR(wide_null("Disable").as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MENU_ITEM_FLAGS(0),
            MENU_DIAGNOSTICS,
            PCWSTR(wide_null("Diagnostics").as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MENU_ITEM_FLAGS(0),
            MENU_EXIT,
            PCWSTR(wide_null("Exit").as_ptr()),
        );

        let mut point = Default::default();
        if GetCursorPos(&mut point).is_ok() {
            let _ = SetForegroundWindow(hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                point.x,
                point.y,
                0,
                hwnd,
                None,
            );
        }
        let _ = DestroyMenu(menu);
    }
}
