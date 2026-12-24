//! Measures, colors and fonts, in the shape of the Kraken settings panel.
use std::sync::Arc;

use egui::style::{ScrollStyle, TextCursorStyle};
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Vec2};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
use windows::core::w;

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

/// The look of what egui draws by itself: text fields, numbers and scroll bars.
pub fn style(egui: &egui::Context, accent: Color32) {
    egui.all_styles_mut(|style| {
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

/// The fonts of Windows itself; nothing is embedded.
pub fn fonts(egui: &egui::Context) -> std::io::Result<()> {
    let folder = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()) + r"\Fonts\";
    let read = |file: &str| std::fs::read(folder.clone() + file);
    let mut fonts = FontDefinitions::empty();
    for (name, bytes) in [
        ("text", read("segoeui.ttf")?),
        ("semibold", read("seguisb.ttf")?),
        // Windows 11, then Windows 10.
        ("icons", read("SegoeIcons.ttf").or_else(|_| read("segmdl2.ttf"))?),
    ] {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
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
