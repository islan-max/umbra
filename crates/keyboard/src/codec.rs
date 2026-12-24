//! Translates the keyboard's raw bytes to plain data and back.
//!
//! Every function here is pure: no device access.
use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use umbra_core::Result;

// ---------------------------------------------------------------- key catalog
const KB: u8 = 0x10;
const MEDIA: u8 = 0x20;
const SYSTEM: u8 = 0x30;
const MOUSE: u8 = 0x40;
pub const MACRO_MODE: u8 = 0x50;
pub const MACRO_COUNT: u8 = 0x51;
const FUNCTION: u8 = 0x60;
const COMBO: u8 = 0x70;
const ADV_DKS: u8 = 0x80;
const ADV_MT: u8 = 0x81;
const ADV_TGL: u8 = 0x82;
const ADV_SOCD: u8 = 0x83;
const ADV_RS: u8 = 0x84;

fn advanced_name(type_: u8) -> Option<&'static str> {
    Some(match type_ {
        ADV_DKS => "dks",
        ADV_MT => "mt",
        ADV_TGL => "tgl",
        ADV_SOCD => "socd",
        ADV_RS => "rs",
        _ => return None,
    })
}

pub struct Entry {
    pub id: String,
    pub label: String,
    pub group: &'static str,
    pub raw: [u8; 3],
}

pub struct Catalog {
    pub entries: Vec<Entry>,
    by_id: HashMap<String, usize>,
    by_bytes: HashMap<[u8; 3], usize>,
}

impl Catalog {
    fn add(&mut self, group: &'static str, kind: u8, items: &[(String, String, u8, u8)]) {
        for (id, label, b1, b2) in items {
            self.by_id.insert(id.clone(), self.entries.len());
            let raw = [kind, *b1, *b2];
            self.by_bytes.entry(raw).or_insert(self.entries.len());
            self.entries.push(Entry {
                id: id.clone(),
                label: label.clone(),
                group,
                raw,
            });
        }
    }

    fn plain(&mut self, group: &'static str, items: &[(String, String, u8)]) {
        let all: Vec<_> = items
            .iter()
            .map(|(id, label, code)| (id.clone(), label.clone(), 0, *code))
            .collect();
        self.add(group, KB, &all);
    }

    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.by_id.get(id).map(|&i| &self.entries[i])
    }

    fn key(&self, id: &str) -> Result<&Entry> {
        self.get(id).ok_or_else(|| format!("tecla desconhecida: {id}"))
    }

    fn id_of(&self, raw: [u8; 3]) -> Option<&str> {
        self.by_bytes.get(&raw).map(|&i| self.entries[i].id.as_str())
    }

    fn modifier_bit(&self, id: &str) -> Option<u8> {
        self.get(id).filter(|e| e.group == "Modificadores").map(|e| e.raw[1])
    }
}

fn row(id: &str, label: &str, code: u8) -> (String, String, u8) {
    (id.into(), label.into(), code)
}

fn extra(id: &str, label: &str, b1: u8, b2: u8) -> (String, String, u8, u8) {
    (id.into(), label.into(), b1, b2)
}

pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut c = Catalog {
            entries: Vec::new(),
            by_id: HashMap::new(),
            by_bytes: HashMap::new(),
        };
        let letters: Vec<_> = (0..26u8).map(|i| ((b'A' + i) as char).to_string()).collect();
        c.plain(
            "Letras",
            &letters
                .iter()
                .enumerate()
                .map(|(i, l)| (format!("Key{l}"), l.clone(), 0x04 + i as u8))
                .collect::<Vec<_>>(),
        );
        c.plain(
            "Números",
            &"1234567890"
                .chars()
                .enumerate()
                .map(|(i, d)| (format!("Digit{d}"), d.to_string(), 0x1E + i as u8))
                .collect::<Vec<_>>(),
        );
        c.plain(
            "Símbolos",
            &[
                row("Backquote", "' \"", 0x35),
                row("Minus", "- _", 0x2D),
                row("Equal", "= +", 0x2E),
                row("BracketLeft", "´ `", 0x2F),
                row("BracketRight", "[ {", 0x30),
                row("Backslash", "\\ | (US)", 0x31),
                row("K42", "] }", 0x32),
                row("Semicolon", "Ç", 0x33),
                row("Quote", "~ ^", 0x34),
                row("K45", "\\ |", 0x64),
                row("Comma", ", <", 0x36),
                row("Period", ". >", 0x37),
                row("Slash", "; :", 0x38),
                row("K56", "/ ?", 0x87),
            ],
        );
        c.plain(
            "Edição",
            &[
                row("Escape", "Esc", 0x29),
                row("Tab", "Tab", 0x2B),
                row("CapsLock", "Caps Lock", 0x39),
                row("Enter", "Enter", 0x28),
                row("Backspace", "Backspace", 0x2A),
                row("Space", "Espaço", 0x2C),
                row("Insert", "Insert", 0x49),
                row("Delete", "Delete", 0x4C),
                row("App", "Menu", 0x65),
            ],
        );
        c.plain(
            "Navegação",
            &[
                row("ArrowUp", "↑", 0x52),
                row("ArrowDown", "↓", 0x51),
                row("ArrowLeft", "←", 0x50),
                row("ArrowRight", "→", 0x4F),
                row("Home", "Home", 0x4A),
                row("End", "End", 0x4D),
                row("PageUp", "PgUp", 0x4B),
                row("PageDown", "PgDn", 0x4E),
                row("PrintScreen", "Print Screen", 0x46),
                row("ScrollLock", "Scroll Lock", 0x47),
                row("Pause", "Pause", 0x48),
            ],
        );
        c.plain(
            "Funções F",
            &(1..=12u8).map(|i| (format!("F{i}"), format!("F{i}"), 0x39 + i)).collect::<Vec<_>>(),
        );
        c.add(
            "Modificadores",
            KB,
            &[
                extra("ControlLeft", "Ctrl esq.", 0x01, 0),
                extra("ShiftLeft", "Shift esq.", 0x02, 0),
                extra("AltLeft", "Alt", 0x04, 0),
                extra("MetaLeft", "Windows", 0x08, 0),
                extra("ControlRight", "Ctrl dir.", 0x10, 0),
                extra("ShiftRight", "Shift dir.", 0x20, 0),
                extra("AltRight", "Alt Gr", 0x40, 0),
                extra("MetaRight", "Windows dir.", 0x80, 0),
            ],
        );
        c.plain(
            "Teclado numérico",
            &(0..10u8)
                .map(|i| (format!("Numpad{i}"), format!("Num {i}"), if i == 0 { 0x62 } else { 0x58 + i }))
                .collect::<Vec<_>>(),
        );
        c.plain(
            "Teclado numérico",
            &[
                row("NumLock", "Num Lock", 0x53),
                row("NumpadDivide", "Num /", 0x54),
                row("NumpadMultiply", "Num *", 0x55),
                row("NumpadSubtract", "Num -", 0x56),
                row("NumpadAdd", "Num +", 0x57),
                row("NumpadEnter", "Num Enter", 0x58),
                row("NumpadDecimal", "Num ,", 0x63),
            ],
        );
        c.add(
            "Multimídia",
            MEDIA,
            &[
                extra("PLAY", "Tocar / pausar", 0xCD, 0),
                extra("STOP", "Parar", 0xB7, 0),
                extra("PREV", "Faixa anterior", 0xB6, 0),
                extra("NEXT", "Próxima faixa", 0xB5, 0),
                extra("VOL_DEC", "Volume −", 0xEA, 0),
                extra("VOL_ADD", "Volume +", 0xE9, 0),
                extra("Mute", "Mudo", 0xE2, 0),
                extra("MEDIA", "Abrir player", 0x83, 0x01),
            ],
        );
        c.add(
            "Atalhos do Windows",
            MEDIA,
            &[
                extra("Calc", "Calculadora", 0x92, 0x01),
                extra("MAIL", "E-mail", 0x8A, 0x01),
                extra("WEB_COMPUTER", "Meu computador", 0x94, 0x01),
                extra("WEB", "Navegador", 0x23, 0x02),
                extra("SEARCH", "Pesquisar", 0x21, 0x02),
                extra("WEB_BACK", "Voltar página", 0x24, 0x02),
                extra("WEB_FORWARD", "Avançar página", 0x25, 0x02),
                extra("WEB_REFRESH", "Atualizar página", 0x27, 0x02),
                extra("WEB_STOP", "Parar página", 0x26, 0x02),
                extra("WEB_FAVORITE", "Favoritos", 0x2A, 0x02),
            ],
        );
        c.add(
            "Energia",
            SYSTEM,
            &[
                extra("POWER", "Desligar PC", 1, 0),
                extra("SLEEP", "Suspender", 2, 0),
                extra("WAKE", "Acordar", 4, 0),
            ],
        );
        c.add(
            "Mouse",
            MOUSE,
            &[
                extra("MS_LEFT", "Clique esquerdo", 0x01, 0),
                extra("MS_RIGHT", "Clique direito", 0x02, 0),
                extra("MS_MIDDLE", "Clique do meio", 0x04, 0),
                extra("MS_BACK_KEY", "Botão voltar", 0x08, 0),
                extra("MS_FORWORD_KEY", "Botão avançar", 0x10, 0),
            ],
        );
        c.add("Especial", FUNCTION, &[extra("WakeUp", "Fn", 1, 0)]);
        c.add("Especial", KB, &[extra("Disabled", "Desativada", 0, 0)]);
        c
    })
}

/// What a key does, as the interface sees it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Action {
    Key {
        id: String,
    },
    Combo {
        mods: Vec<String>,
        id: String,
    },
    Macro {
        index: u32,
        #[serde(default = "once")]
        mode: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        count: Option<u32>,
    },
    Advanced {
        r#type: String,
    },
    Empty,
    Unknown {
        raw: String,
    },
}

