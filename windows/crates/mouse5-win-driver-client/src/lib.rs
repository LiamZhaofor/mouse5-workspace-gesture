use std::ffi::c_void;
use std::mem::size_of;

use mouse5_win_core::{Contact, ContactFrame, DriverStatus};
use thiserror::Error;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;

const FILE_DEVICE_MOUSE5_TOUCHPAD: u32 = 0x8000;
const METHOD_BUFFERED: u32 = 0;
const FILE_ANY_ACCESS: u32 = 0;

pub const DEVICE_PATH: &str = r"\\.\Mouse5VirtualTouchpad";
pub const IOCTL_GET_STATUS: u32 = ctl_code(
    FILE_DEVICE_MOUSE5_TOUCHPAD,
    0x801,
    METHOD_BUFFERED,
    FILE_ANY_ACCESS,
);
pub const IOCTL_SUBMIT_FRAME: u32 = ctl_code(
    FILE_DEVICE_MOUSE5_TOUCHPAD,
    0x802,
    METHOD_BUFFERED,
    FILE_ANY_ACCESS,
);
pub const IOCTL_RESET_CONTACTS: u32 = ctl_code(
    FILE_DEVICE_MOUSE5_TOUCHPAD,
    0x803,
    METHOD_BUFFERED,
    FILE_ANY_ACCESS,
);

#[derive(Debug, Error)]
pub enum DriverClientError {
    #[error("driver device is unavailable: {0}")]
    Unavailable(String),
    #[error("driver operation failed: {0}")]
    Io(String),
}

#[derive(Debug)]
pub struct TouchpadDriverClient {
    handle: HANDLE,
}

impl TouchpadDriverClient {
    pub fn open_default() -> Result<Self, DriverClientError> {
        Self::open(DEVICE_PATH)
    }

    pub fn open(path: &str) -> Result<Self, DriverClientError> {
        let wide = wide_null(path);
        let handle = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                FILE_GENERIC_READ.0 | FILE_GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                HANDLE::default(),
            )
        }
        .map_err(|error| DriverClientError::Unavailable(format!("{path} ({error})")))?;

        Ok(Self { handle })
    }

    pub fn get_status(&self) -> Result<DriverStatus, DriverClientError> {
        let mut native = NativeDriverStatus::default();
        self.ioctl_out(IOCTL_GET_STATUS, &mut native)?;
        Ok(native.into())
    }

    pub fn submit_frame(&self, frame: &ContactFrame) -> Result<(), DriverClientError> {
        let native = NativeContactFrame::from(frame);
        self.ioctl_in(IOCTL_SUBMIT_FRAME, &native)
    }

    pub fn reset_contacts(&self) -> Result<(), DriverClientError> {
        self.ioctl_empty(IOCTL_RESET_CONTACTS)
    }

    fn ioctl_empty(&self, code: u32) -> Result<(), DriverClientError> {
        let mut returned = 0;
        unsafe {
            DeviceIoControl(
                self.handle,
                code,
                None,
                0,
                None,
                0,
                Some(&mut returned),
                None,
            )
        }
        .map_err(|error| io_error(code, error))
    }

    fn ioctl_in<T>(&self, code: u32, input: &T) -> Result<(), DriverClientError> {
        let mut returned = 0;
        unsafe {
            DeviceIoControl(
                self.handle,
                code,
                Some(input as *const T as *const c_void),
                size_of::<T>() as u32,
                None,
                0,
                Some(&mut returned),
                None,
            )
        }
        .map_err(|error| io_error(code, error))
    }

    fn ioctl_out<T>(&self, code: u32, output: &mut T) -> Result<(), DriverClientError> {
        let mut returned = 0;
        unsafe {
            DeviceIoControl(
                self.handle,
                code,
                None,
                0,
                Some(output as *mut T as *mut c_void),
                size_of::<T>() as u32,
                Some(&mut returned),
                None,
            )
        }
        .map_err(|error| io_error(code, error))
    }
}

