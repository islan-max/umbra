//! What Windows says about Bluetooth. No device is spoken to.
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering};

use umbra_core::Notify;
use windows_sys::Win32::Devices::Bluetooth::*;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::core::GUID;

/// The name of each device this computer already met, and whether it is connected.
pub fn known() -> Vec<(String, bool)> {
    let mut all = Vec::new();
    unsafe {
        let wanted = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnAuthenticated: 1,
            fReturnRemembered: 1,
            fReturnConnected: 1,
            fIssueInquiry: 0, // only what is already known: nothing goes on the air
            ..zeroed()
        };
        let mut info: BLUETOOTH_DEVICE_INFO = zeroed();
        info.dwSize = size_of::<BLUETOOTH_DEVICE_INFO>() as u32;
        let search = BluetoothFindFirstDevice(&wanted, &mut info);
        if search.is_null() {
            return all;
        }
        loop {
            let name = info.szName;
            let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
            all.push((String::from_utf16_lossy(&name[..end]), info.fConnected != 0));
            if BluetoothFindNextDevice(search, &mut info) == 0 {
                break;
            }
        }
        BluetoothFindDeviceClose(search);
    }
    all
}

struct Ear {
    notify: Notify,
    /// The open radio, or null.
    radio: AtomicPtr<c_void>,
}

impl Ear {
    fn let_go(&self) {
        let radio = self.radio.swap(null_mut(), Ordering::AcqRel);
        if !radio.is_null() {
            unsafe { CloseHandle(radio) };
        }
    }
}

fn same(a: &GUID, b: &GUID) -> bool {
    (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4)
}

unsafe extern "system" fn heard(
    _: HCMNOTIFICATION,
    context: *const c_void,
    action: CM_NOTIFY_ACTION,
    event: *const CM_NOTIFY_EVENT_DATA,
    _: u32,
) -> u32 {
    let ear = unsafe { &*(context as *const Ear) };
    match action {
        CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL => {}
        // The radio tells much more than who connected and who left.
        CM_NOTIFY_ACTION_DEVICECUSTOMEVENT => {
            let kind = unsafe { (*event).u.DeviceHandle.EventGuid };
            if !same(&kind, &GUID_BLUETOOTH_HCI_EVENT) {
                return 0;
            }
        }
        // The radio is going away, and waits until nobody has it open.
        _ => ear.let_go(),
    }
    if action != CM_NOTIFY_ACTION_DEVICEQUERYREMOVE {
        (ear.notify)();
    }
    0 // ERROR_SUCCESS
}

/// Windows calls `notify` whenever something connects or disconnects over Bluetooth, until this is dropped.
pub struct Watch {
    ear: Box<Ear>,
    radios: HCMNOTIFICATION,
    radio: HCMNOTIFICATION,
}

// The handles only name a registration, and Windows takes them from any thread.
unsafe impl Send for Watch {}

fn register(ear: &Ear, filter: &mut CM_NOTIFY_FILTER) -> HCMNOTIFICATION {
    let mut handle = null_mut();
    filter.cbSize = size_of::<CM_NOTIFY_FILTER>() as u32;
    unsafe { CM_Register_Notification(filter, (&raw const *ear).cast(), Some(heard), &mut handle) };
    handle
}

fn unregister(handle: &mut HCMNOTIFICATION) {
    let handle = std::mem::replace(handle, null_mut());
    if !handle.is_null() {
        // Waits for a running call to finish.
        unsafe { CM_Unregister_Notification(handle) };
    }
}

impl Watch {
    pub fn new(notify: Notify) -> Self {
        let radio = AtomicPtr::new(null_mut());
        let ear = Box::new(Ear { notify, radio });
        let mut filter = CM_NOTIFY_FILTER {
            FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
            ..Default::default()
        };
        filter.u.DeviceInterface.ClassGuid = GUID_BTHPORT_DEVICE_INTERFACE;
        let radios = register(&ear, &mut filter);
        Self {
            ear,
            radios,
            radio: null_mut(),
        }
    }

    /// Only the radio itself says who connects, and it may have been taken out and put back.
    pub fn listen(&mut self) {
        if !self.ear.radio.load(Ordering::Acquire).is_null() {
            return;
        }
        unregister(&mut self.radio);
        let mut radio = null_mut();
        let wanted = BLUETOOTH_FIND_RADIO_PARAMS {
            dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
        };
        unsafe {
            let search = BluetoothFindFirstRadio(&wanted, &mut radio);
            if search.is_null() {
                return;
            }
            BluetoothFindRadioClose(search);
        }
        self.ear.radio.store(radio, Ordering::Release);
        let mut filter = CM_NOTIFY_FILTER {
            FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEHANDLE,
            ..Default::default()
        };
        filter.u.DeviceHandle.hTarget = radio;
        self.radio = register(&self.ear, &mut filter);
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        unregister(&mut self.radio);
        unregister(&mut self.radios);
        self.ear.let_go();
    }
}
