//! What the screen calls the functions of the mouse and the keys of the keyboard.
use winit::keyboard::KeyCode::{self, *};

use crate::mouse::settings::{Button, Settings};

/// The functions a button has at hand, and then the others by subject.
pub const MAIN: [&str; 6] = ["left", "right", "middle", "back", "forward", "dpi_cycle"];
pub const GROUPS: [(&str, &[&str]); 4] = [
    (
        "Atalhos do Windows",
        &[
            "copy",
            "paste",
            "cut",
            "undo",
            "redo",
            "select_all",
            "save",
            "open",
            "new",
            "print",
            "find",
            "zoom_in",
            "zoom_out",
            "alt_tab",
            "desktop",
            "close_window",
            "run",
            "lock",
            "screenshot",
        ],
    ),
    (
        "Mídia",
        &[
            "play_pause",
            "media_stop",
            "prev_track",
            "next_track",
            "volume_up",
            "volume_down",
            "mute",
            "media_player",
        ],
    ),
    (
        "Sistema e navegador",
        &[
            "my_computer",
            "calculator",
            "email",
            "browser_back",
            "browser_forward",
            "browser_home",
            "browser_refresh",
            "browser_stop",
            "browser_search",
            "browser_favorites",
        ],
    ),
    (
        "Mais do mouse",
        &[
            "double",
            "fire",
            "scroll_up",
            "scroll_down",
            "tilt_left",
            "tilt_right",
            "dpi_up",
            "dpi_down",
            "easy_aim",
        ],
    ),
];

const ACTIONS: [(&str, &str); 54] = [
    ("left", "Clique esquerdo"),
    ("right", "Clique direito"),
    ("middle", "Clique do meio"),
    ("back", "Voltar"),
    ("forward", "Avançar"),
    ("double", "Clique duplo"),
    ("fire", "Tiro rápido"),
    ("scroll_up", "Rolar para cima"),
    ("scroll_down", "Rolar para baixo"),
    ("tilt_left", "Rolar à esquerda"),
    ("tilt_right", "Rolar à direita"),
    ("off", "Desativado"),
    ("dpi_cycle", "Alternar DPI"),
    ("dpi_up", "DPI +"),
    ("dpi_down", "DPI −"),
    ("easy_aim", "Mira precisa"),
    ("copy", "Copiar"),
    ("paste", "Colar"),
    ("cut", "Recortar"),
    ("undo", "Desfazer"),
    ("redo", "Refazer"),
    ("select_all", "Selecionar tudo"),
    ("save", "Salvar"),
    ("open", "Abrir"),
    ("new", "Novo"),
    ("print", "Imprimir"),
    ("find", "Procurar"),
    ("zoom_in", "Aproximar"),
    ("zoom_out", "Afastar"),
    ("alt_tab", "Trocar janela"),
    ("desktop", "Mostrar área de trabalho"),
    ("close_window", "Fechar janela"),
    ("run", "Executar"),
    ("lock", "Bloquear o PC"),
    ("screenshot", "Capturar tela"),
    ("play_pause", "Tocar / pausar"),
    ("prev_track", "Faixa anterior"),
    ("next_track", "Próxima faixa"),
    ("media_stop", "Parar"),
    ("volume_up", "Volume +"),
    ("volume_down", "Volume −"),
    ("mute", "Mudo"),
    ("media_player", "Abrir player"),
    ("my_computer", "Meu computador"),
    ("calculator", "Calculadora"),
    ("email", "E-mail"),
    ("browser_back", "Página anterior"),
    ("browser_forward", "Próxima página"),
    ("browser_home", "Página inicial"),
    ("browser_refresh", "Recarregar"),
    ("browser_stop", "Parar página"),
    ("browser_search", "Pesquisar"),
    ("browser_favorites", "Favoritos"),
    ("macro", "Macro"),
];

