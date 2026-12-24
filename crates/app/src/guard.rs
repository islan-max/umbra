//! `umbra --guarda`: watches for the VirgoPro's Mac mode, which rewrites the keyboard so
//! that Windows and Alt change places. No window and no icon.
//!
//! It sleeps until Windows says something was typed or a device arrived, then reads the
//! keyboard's keymap two seconds later. What was typed is never read.

use std::cell::Cell;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::Arc;

use umbra_core::data_dir;
use umbra_keyboard::controller::Controller;
use umbra_keyboard::device::Keyboard;
use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Input::{RAWINPUTDEVICE, RIDEV_DEVNOTIFY, RIDEV_INPUTSINK, RegisterRawInputDevices};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// How long after the first key press the keyboard is read.
const DELAY_MS: u32 = 2000;
const TIMER: usize = 1;

thread_local! {
    static PENDING: Cell<bool> = const { Cell::new(false) };
    /// Set when a repair did not stick, so the keyboard is not written over and over.
    static GAVE_UP: Cell<bool> = const { Cell::new(false) };
}

fn schedule(window: HWND) {
    if !PENDING.replace(true) {
        unsafe { SetTimer(window, TIMER, DELAY_MS, None) };
    }
}

unsafe extern "system" fn handle(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_INPUT => schedule(window),
        WM_INPUT_DEVICE_CHANGE => {
            GAVE_UP.set(false);
            schedule(window);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn run() {
    let name = wide("umbra-guarda");
    let instance = unsafe {
        CreateMutexW(null(), 0, name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        GetModuleHandleW(null())
    };
    let window = unsafe {
        let mut class: WNDCLASSW = zeroed();
        class.lpfnWndProc = Some(handle);
        class.hInstance = instance;
        class.lpszClassName = name.as_ptr();
        RegisterClassW(&class);
        CreateWindowExW(
            0,
            name.as_ptr(),
            name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            instance,
            null(),
        )
    };
    // Generic desktop page, keyboard usage.
    let keyboards = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 6,
        dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY,
        hwndTarget: window,
    };
    if window.is_null() || unsafe { RegisterRawInputDevices(&keyboards, 1, size_of::<RAWINPUTDEVICE>() as u32) } == 0 {
        std::process::exit(1);
    }
    let controller = Controller::new(Arc::new(Keyboard::new()), data_dir().join("keyboard-backups"));
    schedule(window);
    let mut message: MSG = unsafe { zeroed() };
    while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
        if message.message == WM_TIMER {
            unsafe { KillTimer(window, TIMER) };
            PENDING.set(false);
            // An absent keyboard is not an error: the next key press or arrival tries again.
            if !GAVE_UP.get()
                && controller
                    .undo_mac_swap()
                    .is_err_and(|error| error.to_string().contains("não guardou"))
            {
                GAVE_UP.set(true);
            }
        } else {
            unsafe { DispatchMessageW(&message) };
        }
    }
}