fn once() -> String {
    "once".into()
}

fn in_range(value: i64, low: i64, high: i64, name: &str) -> Result<i64> {
    if (low..=high).contains(&value) {
        Ok(value)
    } else {
        Err(format!("{name} fora do limite ({low} a {high})"))
    }
}

/// The 3 bytes stored in the keymap for an action.
pub fn key_bytes(action: &Action) -> Result<[u8; 3]> {
    let catalog = catalog();
    match action {
        Action::Key { id } => Ok(catalog.key(id)?.raw),
        Action::Combo { mods, id } => {
            let mut bits = 0;
            for name in mods {
                bits |= catalog
                    .modifier_bit(name)
                    .ok_or_else(|| format!("modificador desconhecido: {name}"))?;
            }
            let [type_, _, code] = catalog.key(id)?.raw;
            if bits == 0 || type_ != KB || code == 0 {
                return Err("um atalho precisa de Ctrl/Shift/Alt/Win e de uma tecla comum".into());
            }
            Ok([COMBO, bits, code])
        }
        Action::Macro { index, mode, count } => {
            let index = in_range(*index as i64, 0, 63, "macro")? as u8;
            if mode == "count" {
                return Ok([MACRO_COUNT, index, in_range(count.unwrap_or(1) as i64, 1, 255, "repetições")? as u8]);
            }
            let mode = match mode.as_str() {
                "once" => 0,
                "hold" => 1,
                "toggle" => 2,
                _ => return Err("modo de macro desconhecido".into()),
            };
            Ok([MACRO_MODE, index, mode])
        }
        _ => Err("tipo de ação desconhecido".into()),
    }
}

/// The two keymaps to write, in order, to put Windows and Alt back after the firmware's Mac
/// mode swapped them. `None` when there is nothing to repair.
///
/// Seen on the device: after the swap the keyboard drops writes of a plain Alt or Windows key,
/// and depending on what a key holds it scrambles them. It does store the combination form,
/// which types the same, over a neutral key.
pub fn undo_mac_swap(keys: &[u8]) -> Option<[Vec<u8>; 2]> {
    const MENU: [u8; 3] = [KB, 0, 0x65];
    // Positions of the Windows, Alt and Alt Gr keys in the keymap.
    let [win, alt, alt_gr] = [61, 62, 69].map(|slot| slot * 3..slot * 3 + 3);
    let found = [keys.get(win.clone())?, keys.get(alt.clone())?];
    let broken = [
        [[KB, 0x04, 0], [KB, 0x08, 0]], // swapped
        [[KB, 0, 0x08], [KB, 0, 0x04]], // scrambled into the letters E and A
        [MENU, MENU],                   // a repair that was interrupted
    ];
    if !broken.iter().any(|[w, a]| found[0] == w && found[1] == a) {
        return None;
    }
    let mut fixed = keys.to_vec();
    if keys.get(alt_gr.clone())? == [KB, 0x80, 0] {
        fixed[alt_gr].copy_from_slice(&[COMBO, 0x40, 0]);
    }
    let mut neutral = fixed.clone();
    neutral[win.clone()].copy_from_slice(&MENU);
    neutral[alt.clone()].copy_from_slice(&MENU);
    fixed[win].copy_from_slice(&[COMBO, 0x08, 0]);
    fixed[alt].copy_from_slice(&[COMBO, 0x04, 0]);
    Some([neutral, fixed])
}

pub fn key_action(raw: [u8; 3]) -> Action {
    let catalog = catalog();
    let [type_, b1, b2] = raw;
    if let Some(id) = catalog.id_of(raw) {
        return Action::Key { id: id.into() };
    }
    if raw == [0, 0, 0] {
        return Action::Empty;
    }
    // A modifier on its own in the combination form, which types the same as the plain one.
    if type_ == COMBO
        && b2 == 0
        && let Some(e) = catalog.entries.iter().find(|e| e.group == "Modificadores" && e.raw[1] == b1)
    {
        return Action::Key { id: e.id.clone() };
    }
    if type_ == COMBO {
        let mods: Vec<String> = catalog
            .entries
            .iter()
            .filter(|e| e.group == "Modificadores" && b1 & e.raw[1] != 0)
            .map(|e| e.id.clone())
            .collect();
        if let (Some(id), false) = (catalog.id_of([KB, 0, b2]), mods.is_empty()) {
            return Action::Combo { mods, id: id.into() };
        }
    }
    if type_ == MACRO_MODE && b2 <= 2 {
        return Action::Macro {
            index: b1 as u32,
            mode: ["once", "hold", "toggle"][b2 as usize].into(),
            count: None,
        };
    }
    if type_ == MACRO_COUNT {
        return Action::Macro {
            index: b1 as u32,
            mode: "count".into(),
            count: Some(b2 as u32),
        };
    }
    if let Some(name) = advanced_name(type_) {
        return Action::Advanced { r#type: name.into() };
    }
    Action::Unknown {
        raw: umbra_core::hex(&raw),
    }
}

// ---------------------------------------------------------------- device description

/// Device description returned by GET_INFO (64 bytes).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Info {
    pub key_slots: usize,
    pub macro_bytes: usize,
    pub key_count: usize,
    pub travel_bytes: usize,
    pub advanced_bytes: usize,
    pub firmware: String,
    pub light_max: i64,
    pub speed_max: i64,
    pub step_mm: f64,
    pub travel_max: i64,
    pub press_max: i64,
    pub press_min: i64,
    pub rapid_max: i64,
    pub rapid_min: i64,
    pub deadzone_max: i64,
    pub default_press: i64,
    pub default_release: i64,
    pub default_rapid_on: i64,
    pub default_rapid_press: i64,
    pub default_rapid_release: i64,
    pub default_deadzone: i64,
}

