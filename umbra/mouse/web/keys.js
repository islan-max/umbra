// Names for button functions and keyboard keys (USB HID usage codes).

export const ACTION_NAMES = {
  left: "Clique esquerdo", right: "Clique direito", middle: "Clique do meio", back: "Voltar", forward: "Avançar",
  double: "Clique duplo", fire: "Tiro rápido", scroll_up: "Rolar para cima", scroll_down: "Rolar para baixo",
  tilt_left: "Rolar à esquerda", tilt_right: "Rolar à direita", off: "Desativado",
  dpi_cycle: "Alternar DPI", dpi_up: "DPI +", dpi_down: "DPI −", easy_aim: "Mira precisa",
  copy: "Copiar", paste: "Colar", cut: "Recortar", undo: "Desfazer", redo: "Refazer", select_all: "Selecionar tudo",
  save: "Salvar", open: "Abrir", new: "Novo", print: "Imprimir", find: "Procurar", zoom_in: "Aproximar", zoom_out: "Afastar",
  alt_tab: "Trocar janela", desktop: "Mostrar área de trabalho", close_window: "Fechar janela", run: "Executar",
  lock: "Bloquear o PC", screenshot: "Capturar tela",
  play_pause: "Tocar / pausar", prev_track: "Faixa anterior", next_track: "Próxima faixa", media_stop: "Parar",
  volume_up: "Volume +", volume_down: "Volume −", mute: "Mudo", media_player: "Abrir player",
  my_computer: "Meu computador", calculator: "Calculadora", email: "E-mail",
  browser_back: "Página anterior", browser_forward: "Próxima página", browser_home: "Página inicial",
  browser_refresh: "Recarregar", browser_stop: "Parar página", browser_search: "Pesquisar", browser_favorites: "Favoritos",
};

export const CATEGORIES = {
  Mouse: ["left", "right", "middle", "back", "forward", "double", "fire", "scroll_up", "scroll_down", "tilt_left", "tilt_right", "off"],
  DPI: ["dpi_cycle", "dpi_up", "dpi_down", "easy_aim"],
  Atalhos: ["copy", "paste", "cut", "undo", "redo", "select_all", "save", "open", "new", "print", "find", "zoom_in", "zoom_out",
    "alt_tab", "desktop", "close_window", "run", "lock", "screenshot"],
  "Mídia": ["play_pause", "media_stop", "prev_track", "next_track", "volume_up", "volume_down", "mute", "media_player"],
  Sistema: ["my_computer", "calculator", "email", "browser_back", "browser_forward", "browser_home", "browser_refresh",
    "browser_stop", "browser_search", "browser_favorites"],
};

// [KeyboardEvent.code, HID usage, label]
export const KEYS = [];
const add = (code, usage, label) => KEYS.push([code, usage, label]);
[..."ABCDEFGHIJKLMNOPQRSTUVWXYZ"].forEach((c, i) => add("Key" + c, 0x04 + i, c));
[..."1234567890"].forEach((c, i) => add("Digit" + c, 0x1E + i, c));
[["Enter", "Enter"], ["Escape", "Esc"], ["Backspace", "Backspace"], ["Tab", "Tab"], ["Space", "Espaço"],
  ["Minus", "-"], ["Equal", "="], ["BracketLeft", "´ ["], ["BracketRight", "[ ]"]]
  .forEach(([code, label], i) => add(code, 0x28 + i, label));
add("Backslash", 0x31, "] \\");
[["Semicolon", "Ç ;"], ["Quote", "~ '"], ["Backquote", "' `"], ["Comma", ","], ["Period", "."], ["Slash", "; /"], ["CapsLock", "Caps Lock"]]
  .forEach(([code, label], i) => add(code, 0x33 + i, label));
for (let i = 1; i <= 12; i++) add("F" + i, 0x39 + i, "F" + i);
[["PrintScreen", "Print Screen"], ["ScrollLock", "Scroll Lock"], ["Pause", "Pause"], ["Insert", "Insert"], ["Home", "Home"],
  ["PageUp", "Page Up"], ["Delete", "Delete"], ["End", "End"], ["PageDown", "Page Down"], ["ArrowRight", "Seta →"],
  ["ArrowLeft", "Seta ←"], ["ArrowDown", "Seta ↓"], ["ArrowUp", "Seta ↑"], ["NumLock", "Num Lock"], ["NumpadDivide", "Num /"],
  ["NumpadMultiply", "Num *"], ["NumpadSubtract", "Num -"], ["NumpadAdd", "Num +"], ["NumpadEnter", "Num Enter"]]
  .forEach(([code, label], i) => add(code, 0x46 + i, label));
[..."1234567890"].forEach((c, i) => add("Numpad" + c, 0x59 + i, "Num " + c));
add("NumpadDecimal", 0x63, "Num ,");
add("IntlBackslash", 0x64, "\\ |");
add("ContextMenu", 0x65, "Menu");
for (let i = 13; i <= 24; i++) add("F" + i, 0x68 + i - 13, "F" + i);
add("IntlRo", 0x87, "/ ?");
[["ControlLeft", "Ctrl"], ["ShiftLeft", "Shift"], ["AltLeft", "Alt"], ["MetaLeft", "Win"],
  ["ControlRight", "Ctrl direito"], ["ShiftRight", "Shift direito"], ["AltRight", "Alt Gr"], ["MetaRight", "Win direito"]]
  .forEach(([code, label], i) => add(code, 0xE0 + i, label));

// Indexed by MouseEvent.button: [macro code, label]
export const MOUSE_KEYS = [[0xF1, "Clique esquerdo"], [0xF3, "Clique do meio"], [0xF2, "Clique direito"], [0xF4, "Botão voltar"], [0xF5, "Botão avançar"]];

export function keyName(usage) {
  return KEYS.find(k => k[1] === usage)?.[2] ?? MOUSE_KEYS.find(k => k[0] === usage)?.[1] ?? "Tecla " + usage;
}

export function comboName(mods, usage) {
  const parts = ["Ctrl", "Shift", "Alt", "Win"].filter((_, i) => mods & (1 << i));
  if (usage) parts.push(keyName(usage));
  return parts.join(" + ");
}