impl Drop for TouchpadDriverClient {
    fn drop(&mut self) {
        if self.handle != INVALID_HANDLE_VALUE {
            let _ = unsafe { CloseHandle(self.handle) };
        }
    }
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Default)]
struct NativeDriverStatus {
    version: u32,
    vhf_ready: u32,
    touchpad_enumerated: u32,
    last_error: u32,
    input_mode: u32,
    surface_switch: u32,
    button_switch: u32,
    submitted_frames: u32,
    reset_frames: u32,
    feature_get_count: u32,
    feature_set_count: u32,
    last_feature_report_id: u32,
    last_input_scan_time: u32,
    last_input_contact_count: u32,
    last_input_tip_mask: u32,
}

impl From<NativeDriverStatus> for DriverStatus {
    fn from(value: NativeDriverStatus) -> Self {
        Self {
            version: value.version,
            vhf_ready: value.vhf_ready != 0,
            touchpad_enumerated: value.touchpad_enumerated != 0,
            last_error: value.last_error,
            input_mode: value.input_mode,
            surface_switch: value.surface_switch != 0,
            button_switch: value.button_switch != 0,
            submitted_frames: value.submitted_frames,
            reset_frames: value.reset_frames,
            feature_get_count: value.feature_get_count,
            feature_set_count: value.feature_set_count,
            last_feature_report_id: value.last_feature_report_id,
            last_input_scan_time: value.last_input_scan_time,
            last_input_contact_count: value.last_input_contact_count,
            last_input_tip_mask: value.last_input_tip_mask,
        }
    }
}

#[repr(C)]
#[derive(Debug, Copy, Clone, Default)]
struct NativeContact {
    id: u8,
    tip: u8,
    confidence: u8,
    reserved: u8,
    x: u16,
    y: u16,
    timestamp: u32,
}

impl From<Contact> for NativeContact {
    fn from(value: Contact) -> Self {
        Self {
            id: value.id,
            tip: u8::from(value.tip),
            confidence: u8::from(value.confidence),
            reserved: 0,
            x: value.x,
            y: value.y,
            timestamp: value.timestamp,
        }
    }
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
struct NativeContactFrame {
    count: u32,
    contacts: [NativeContact; 4],
}

impl Default for NativeContactFrame {
    fn default() -> Self {
        Self {
            count: 0,
            contacts: [NativeContact::default(); 4],
        }
    }
}

impl From<&ContactFrame> for NativeContactFrame {
    fn from(value: &ContactFrame) -> Self {
        let mut frame = Self::default();
        frame.count = value.contacts.len().min(4) as u32;
        for (idx, contact) in value.contacts.iter().take(4).enumerate() {
            frame.contacts[idx] = (*contact).into();
        }
        frame
    }
}

const fn ctl_code(device_type: u32, function: u32, method: u32, access: u32) -> u32 {
    (device_type << 16) | (access << 14) | (function << 2) | method
}

fn io_error(code: u32, error: windows::core::Error) -> DriverClientError {
    DriverClientError::Io(format!("ioctl=0x{code:08x}, error={error}"))
}

fn wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ioctl_codes_are_stable() {
        assert_eq!(IOCTL_GET_STATUS, 0x8000_2004);
        assert_eq!(IOCTL_SUBMIT_FRAME, 0x8000_2008);
        assert_eq!(IOCTL_RESET_CONTACTS, 0x8000_200c);
    }

    #[test]
    fn frame_truncates_to_four_contacts() {
        let contacts = (0..8)
            .map(|id| Contact {
                id,
                tip: true,
                confidence: true,
                x: 10,
                y: 20,
                timestamp: 30,
            })
            .collect();
        let frame = ContactFrame::with_contacts(contacts);
        let native = NativeContactFrame::from(&frame);
        assert_eq!(native.count, 4);
        assert_eq!(native.contacts[3].id, 3);
    }

    #[test]
    fn driver_status_ready_requires_all_flags() {
        let status: DriverStatus = NativeDriverStatus {
            version: 1,
            vhf_ready: 1,
            touchpad_enumerated: 1,
            last_error: 0,
            ..Default::default()
        }
        .into();
        assert!(status.ready());
    }
}