fn u16_at(data: &[u8], i: usize) -> i64 {
    (data[i] as i64) | ((data[i + 1] as i64) << 8)
}

fn put16(data: &mut [u8], i: usize, value: i64) {
    data[i] = value as u8;
    data[i + 1] = (value >> 8) as u8;
}

fn round3(x: f64) -> f64 {
    (x * 1000.0).round_ties_even() / 1000.0
}

pub fn parse_info(p: &[u8]) -> Result<Info> {
    if p.len() < 43 {
        return Err("resposta curta demais do teclado".into());
    }
    let unit = if p[16] & 0x80 != 0 { 0.001 } else { 0.01 };
    Ok(Info {
        key_slots: p[4] as usize,
        macro_bytes: p[5] as usize * 256,
        key_count: p[6] as usize,
        travel_bytes: p[7] as usize * 10,
        advanced_bytes: p[8] as usize * 64,
        firmware: format!("{:x}.{:x}", p[11], p[10]),
        light_max: if p[12] != 0 { p[12] as i64 } else { 4 },
        speed_max: if p[13] != 0 { p[13] as i64 } else { 4 },
        step_mm: round3((p[16] & 0x7F) as f64 * unit),
        travel_max: u16_at(p, 17),
        press_max: u16_at(p, 19),
        press_min: u16_at(p, 21),
        rapid_max: u16_at(p, 23),
        rapid_min: u16_at(p, 25),
        deadzone_max: u16_at(p, 27),
        default_press: u16_at(p, 29),
        default_release: u16_at(p, 31),
        default_rapid_on: p[33] as i64,
        default_rapid_press: u16_at(p, 37),
        default_rapid_release: u16_at(p, 39),
        default_deadzone: u16_at(p, 41),
    })
}

// ---------------------------------------------------------------- actuation
pub fn decode_travel(data: &[u8], info: &Info) -> Vec<Value> {
    let step = info.step_mm;
    (0..data.len() / 10 * 10)
        .step_by(10)
        .map(|i| {
            let rapid = u16_at(data, i + 4);
            json!({
                "press": round3(u16_at(data, i) as f64 * step),
                "release": round3(u16_at(data, i + 2) as f64 * step),
                "rapid": rapid & 0x4000 != 0,
                "rapid_press": round3((rapid & 0x1FFF) as f64 * step),
                "rapid_release": round3((u16_at(data, i + 6) & 0x1FFF) as f64 * step),
                "deadzone": round3((u16_at(data, i + 8) & 0x0FFF) as f64 * step),
            })
        })
        .collect()
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::Null => false,
        _ => true,
    }
}

fn whole(value: &Value, name: &str) -> Result<i64> {
    value
        .as_f64()
        .map(|x| x as i64)
        .ok_or_else(|| format!("{name} precisa ser um número"))
}

/// A copy of the travel area with `changes` (in mm) applied to the chosen keys.
pub fn edit_travel(data: &[u8], info: &Info, indexes: &[usize], changes: &Value) -> Result<Vec<u8>> {
    let mut data = data.to_vec();
    let step = info.step_mm;
    let units = |name: &str, low: i64, high: i64| -> Result<i64> {
        let mm = changes[name].as_f64().ok_or_else(|| format!("{name} precisa ser um número"))?;
        Ok(((mm / step).round_ties_even() as i64).max(low).min(high))
    };
    let has = |name: &str| changes.get(name).is_some();
    for &index in indexes {
        let i = in_range(index as i64, 0, (data.len() / 10) as i64 - 1, "tecla")? as usize * 10;
        if has("deadzone") {
            let word = u16_at(&data, i + 8);
            put16(&mut data, i + 8, (word & 0xF000) | units("deadzone", 0, info.deadzone_max)?);
        }
        let limit = info.press_max.min(info.travel_max - (u16_at(&data, i + 8) & 0x0FFF));
        if has("press") {
            put16(&mut data, i, units("press", info.press_min, limit)?);
        }
        if has("release") {
            put16(&mut data, i + 2, units("release", info.press_min, limit)?);
        }
        // Changing the dead zone must not leave a point inside it.
        for at in [i, i + 2] {
            if u16_at(&data, at) > limit {
                put16(&mut data, at, limit);
            }
        }
        let mut word = u16_at(&data, i + 4);
        if has("rapid") {
            word = if truthy(&changes["rapid"]) { word | 0x4000 } else { word & !0x4000 };
        }
        if has("rapid_press") {
            word = (word & 0xE000) | units("rapid_press", info.rapid_min, info.rapid_max)?;
        }
        put16(&mut data, i + 4, word);
        if has("rapid_release") {
            let word = u16_at(&data, i + 6);
            put16(
                &mut data,
                i + 6,
                (word & 0xE000) | units("rapid_release", info.rapid_min, info.rapid_max)?,
            );
        }
    }
    Ok(data)
}

