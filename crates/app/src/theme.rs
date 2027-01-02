//! Measures, colors and fonts, in the shape of the Kraken settings panel.
use std::os::windows::io::AsRawHandle;
use std::sync::{Arc, OnceLock};

use egui::style::{ScrollStyle, TextCursorStyle};
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Vec2};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Memory::{CreateFileMappingW, FILE_MAP_READ, MapViewOfFile, PAGE_READONLY};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
use windows::core::{BOOL, w};

pub const RADIUS: f32 = 25.0;
pub const EDGE: f32 = 8.0;
pub const TOP: f32 = 40.0;
pub const MENU: f32 = 188.0;
pub const PAD: f32 = 26.0;
/// The three window buttons, from the right edge.
pub const DOTS: f32 = 80.0;

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

// Outside: top and menu.
pub const WINDOW: Color32 = hex(0x121214);
pub const WINDOW_BORDER: Color32 = hex(0x28282A);
pub const WINDOW_LINE: Color32 = hex(0x222224);
pub const WINDOW_SELECTED: Color32 = hex(0x202022);
// Inside: the sheet.
pub const SHEET: Color32 = Color32::BLACK;
pub const CARD: Color32 = hex(0x0E0E0F);
pub const CARD_HOVER: Color32 = hex(0x18181A);
pub const BORDER: Color32 = hex(0x29292B);
pub const LINE: Color32 = hex(0x1F1F21);
/// Text over the accent color.
pub const ON_ACCENT: Color32 = hex(0x0B0B0C);

pub const TEXT: Color32 = hex(0xEDEDED);
pub const DIM: Color32 = hex(0xA2A2A4);
pub const YELLOW: Color32 = hex(0xFFBD3E);
pub const GREEN: Color32 = hex(0x35C46A);
pub const RED: Color32 = hex(0xFF5F56);
pub const GRAY: Color32 = hex(0x5A5A5E);

/// The accent color of Windows, in the light shade it uses on dark programs.
pub fn accent() -> Color32 {
    let (mut shades, mut size) = ([0u8; 32], 32u32);
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"),
            w!("AccentPalette"),
            RRF_RT_REG_BINARY,
            None,
            Some(shades.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if read.is_err() || size < 32 {
        return hex(0x4CC2FF);
    }
    Color32::from_rgb(shades[4], shades[5], shades[6])
}

/// Whether the person lets Windows animate things.
pub fn animated() -> bool {
    let mut on = BOOL(1);
    let asked = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    asked.is_err() || on.as_bool()
}

/// The look of what egui draws by itself: text fields, numbers and scroll bars.
pub fn style(egui: &egui::Context, accent: Color32) {
    let animated = animated();
    egui.all_styles_mut(|style| {
        if !animated {
            style.animation_time = 0.0;
        }
        style.text_styles.insert(TextStyle::Body, text(13.5));
        style.text_styles.insert(TextStyle::Button, text(13.5));
        style.spacing.item_spacing = Vec2::ZERO;
        style.spacing.scroll = ScrollStyle {
            bar_width: 6.0,
            ..ScrollStyle::floating()
        };
        let visuals = &mut style.visuals;
        // Where the pieces of the screen find the accent color.
        visuals.hyperlink_color = accent;
        visuals.extreme_bg_color = CARD;
        visuals.selection.bg_fill = accent.gamma_multiply(0.35);
        visuals.selection.stroke = Stroke::new(1.0, accent);
        visuals.text_cursor = TextCursorStyle {
            stroke: Stroke::new(1.5, accent),
            ..Default::default()
        };
        let widgets = &mut visuals.widgets;
        for (state, fill, border) in [
            (&mut widgets.inactive, CARD, BORDER),
            (&mut widgets.hovered, CARD_HOVER, GRAY),
            (&mut widgets.active, CARD_HOVER, accent),
        ] {
            (state.bg_fill, state.weak_bg_fill) = (fill, fill);
            state.bg_stroke = Stroke::new(1.0, border);
            state.fg_stroke = Stroke::new(1.0, TEXT);
            state.corner_radius = CornerRadius::same(7);
            state.expansion = 0.0;
        }
        // The handle of the scroll bars.
        widgets.inactive.bg_fill = BORDER;
        widgets.hovered.bg_fill = GRAY;
        widgets.active.bg_fill = GRAY;
    });
}

/// A file seen as memory. Only what is used of it is read, and Windows shares that with the other programs. It
/// stays for as long as the program does.
fn mapped(path: &str) -> std::io::Result<&'static [u8]> {
    let file = std::fs::File::open(path)?;
    let size = file.metadata()?.len() as usize;
    unsafe {
        let map = CreateFileMappingW(HANDLE(file.as_raw_handle()), None, PAGE_READONLY, 0, 0, None)?;
        let view = MapViewOfFile(map, FILE_MAP_READ, 0, 0, 0);
        let _ = CloseHandle(map); // the view keeps it
        match view.Value.is_null() {
            true => Err(std::io::Error::last_os_error()),
            false => Ok(std::slice::from_raw_parts(view.Value.cast(), size)),
        }
    }
}

/// The fonts of Windows itself; nothing is embedded.
pub fn fonts(egui: &egui::Context) -> std::io::Result<()> {
    // The screen starts over when the graphics card does, with the same fonts.
    static FILES: OnceLock<[&[u8]; 3]> = OnceLock::new();
    let files = match FILES.get() {
        Some(files) => files,
        None => {
            let folder = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()) + r"\Fonts\";
            let read = |file: &str| mapped(&(folder.clone() + file));
            // Windows 11, then Windows 10.
            let icons = read("SegoeIcons.ttf").or_else(|_| read("segmdl2.ttf"))?;
            let files = [read("segoeui.ttf")?, read("seguisb.ttf")?, icons];
            FILES.get_or_init(|| files)
        }
    };
    let mut fonts = FontDefinitions::empty();
    for (name, bytes) in ["text", "semibold", "icons"].into_iter().zip(files) {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
        fonts.families.insert(FontFamily::Name(name.into()), vec![name.into()]);
    }
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec!["text".into()]);
    }
    egui.set_fonts(fonts);
    Ok(())
}

pub fn text(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("text".into()))
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn icon(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}
