use anyhow::{anyhow, Result};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{LoadIconW, IDI_APPLICATION, WM_APP};

pub const WM_TRAY: u32 = WM_APP + 1;

pub struct TrayIcon {
    data: NOTIFYICONDATAW,
}

impl TrayIcon {
    pub fn install(hwnd: HWND) -> Result<Self> {
        let mut data = NOTIFYICONDATAW::default();
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_MESSAGE | NIF_TIP | NIF_ICON;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = unsafe { LoadIconW(None, IDI_APPLICATION)? };
        write_tip(&mut data, "Mouse5 Workspace Gesture");

        let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &mut data) };
        if !ok.as_bool() {
            return Err(anyhow!("Shell_NotifyIconW(NIM_ADD) failed"));
        }

        Ok(Self { data })
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &mut self.data) };
    }
}

fn write_tip(data: &mut NOTIFYICONDATAW, value: &str) {
    let mut wide: Vec<u16> = value.encode_utf16().collect();
    wide.truncate(data.szTip.len().saturating_sub(1));
    for (idx, code_unit) in wide.into_iter().enumerate() {
        data.szTip[idx] = code_unit;
    }
}

#[allow(dead_code)]
fn pcwstr(value: &[u16]) -> PCWSTR {
    PCWSTR(value.as_ptr())
}