pub fn default_travel(info: &Info, size: usize) -> Vec<u8> {
    let mut record = [0u8; 10];
    put16(&mut record, 0, info.default_press);
    put16(&mut record, 2, info.default_release);
    put16(
        &mut record,
        4,
        info.default_rapid_press | if info.default_rapid_on != 0 { 0x4000 } else { 0 },
    );
    put16(&mut record, 6, info.default_rapid_release);
    put16(&mut record, 8, info.default_deadzone);
    record.repeat(size / 10)
}

// ---------------------------------------------------------------- lights and options

/// (id, name, what it does, controls that have an effect)
pub const LIGHT_MODES: [(u8, &str, &str, &[&str]); 19] = [
    (0, "Onda", "Uma onda de cor atravessa o teclado.", &["speed", "direction", "color"]),
    (1, "Nuvem", "Cores se movem como nuvens.", &["speed", "direction", "color"]),
    (
        2,
        "Neon",
        "Todas as teclas passam pelas cores do arco-íris.",
        &["speed", "direction"],
    ),
    (3, "Vórtice", "As cores giram em torno do centro.", &["speed", "direction", "color"]),
    (4, "Flor", "Pontos coloridos se abrem pelo teclado.", &["speed"]),
    (5, "Voo", "Rastros de luz cruzam o teclado.", &["speed", "color"]),
    (6, "Travessia", "Faixas atravessam o teclado.", &["speed", "color"]),
    (7, "Chuva", "Gotas de luz caem de cima.", &["speed", "color"]),
    (8, "Espectro", "O teclado inteiro troca de cor aos poucos.", &["speed"]),
    (9, "Respiração", "Acende e apaga suavemente.", &["speed", "color"]),
    (10, "Fixa", "Uma cor parada, sem animação.", &["speed", "color"]),
    (11, "Ondulação", "Cada tecla apertada solta uma onda.", &["speed", "color"]),
    (12, "Laser", "Cada tecla apertada dispara um feixe.", &["speed", "color"]),
    (13, "Ponto", "Só a tecla apertada acende.", &["speed", "color"]),
    (14, "Difusão", "A luz se espalha do centro para fora.", &["direction"]),
    (15, "Varredura", "Uma linha de luz varre o teclado.", &["color"]),
    (
        16,
        "Degradê",
        "Degradê parado. A cor personalizada NÃO vale aqui: escolha um dos 4 degradês.",
        &["gradient"],
    ),
    (17, "Por tecla", "Você pinta cada tecla com a cor que quiser.", &["perkey"]),
    (18, "Desligada", "Apaga as luzes.", &[]),
];

pub fn decode_settings(data: &[u8], info: &Info) -> Value {
    json!({
        "mode": data[1],
        "brightness": data[2],
        "speed": (info.speed_max - data[3] as i64).max(0), // stored inverted
        "direction": data[4],
        "multicolor": data[5] != 0,
        "color": format!("#{:02x}{:02x}{:02x}", data[6], data[7], data[8]),
        "gradient": data[10],
        "winlock": data[12] != 0,
        "nkro": data[13] == 0,
    })
}

pub fn edit_settings(data: &[u8], info: &Info, changes: &Value) -> Result<Vec<u8>> {
    let mut data = data.to_vec();
    let get = |name: &str| changes.get(name);
    if let Some(v) = get("mode") {
        data[1] = in_range(whole(v, "modo")?, 0, 18, "modo")? as u8;
    }
    if let Some(v) = get("brightness") {
        data[2] = in_range(whole(v, "brilho")?, 0, info.light_max, "brilho")? as u8;
    }
    if let Some(v) = get("speed") {
        data[3] = (info.speed_max - in_range(whole(v, "velocidade")?, 0, info.speed_max, "velocidade")?) as u8;
    }
    if let Some(v) = get("direction") {
        data[4] = in_range(whole(v, "direção")?, 0, 1, "direção")? as u8;
    }
    if let Some(v) = get("multicolor") {
        data[5] = truthy(v) as u8;
    }
    if let Some(v) = get("color") {
        data[6..9].copy_from_slice(&parse_color(v.as_str().ok_or("cor inválida")?)?);
    }
    if let Some(v) = get("gradient") {
        data[10] = in_range(whole(v, "degradê")?, 0, 3, "degradê")? as u8;
    }
    if let Some(v) = get("winlock") {
        data[12] = truthy(v) as u8;
    }
    if let Some(v) = get("nkro") {
        data[13] = if truthy(v) { 0 } else { 1 };
    }
    Ok(data)
}

