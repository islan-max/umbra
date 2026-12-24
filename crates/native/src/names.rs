//! What the screen calls the functions of the mouse and the keys of the keyboard.
use serde_json::Value;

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
const KEYS: [(u64, &[&str]); 7] = [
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
];

fn key(number: u64) -> String {
    match number {
        0x04..=0x1D => char::from(b'A' + (number - 0x04) as u8).into(),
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

/// What a button does. `macros` are the ones of the same profile.
pub fn action(button: &Value, macros: &Value) -> String {
    let id = button["action"].as_str().unwrap_or_default();
    if id == "key" {
        let held = button["mods"].as_u64().unwrap_or(0);
        let mut keys: Vec<String> = ["Ctrl", "Shift", "Alt", "Win"]
            .iter()
            .enumerate()
            .filter(|(bit, _)| held >> bit & 1 == 1)
            .map(|(_, name)| name.to_string())
            .collect();
        if let Some(number) = button["key"].as_u64().filter(|number| *number != 0) {
            keys.push(key(number));
        }
        return keys.join(" + ");
    }
    let name = ACTIONS.iter().find(|(known, _)| *known == id).map_or(id, |(_, name)| name);
    let chosen = macros.as_array().and_then(|all| all.iter().find(|m| m["id"] == button["macro"]));
    match chosen.filter(|_| id == "macro").and_then(|chosen| chosen["name"].as_str()) {
        Some(chosen) => format!("{name}: {chosen}"),
        None => name.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
    fn macros_show_their_name() {
        let macros = json!([{ "id": "a", "name": "Combo" }]);
        assert_eq!(action(&json!({ "action": "macro", "macro": "a" }), &macros), "Macro: Combo");
        assert_eq!(action(&json!({ "action": "macro", "macro": "b" }), &macros), "Macro");
        assert_eq!(action(&json!({ "action": "key", "mods": 9, "key": 0 }), &macros), "Ctrl + Win");
    }
}
