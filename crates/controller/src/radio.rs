//! Turns a Bluetooth device off by ending its connection. Nothing is sent to the device itself.
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;

use windows_sys::Win32::Devices::Bluetooth::*;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::IO::DeviceIoControl;

/// From `bthioctl.h`, which `windows-sys` leaves out.
const IOCTL_BTH_DISCONNECT_DEVICE: u32 = 0x41_000C;

/// The address, from a serial number such as `c999a0886a17`.
pub fn address(serial: &str) -> Option<u64> {
    let digits: String = serial.chars().filter(|c| !matches!(c, ':' | '-')).collect();
    (digits.len() == 12).then(|| u64::from_str_radix(&digits, 16).ok()).flatten()
}

pub fn disconnect(address: u64) -> bool {
    let mut done = false;
    unsafe {
        let mut wanted: BLUETOOTH_FIND_RADIO_PARAMS = zeroed();
        wanted.dwSize = size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32;
        let mut radio = null_mut();
        let search = BluetoothFindFirstRadio(&wanted, &mut radio);
        if search.is_null() {
            return false;
        }
        loop {
            let (input, size) = ((&raw const address).cast(), size_of::<u64>() as u32);
            let mut count = 0;
            done |= DeviceIoControl(
                radio,
                IOCTL_BTH_DISCONNECT_DEVICE,
                input,
                size,
                null_mut(),
                0,
                &mut count,
                null_mut(),
            ) != 0;
            CloseHandle(radio);
            if done || BluetoothFindNextRadio(search, &mut radio) == 0 {
                break;
            }
        }
        BluetoothFindRadioClose(search);
    }
    done
}