pub fn parse_color(text: &str) -> Result<[u8; 3]> {
    let bad = || "cor inválida".to_string();
    if text.len() != 7 || !text.starts_with('#') || !text.is_ascii() {
        return Err(bad());
    }
    let channel = |i: usize| u8::from_str_radix(&text[i..i + 2], 16).map_err(|_| bad());
    Ok([channel(1)?, channel(3)?, channel(5)?])
}

// ---------------------------------------------------------------- advanced keys
const SOCD_PRIORITIES: [&str; 4] = ["last", "neutral", "first", "second"];

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Slot {
    pub id: Option<String>,
    pub spans: Vec<[u8; 2]>,
}

/// A function that needs the keyboard's own memory (see the Teclas avançadas tab).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Item {
    Mt {
        key: usize,
        ms: i64,
        hold: Option<String>,
        tap: Option<String>,
    },
    Tgl {
        key: usize,
        ms: i64,
        id: Option<String>,
    },
    Socd {
        keys: [usize; 2],
        ids: [Option<String>; 2],
        #[serde(default = "last")]
        priority: String,
    },
    Rs {
        keys: [usize; 2],
        ids: [Option<String>; 2],
    },
    Dks {
        key: usize,
        shallow: f64,
        deep: f64,
        slots: Vec<Slot>,
    },
}

fn last() -> String {
    "last".into()
}

/// Key id -> (code type, code) as used inside advanced keys.
fn reference(id: &Option<String>) -> Result<(u8, u8)> {
    let id = id.as_deref().ok_or("falta escolher uma tecla")?;
    let entry = catalog().key(id)?;
    let [type_, b1, b2] = entry.raw;
    match (type_, b1, b2) {
        (KB, _, code) if code != 0 => Ok((1, code)),
        (KB, bit, _) if bit != 0 => Ok((2, bit)),
        (MOUSE, button, _) => Ok((3, button)),
        _ => Err(format!("{} não pode ser usada numa tecla avançada", entry.label)),
    }
}

fn unreference(code_type: u8, code: u8) -> Option<String> {
    let raw = match code_type {
        1 => [KB, 0, code],
        2 => [KB, code, 0],
        3 => [MOUSE, code, 0],
        _ => return None,
    };
    catalog().id_of(raw).map(String::from)
}

fn le(value: i64) -> [u8; 2] {
    [value as u8, (value >> 8) as u8]
}

fn record(item: &Item, info: &Info) -> Result<Vec<u8>> {
    let step = info.step_mm;
    match item {
        Item::Mt { ms, hold, tap, .. } => {
            let ms = in_range(*ms, 1, 1000, "tempo")?;
            let ((a, b), (c, d)) = (reference(hold)?, reference(tap)?);
            Ok([&[ADV_MT, 6][..], &le(ms), &[a, b, c, d]].concat())
        }
        Item::Tgl { ms, id, .. } => {
            let ms = in_range(*ms, 1, 1000, "tempo")?;
            let (a, b) = reference(id)?;
            Ok([&[ADV_TGL, 4][..], &le(ms), &[a, b]].concat())
        }
        Item::Socd { keys, ids, priority } => {
            let rank = SOCD_PRIORITIES
                .iter()
                .position(|p| p == priority)
                .ok_or("prioridade desconhecida")? as u8;
            let ((a, b), (c, d)) = (reference(&ids[0])?, reference(&ids[1])?);
            Ok(vec![ADV_SOCD, rank << 4 | 6, keys[0] as u8, a, b, keys[1] as u8, c, d])
        }
        Item::Rs { keys, ids } => {
            let ((a, b), (c, d)) = (reference(&ids[0])?, reference(&ids[1])?);
            Ok(vec![ADV_RS, 6, keys[0] as u8, a, b, keys[1] as u8, c, d])
        }
        Item::Dks { shallow, deep, slots, .. } => {
            let shallow = in_range((shallow / step).round_ties_even() as i64, 1, info.travel_max, "primeiro ponto")?;
            let deep = in_range((deep / step).round_ties_even() as i64, 1, info.travel_max, "fundo")?;
            if deep <= shallow {
                return Err("o ponto do fundo precisa ser maior que o primeiro ponto".into());
            }
            // Phases: 0 passes shallow going down, 1 passes deep going down,
            // 2 passes deep coming up, 3 passes shallow coming up. Bit 15 marks "going down".
            let point = [shallow | 0x8000, deep | 0x8000, deep, shallow];
            if slots.len() > 4 {
                return Err("no máximo 4 ações".into());
            }
            let (mut counts, mut body) = ([0u8; 4], Vec::new());
            for (row, slot) in slots.iter().enumerate() {
                for &[start, end] in &slot.spans {
                    if start > end || end > 3 {
                        return Err("trecho inválido".into());
                    }
                    let (a, b) = reference(&slot.id)?;
                    body.extend([a, b]);
                    body.extend(le(point[start as usize]));
                    body.extend(le(point[end as usize]));
                    counts[row] += 1;
                }
            }
            if body.is_empty() {
                return Err("escolha pelo menos uma tecla e um momento".into());
            }
            let mut out = vec![ADV_DKS, 0, counts[0] | counts[1] << 4, counts[2] | counts[3] << 4];
            out.extend(body);
            out.extend(le(shallow));
            out.extend(le(deep));
            out[1] = (out.len() - 2) as u8;
            Ok(out)
        }
    }
}