/// Keys by their number in the USB standard, as printed on a Brazilian keyboard.
const KEYS: [(u8, &[&str]); 8] = [
    (
        0x27,
        &["0", "Enter", "Esc", "Backspace", "Tab", "Espaço", "-", "=", "´ [", "[ ]", "] \\"],
    ),
    (0x33, &["Ç ;", "~ '", "' `", ",", ".", "; /", "Caps Lock"]),
    (
        0x46,
        &[
            "Print Screen",
            "Scroll Lock",
            "Pause",
            "Insert",
            "Home",
            "Page Up",
            "Delete",
            "End",
            "Page Down",
            "Seta →",
            "Seta ←",
            "Seta ↓",
            "Seta ↑",
            "Num Lock",
            "Num /",
            "Num *",
            "Num -",
            "Num +",
            "Num Enter",
        ],
    ),
    (0x62, &["Num 0", "Num ,", "\\ |", "Menu"]),
    (0x87, &["/ ?"]),
    (0xE0, &["Ctrl", "Shift", "Alt", "Win"]),
    (0xE4, &["Ctrl direito", "Shift direito", "Alt Gr", "Win direito"]),
    // Not from the standard: the buttons of the mouse inside a macro.
    (
        0xF1,
        &[
            "Clique esquerdo",
            "Clique direito",
            "Clique do meio",
            "Botão voltar",
            "Botão avançar",
        ],
    ),
];

/// The same numbers, by the place of the key on the keyboard.
const CODES: [(u8, &[KeyCode]); 6] = [
    (
        0x04,
        &[
            KeyA,
            KeyB,
            KeyC,
            KeyD,
            KeyE,
            KeyF,
            KeyG,
            KeyH,
            KeyI,
            KeyJ,
            KeyK,
            KeyL,
            KeyM,
            KeyN,
            KeyO,
            KeyP,
            KeyQ,
            KeyR,
            KeyS,
            KeyT,
            KeyU,
            KeyV,
            KeyW,
            KeyX,
            KeyY,
            KeyZ,
            Digit1,
            Digit2,
            Digit3,
            Digit4,
            Digit5,
            Digit6,
            Digit7,
            Digit8,
            Digit9,
            Digit0,
            Enter,
            Escape,
            Backspace,
            Tab,
            Space,
            Minus,
            Equal,
            BracketLeft,
            BracketRight,
            Backslash,
        ],
    ),
    (
        0x33,
        &[
            Semicolon,
            Quote,
            Backquote,
            Comma,
            Period,
            Slash,
            CapsLock,
            F1,
            F2,
            F3,
            F4,
            F5,
            F6,
            F7,
            F8,
            F9,
            F10,
            F11,
            F12,
            PrintScreen,
            ScrollLock,
            Pause,
            Insert,
            Home,
            PageUp,
            Delete,
            End,
            PageDown,
            ArrowRight,
            ArrowLeft,
            ArrowDown,
            ArrowUp,
            NumLock,
            NumpadDivide,
            NumpadMultiply,
            NumpadSubtract,
            NumpadAdd,
            NumpadEnter,
            Numpad1,
            Numpad2,
            Numpad3,
            Numpad4,
            Numpad5,
            Numpad6,
            Numpad7,
            Numpad8,
            Numpad9,
            Numpad0,
            NumpadDecimal,
            IntlBackslash,
            ContextMenu,
        ],
    ),
    (0x68, &[F13, F14, F15, F16, F17, F18, F19, F20, F21, F22, F23, F24]),
    (0x87, &[IntlRo]),
    (0xE0, &[ControlLeft, ShiftLeft, AltLeft, SuperLeft]),
    (0xE4, &[ControlRight, ShiftRight, AltRight, SuperRight]),
];

/// Keys that hold others, such as Ctrl.
pub const HOLDERS: std::ops::Range<u8> = 0xE0..0xE8;
pub const CLICKS: std::ops::RangeInclusive<u8> = 0xF1..=0xF5;

pub fn number(code: KeyCode) -> Option<u8> {
    CODES
        .iter()
        .find_map(|(first, codes)| Some(first + codes.iter().position(|known| *known == code)? as u8))
}

/// Every key, except the ones that hold others.
pub fn keys() -> impl Iterator<Item = u8> {
    CODES[..4].iter().flat_map(|(first, codes)| *first..first + codes.len() as u8)
}

