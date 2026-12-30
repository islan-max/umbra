//! How Windows sees the headphones: whether they are connected, and a serial line to talk to them.
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::net::TcpStream;
use std::os::windows::io::{AsRawSocket, FromRawSocket};
use std::ptr::null_mut;
use std::sync::Once;
use std::sync::atomic::{AtomicPtr, Ordering};

use umbra_core::Result;
use windows_sys::Win32::Devices::Bluetooth::*;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Networking::WinSock::{self, INVALID_SOCKET, SOCK_STREAM, SOCKET, WSAStartup};
use windows_sys::core::GUID;
use windows_sys::w;

/// The serial line among the services of these headphones, in the names Windows gives.
const SERVICE: &str = "{00001101-0000-1000-8000-00805F9B34FB}_VID&000105D6_PID&000A\\";
/// The line of the settings. There is another one, only for replacing the program of the headphones.
const CHANNEL: u32 = 1;

/// Its address, from a list of names such as `BTHENUM\{service}\8&0&0&0123456789AB_C00000000`.
fn find(names: &str) -> Option<u64> {
    let name = names.split('\0').find(|name| name.to_uppercase().contains(SERVICE))?;
    let (_, end) = name.rsplit_once('&')?;
    u64::from_str_radix(end.get(..12)?, 16).ok()
}

/// Of the headphones this computer knows, connected or not.
fn address() -> Option<u64> {
    let (filter, flags) = (w!("BTHENUM"), CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT);
    let mut length = 0;
    unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut length, filter, flags) != CR_SUCCESS {
            return None;
        }
        let mut names = vec![0; length as usize];
        if CM_Get_Device_ID_ListW(filter, names.as_mut_ptr(), length, flags) != CR_SUCCESS {
            return None;
        }
        find(&String::from_utf16_lossy(&names))
    }
}

/// They are connected to this computer. Nothing is sent to them.
pub fn plugged() -> bool {
    let Some(address) = address() else { return false };
    unsafe {
        let mut info: BLUETOOTH_DEVICE_INFO = zeroed();
        info.dwSize = size_of::<BLUETOOTH_DEVICE_INFO>() as u32;
        info.Address.Anonymous.ullLong = address;
        BluetoothGetDeviceInfo(null_mut(), &mut info) == 0 && info.fConnected != 0
    }
}

pub fn connect() -> Result<TcpStream> {
    static SOCKETS: Once = Once::new();
    let address = address().ok_or("fone não encontrado")?;
    let silent = || "não consegui abrir a conversa com o fone".to_string();
    unsafe {
        SOCKETS.call_once(|| _ = WSAStartup(0x0202, &mut zeroed()));
        let socket = WinSock::socket(AF_BTH as i32, SOCK_STREAM, BTHPROTO_RFCOMM as i32);
        if socket == INVALID_SOCKET {
            return Err(silent());
        }
        // The standard library only reads and writes, which is the same for every kind of socket.
        let stream = TcpStream::from_raw_socket(socket as _);
        let place = SOCKADDR_BTH {
            addressFamily: AF_BTH,
            btAddr: address,
            port: CHANNEL,
            ..Default::default()
        };
        let size = size_of::<SOCKADDR_BTH>() as i32;
        match WinSock::connect(stream.as_raw_socket() as SOCKET, (&raw const place).cast(), size) {
            0 => Ok(stream),
            _ => Err(silent()),
        }
    }
}

type Notify = Box<dyn Fn() + Send + Sync>;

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

    /// The headphones are connected to this computer. Nothing is sent to them.
    pub fn plugged(&mut self) -> bool {
        if self.ear.radio.load(Ordering::Acquire).is_null() {
            self.listen();
        }
        plugged()
    }

    /// Only the radio itself says who connects, and it may have been taken out and put back.
    fn listen(&mut self) {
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

#[cfg(test)]
mod tests {
    use super::find;

    #[test]
    fn the_address_comes_from_the_serial_line_of_these_headphones() {
        let phone = r"BTHENUM\{00001101-0000-1000-8000-00805F9B34FB}_VID&0001004C_PID&1234\8&1&0&AABBCCDDEEFF_C00000000";
        let sound = r"BTHENUM\{0000110B-0000-1000-8000-00805F9B34FB}_VID&000105D6_PID&000A\8&1&0&0123456789AB_C00000000";
        let serial = r"BTHENUM\{00001101-0000-1000-8000-00805f9b34fb}_VID&000105d6_PID&000a\8&1&0&0123456789AB_C00000000";
        assert_eq!(find(&[phone, sound, serial, ""].join("\0")), Some(0x0123_4567_89AB));
        assert_eq!(find(&[phone, sound].join("\0")), None);
    }
}
