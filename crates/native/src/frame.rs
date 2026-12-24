//! What each part of the window is to Windows: with the right answer it moves, resizes, snaps and
//! maximizes the window by itself.
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use winit::event_loop::EventLoopProxy;

use crate::Event;
use crate::theme::{DOTS, TOP};

/// How far from the edge the window can be resized; round corners need more to hold.
const GRIP: i32 = 6;
const CORNER_GRIP: i32 = 14;

/// The part at a point, in logical pixels.
fn part((x, y): (i32, i32), (width, height): (i32, i32), maximized: bool) -> u32 {
    if !maximized {
        let edges = |grip| (x < grip, y < grip, x >= width - grip, y >= height - grip);
        let corner = edges(CORNER_GRIP);
        let near_corner = (corner.0 || corner.2) && (corner.1 || corner.3);
        match if near_corner { corner } else { edges(GRIP) } {
            (true, true, ..) => return HTTOPLEFT,
            (_, true, true, _) => return HTTOPRIGHT,
            (true, _, _, true) => return HTBOTTOMLEFT,
            (_, _, true, true) => return HTBOTTOMRIGHT,
            (true, ..) => return HTLEFT,
            (_, true, ..) => return HTTOP,
            (_, _, true, _) => return HTRIGHT,
            (.., true) => return HTBOTTOM,
            _ => {}
        }
    }
    if y < TOP as i32 && x < width - DOTS as i32 {
        HTCAPTION
    } else {
        HTCLIENT
    }
}

unsafe extern "system" fn listen(window: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, proxy: usize) -> LRESULT {
    match message {
        WM_NCHITTEST => {
            // The point comes as two signed halves: screens to the left are negative.
            let mut at = POINT {
                x: l.0 as i16 as i32,
                y: (l.0 >> 16) as i16 as i32,
            };
            let mut size = RECT::default();
            // Inside the window, because a maximized one goes a little beyond the screen.
            let (dpi, maximized) = unsafe {
                let _ = ScreenToClient(window, &mut at);
                let _ = GetClientRect(window, &mut size);
                (GetDpiForWindow(window).max(96) as i32, IsZoomed(window).as_bool())
            };
            let logical = |x: i32, y: i32| (x * 96 / dpi, y * 96 / dpi);
            return LRESULT(part(logical(at.x, at.y), logical(size.right, size.bottom), maximized) as isize);
        }
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            let proxy = unsafe { &*(proxy as *const EventLoopProxy<Event>) };
            let _ = proxy.send_event(Event::Colors);
        }
        _ => {}
    }
    unsafe { DefSubclassProc(window, message, w, l) }
}

/// Called once: the window lives as long as the program, and so does what it listens with.
pub fn attach(window: HWND, proxy: EventLoopProxy<Event>) {
    let proxy = Box::leak(Box::new(proxy));
    unsafe {
        let _ = SetWindowSubclass(window, Some(listen), 1, &raw const *proxy as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_resize_and_the_top_moves() {
        let size = (1180, 740);
        for (at, expected) in [
            ((2, 300), HTLEFT),
            ((1177, 300), HTRIGHT),
            ((600, 2), HTTOP),
            ((600, 737), HTBOTTOM),
            ((10, 10), HTTOPLEFT),
            ((1170, 730), HTBOTTOMRIGHT),
            ((600, 20), HTCAPTION),
            ((1150, 20), HTCLIENT),
            ((600, 300), HTCLIENT),
        ] {
            assert_eq!(part(at, size, false), expected, "{at:?}");
        }
        assert_eq!(part((2, 2), size, true), HTCAPTION);
        assert_eq!(part((2, 300), size, true), HTCLIENT);
    }
}
