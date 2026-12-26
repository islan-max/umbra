//! Minimal Windows HID access.
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Devices::HumanInterfaceDevice::*;
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::core::GUID;

/// An open device handle, closed on drop.
pub struct Handle(HANDLE);

// A HANDLE is just an id the kernel looks up; any thread may use it.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

pub struct Interface {
    pub path: Vec<u16>,
    pub usage_page: u16,
    pub input_len: usize,
    pub feature_len: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Access {
    Query,
    Read,
    ReadWrite,
}

/// The path names the device one way on USB and another on Bluetooth.
fn is_this_device(path: &str, vid: u16, pid: u16) -> bool {
    let path = path.to_lowercase();
    path.contains(&format!("vid_{vid:04x}&pid_{pid:04x}")) || path.contains(&format!("_vid&0002{vid:04x}_pid&{pid:04x}"))
}

/// Device paths of every present HID interface (NUL-terminated UTF-16).
fn paths() -> Vec<Vec<u16>> {
    let mut found = Vec::new();
    unsafe {
        let mut guid: GUID = zeroed();
        HidD_GetHidGuid(&mut guid);
        let set = SetupDiGetClassDevsW(&guid, null(), null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
        if set as isize == -1 {
            return found;
        }
        let mut index = 0;
        loop {
            let mut data: SP_DEVICE_INTERFACE_DATA = zeroed();
            data.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            if SetupDiEnumDeviceInterfaces(set, null(), &guid, index, &mut data) == 0 {
                break;
            }
            index += 1;
            let mut need = 0u32;
            SetupDiGetDeviceInterfaceDetailW(set, &data, null_mut(), 0, &mut need, null_mut());
            // u64 elements keep the buffer aligned for the detail structure.
            let mut buffer = vec![0u64; (need as usize).div_ceil(8).max(1)];
            let detail = buffer.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = if cfg!(target_pointer_width = "64") { 8 } else { 6 };
            if SetupDiGetDeviceInterfaceDetailW(set, &data, detail, need, null_mut(), null_mut()) != 0 {
                let mut text = (&raw const (*detail).DevicePath) as *const u16;
                let mut path = Vec::new();
                while *text != 0 {
                    path.push(*text);
                    text = text.add(1);
                }
                path.push(0);
                found.push(path);
            }
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    found
}

pub fn open(path: &[u16], access: Access) -> Option<Handle> {
    let rights = match access {
        Access::Query => 0,
        Access::Read => GENERIC_READ,
        Access::ReadWrite => GENERIC_READ | GENERIC_WRITE,
    };
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            rights,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        )
    };
    (handle != INVALID_HANDLE_VALUE).then_some(Handle(handle))
}

/// Interfaces of one device, with usage page and report sizes.
pub fn describe(vid: u16, pid: u16) -> Vec<Interface> {
    let mut out = Vec::new();
    for path in paths() {
        if !is_this_device(&String::from_utf16_lossy(&path), vid, pid) {
            continue;
        }
        let Some(handle) = open(&path, Access::Query) else { continue };
        let mut caps: HIDP_CAPS = unsafe { zeroed() };
        unsafe {
            let mut preparsed = 0isize;
            if HidD_GetPreparsedData(handle.0, &mut preparsed) != 0 {
                HidP_GetCaps(preparsed, &mut caps);
                HidD_FreePreparsedData(preparsed);
            }
        }
        out.push(Interface {
            path,
            usage_page: caps.UsagePage,
            input_len: caps.InputReportByteLength as usize,
            feature_len: caps.FeatureReportByteLength as usize,
        });
    }
    out
}

/// Windows calls `notify` whenever a HID device is plugged in or taken out, until this is dropped.
pub struct Watch {
    handle: HCMNOTIFICATION,
    _notify: Box<Notify>,
}

type Notify = Box<dyn Fn() + Send + Sync>;

unsafe extern "system" fn plugged_or_not(
    _: HCMNOTIFICATION,
    context: *const c_void,
    _: CM_NOTIFY_ACTION,
    _: *const CM_NOTIFY_EVENT_DATA,
    _: u32,
) -> u32 {
    let notify = unsafe { &*(context as *const Notify) };
    notify();
    0 // ERROR_SUCCESS
}

pub fn watch(notify: Notify) -> Option<Watch> {
    let notify = Box::new(notify);
    let mut handle = null_mut();
    let result = unsafe {
        let mut filter: CM_NOTIFY_FILTER = zeroed();
        filter.cbSize = size_of::<CM_NOTIFY_FILTER>() as u32;
        filter.FilterType = CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE;
        HidD_GetHidGuid(&mut filter.u.DeviceInterface.ClassGuid);
        CM_Register_Notification(&filter, (&raw const *notify).cast(), Some(plugged_or_not), &mut handle)
    };
    (result == CR_SUCCESS).then_some(Watch { handle, _notify: notify })
}

impl Drop for Watch {
    fn drop(&mut self) {
        // Waits for a running call to finish, so `notify` is never used after this.
        unsafe { CM_Unregister_Notification(self.handle) };
    }
}

pub fn set_feature(handle: &Handle, data: &[u8]) -> bool {
    unsafe { HidD_SetFeature(handle.0, data.as_ptr().cast(), data.len() as u32) != 0 }
}

/// `data` starts with the number of the report, and comes back filled in.
pub fn get_feature(handle: &Handle, data: &mut [u8]) -> bool {
    unsafe { HidD_GetFeature(handle.0, data.as_mut_ptr().cast(), data.len() as u32) != 0 }
}

/// The serial number. On Bluetooth it is the address of the device.
pub fn serial(handle: &Handle) -> Option<String> {
    let mut text = [0u16; 127];
    let ok = unsafe { HidD_GetSerialNumberString(handle.0, text.as_mut_ptr().cast(), size_of_val(&text) as u32) != 0 };
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    ok.then(|| String::from_utf16_lossy(&text[..end]))
}

pub fn write(handle: &Handle, data: &[u8]) -> bool {
    let mut written = 0u32;
    unsafe { WriteFile(handle.0, data.as_ptr(), data.len() as u32, &mut written, null_mut()) != 0 }
}

/// Blocking input report read. `None` when the device goes away.
pub fn read(handle: &Handle, length: usize) -> Option<Vec<u8>> {
    let mut buffer = vec![0u8; length];
    let mut count = 0u32;
    if unsafe { ReadFile(handle.0, buffer.as_mut_ptr(), length as u32, &mut count, null_mut()) } == 0 {
        return None;
    }
    buffer.truncate(count as usize);
    Some(buffer)
}

#[cfg(test)]
mod tests {
    use super::is_this_device;

    #[test]
    fn a_device_is_known_on_usb_and_on_bluetooth() {
        let usb = r"\\?\HID#VID_054C&PID_09CC&MI_03#7&1";
        let bluetooth = r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002054c_PID&09cc#8&1";
        assert!(is_this_device(usb, 0x054C, 0x09CC) && is_this_device(bluetooth, 0x054C, 0x09CC));
        assert!(!is_this_device(bluetooth, 0x054C, 0x05C4) && !is_this_device(usb, 0x1D57, 0xFA60));
    }
}