/// Physical keys (matrix indexes) taken by an advanced key.
pub fn item_keys(item: &Item) -> Vec<usize> {
    match item {
        Item::Socd { keys, .. } | Item::Rs { keys, .. } => keys.to_vec(),
        Item::Mt { key, .. } | Item::Tgl { key, .. } | Item::Dks { key, .. } => vec![*key],
    }
}

/// Builds the advanced storage area and the keymap that points into it.
pub fn encode_advanced(items: &[Item], keymap: &[u8], default_keymap: &[u8], info: &Info) -> Result<(Vec<u8>, Vec<u8>)> {
    let mut keymap = keymap.to_vec();
    for i in (0..keymap.len()).step_by(3) {
        // release keys that were advanced before
        if advanced_name(keymap[i]).is_some() {
            keymap[i..i + 3].copy_from_slice(&default_keymap[i..i + 3]);
        }
    }
    let (mut storage, mut used) = (Vec::new(), Vec::new());
    for item in items {
        let keys = item_keys(item);
        for &index in &keys {
            in_range(index as i64, 0, (keymap.len() / 3) as i64 - 1, "tecla")?;
            if used.contains(&index) {
                return Err("a mesma tecla está em duas funções avançadas".into());
            }
            used.push(index);
        }
        let bytes = record(item, info)?;
        let offset = storage.len() as i64;
        for index in keys {
            keymap[index * 3..index * 3 + 3].copy_from_slice(&[bytes[0], offset as u8, (offset >> 8) as u8]);
        }
        storage.extend(bytes);
    }
    if storage.len() > info.advanced_bytes {
        return Err("não cabe mais teclas avançadas na memória do teclado".into());
    }
    storage.resize(info.advanced_bytes, 0);
    Ok((storage, keymap))
}

pub fn decode_advanced(storage: &[u8], keymap: &[u8], info: &Info) -> Vec<Item> {
    let (mut items, mut seen) = (Vec::new(), Vec::new());
    let step = info.step_mm;
    for index in 0..keymap.len() / 3 {
        let (type_, offset) = (
            keymap[index * 3],
            keymap[index * 3 + 1] as usize | (keymap[index * 3 + 2] as usize) << 8,
        );
        let Some(kind) = advanced_name(type_) else { continue };
        if seen.contains(&offset) || offset + 8 > storage.len() + 2 || offset >= storage.len() || storage[offset] != type_ {
            continue;
        }
        seen.push(offset);
        let r = &storage[offset..];
        let b = |i: usize| r.get(i).copied().unwrap_or(0);
        let ms = b(2) as i64 | (b(3) as i64) << 8;
        let item = match kind {
            "mt" => Item::Mt {
                key: index,
                ms,
                hold: unreference(b(4), b(5)),
                tap: unreference(b(6), b(7)),
            },
            "tgl" => Item::Tgl {
                key: index,
                ms,
                id: unreference(b(4), b(5)),
            },
            "socd" | "rs" => {
                let keys = [b(2) as usize, b(5) as usize];
                let ids = [unreference(b(3), b(4)), unreference(b(6), b(7))];
                if kind == "rs" {
                    Item::Rs { keys, ids }
                } else {
                    Item::Socd {
                        keys,
                        ids,
                        priority: SOCD_PRIORITIES[(b(1) >> 4).min(3) as usize].into(),
                    }
                }
            }
            _ => {
                let record = &r[..(2 + b(1) as usize).min(r.len())];
                if record.len() < 8 {
                    continue;
                }
                let n = record.len();
                let counts = [record[2] & 15, record[2] >> 4, record[3] & 15, record[3] >> 4];
                let shallow = record[n - 4] as i64 | (record[n - 3] as i64) << 8;
                let deep = record[n - 2] as i64 | (record[n - 1] as i64) << 8;
                let point = [shallow | 0x8000, deep | 0x8000, deep, shallow];
                let (mut slots, mut at) = (Vec::new(), 4);
                for count in counts {
                    let (mut spans, mut id) = (Vec::new(), None);
                    for _ in 0..count {
                        let Some(e) = record.get(at..at + 6) else { break };
                        id = unreference(e[0], e[1]);
                        let (start, end) = (e[2] as i64 | (e[3] as i64) << 8, e[4] as i64 | (e[5] as i64) << 8);
                        if let (Some(a), Some(z)) = (point.iter().position(|p| *p == start), point.iter().position(|p| *p == end)) {
                            spans.push([a as u8, z as u8]);
                        }
                        at += 6;
                    }
                    if count != 0 {
                        slots.push(Slot { id, spans });
                    }
                }
                Item::Dks {
                    key: index,
                    shallow: round3(shallow as f64 * step),
                    deep: round3(deep as f64 * step),
                    slots,
                }
            }
        };
        items.push(item);
    }
    items
}