pub fn key(number: u8) -> String {
    match number {
        0x04..=0x1D => char::from(b'A' + number - 0x04).into(),
        0x1E..=0x26 => (number - 0x1D).to_string(),
        0x3A..=0x45 => format!("F{}", number - 0x39),
        0x59..=0x61 => format!("Num {}", number - 0x58),
        0x68..=0x73 => format!("F{}", number - 0x5B),
        _ => KEYS
            .iter()
            .find_map(|(first, names)| names.get(number.checked_sub(*first)? as usize))
            .map_or_else(|| format!("Tecla {number}"), |name| name.to_string()),
    }
}

pub fn combination(mods: u8, number: u8) -> String {
    let held = ["Ctrl", "Shift", "Alt", "Win"].iter().enumerate();
    let held = held.filter(|(bit, _)| mods >> bit & 1 == 1).map(|(_, name)| name.to_string());
    let keys: Vec<String> = held.chain((number != 0).then(|| key(number))).collect();
    keys.join(" + ")
}

pub fn action(id: &str) -> &str {
    ACTIONS.iter().find(|(known, _)| *known == id).map_or(id, |(_, name)| name)
}

/// What a button does.
pub fn button(button: &Button, settings: &Settings) -> String {
    match button.action.as_str() {
        "key" => combination(button.mods.unwrap_or(0), button.key.unwrap_or(0)),
        "macro" => match settings.macro_of(button) {
            Some(one) => format!("Macro: {}", one.name),
            None => "Macro".into(),
        },
        id => action(id).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mouse::settings::{Macro, Mode};

    #[test]
    fn keys_have_the_names_of_the_keyboard() {
        let names: Vec<_> = [
            0x04, 0x1E, 0x27, 0x28, 0x31, 0x33, 0x45, 0x4F, 0x59, 0x62, 0x63, 0x68, 0x87, 0xE6, 0xFF,
        ]
        .map(key)
        .into();
        let expected = [
            "A",
            "1",
            "0",
            "Enter",
            "] \\",
            "Ç ;",
            "F12",
            "Seta →",
            "Num 1",
            "Num 0",
            "Num ,",
            "F13",
            "/ ?",
            "Alt Gr",
            "Tecla 255",
        ];
        assert_eq!(names, expected);
    }

    #[test]
    fn buttons_say_what_they_do() {
        let mut settings = Settings::default();
        settings.macros.push(Macro {
            id: "a".into(),
            name: "Combo".into(),
            mode: Mode::Times,
            repeat: 1,
            events: Vec::new(),
        });
        let name = |of: Button| button(&of, &settings);
        assert_eq!(name(Button::of_macro("a")), "Macro: Combo");
        assert_eq!(name(Button::of_macro("b")), "Macro");
        assert_eq!(name(Button::keys(9, 0)), "Ctrl + Win");
        assert_eq!(name(Button::keys(5, 0x28)), "Ctrl + Alt + Enter");
        assert_eq!(name(Button::new("dpi_up")), "DPI +");
    }

    #[test]
    fn every_function_and_key_on_the_lists_has_a_name() {
        let grouped = GROUPS.iter().flat_map(|(_, ids)| ids.iter());
        for id in MAIN.iter().chain(grouped).chain(["off"].iter()) {
            assert_ne!(action(id), *id);
            let button = serde_json::json!({ "action": id });
            let left = serde_json::json!({ "action": "left" });
            let all = [button, left.clone(), left.clone(), left.clone(), left.clone(), left];
            assert!(umbra_mouse::protocol::buttons_report(&all).is_ok(), "{id}");
        }
        assert_eq!(
            MAIN.len() + GROUPS.iter().map(|(_, ids)| ids.len()).sum::<usize>() + 2,
            ACTIONS.len()
        );
        for number in keys().chain(HOLDERS).chain(CLICKS) {
            assert!(!key(number).starts_with("Tecla"), "{number:#x}");
        }
    }

    #[test]
    fn keys_are_known_by_their_place() {
        for (code, expected) in [
            (KeyA, 0x04),
            (Digit0, 0x27),
            (F12, 0x45),
            (Numpad0, 0x62),
            (IntlRo, 0x87),
            (AltRight, 0xE6),
        ] {
            assert_eq!(number(code), Some(expected));
        }
        assert_eq!(number(MediaStop), None);
    }
}