// ---------------------------------------------------------------- macros
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct MacroEvent {
    pub id: String,
    pub down: bool,
    pub delay: i64,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Macro {
    pub events: Vec<MacroEvent>,
}

/// `delay` is how long to wait after the event, in ms.
pub fn encode_macros(macros: &[Macro], size: usize) -> Result<Vec<u8>> {
    let mut area = vec![0u8; size];
    area[0] = 0xAA;
    area[1] = 0x55;
    area[2..4].copy_from_slice(&le(size as i64));
    area[4..6].copy_from_slice(&le(macros.len() as i64));
    let mut at = 8 + macros.len() * 2;
    if at > size {
        return Err("macros demais".into());
    }
    for (number, m) in macros.iter().enumerate() {
        if m.events.is_empty() {
            continue;
        }
        if at + 4 + m.events.len() * 4 > size {
            return Err("as macros não cabem na memória do teclado".into());
        }
        area[8 + number * 2..10 + number * 2].copy_from_slice(&le(at as i64));
        area[at..at + 2].copy_from_slice(&le(m.events.len() as i64));
        at += 4;
        for event in &m.events {
            let (code_type, code) = reference(&Some(event.id.clone()))?;
            if code_type == 3 {
                return Err("macros só gravam teclas do teclado".into());
            }
            let delay = in_range(event.delay, 1, 65535, "atraso")?;
            let [low, high] = le(delay);
            area[at..at + 4].copy_from_slice(&[low, high, code, if event.down { 0x80 } else { 0 } | code_type]);
            at += 4;
        }
    }
    Ok(area)
}

pub fn decode_macros(area: &[u8]) -> Vec<Macro> {
    if area.len() < 8 || area[0] != 0xAA || area[1] != 0x55 {
        return Vec::new();
    }
    let mut macros = Vec::new();
    for number in 0..(area[4] as usize | (area[5] as usize) << 8) {
        let slot = 8 + number * 2;
        if slot + 2 > area.len() {
            break;
        }
        let mut at = area[slot] as usize | (area[slot + 1] as usize) << 8;
        let mut events = Vec::new();
        if at > 0 && at + 4 < area.len() {
            let count = area[at] as usize | (area[at + 1] as usize) << 8;
            at += 4;
            for _ in 0..count {
                if at + 4 > area.len() {
                    break;
                }
                let (low, high, code, flags) = (area[at], area[at + 1], area[at + 2], area[at + 3]);
                if let Some(id) = unreference(flags & 0x7F, code) {
                    events.push(MacroEvent {
                        id,
                        down: flags & 0x80 != 0,
                        delay: low as i64 | (high as i64) << 8,
                    });
                }
                at += 4;
            }
        }
        macros.push(Macro { events });
    }
    macros
}

// ---------------------------------------------------------------- live travel

/// Input report 7: `[key index, flags|6 bits]`. A value arrives in two halves.
#[derive(Default)]
pub struct TravelDecoder {
    pending: Option<(u8, i64)>,
    pub values: std::collections::BTreeMap<u8, i64>,
    pub calibrated: std::collections::BTreeSet<u8>,
}

impl TravelDecoder {
    pub fn feed(&mut self, payload: &[u8]) {
        let chunks: Vec<&[u8]> = if payload.len() > 2 {
            payload.split(|&b| b == 7).collect()
        } else {
            vec![payload]
        };
        for chunk in chunks {
            if chunk.len() < 2 {
                continue;
            }
            let (key, value) = (chunk[0], chunk[1]);
            if value == 36 {
                self.calibrated.insert(key);
            }
            let (bits, mask) = if value & 0x80 != 0 {
                (7, 0x7F)
            } else if value & 0x40 != 0 {
                (6, 0x3F)
            } else {
                continue;
            };
            match self.pending.take() {
                Some((pending_key, low)) if pending_key == key => {
                    self.values.insert(key, ((value & mask) as i64) << bits | low);
                }
                _ => self.pending = Some((key, (value & mask) as i64)),
            }
        }
    }

    pub fn clear(&mut self) {
        self.values.clear();
        self.calibrated.clear();
    }
}
