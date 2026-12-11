"""Translate the keyboard's raw bytes to plain dictionaries and back.

Every function here is pure: no device access.
"""

# ---------------------------------------------------------------- key catalog
KB, MEDIA, SYSTEM, MOUSE = 0x10, 0x20, 0x30, 0x40
MACRO_MODE, MACRO_COUNT, FUNCTION, COMBO = 0x50, 0x51, 0x60, 0x70
ADV_DKS, ADV_MT, ADV_TGL, ADV_SOCD, ADV_RS = 0x80, 0x81, 0x82, 0x83, 0x84
ADVANCED_TYPES = {ADV_DKS: "dks", ADV_MT: "mt", ADV_TGL: "tgl", ADV_SOCD: "socd", ADV_RS: "rs"}

CATALOG = {}  # id -> (label, group, (type, b1, b2))


def _add(group, kind, entries):
    for key_id, label, b1, b2 in entries:
        CATALOG[key_id] = (label, group, (kind, b1, b2))


def _plain(group, entries):
    _add(group, KB, [(key_id, label, 0, code) for key_id, label, code in entries])


_plain("Letras", [("Key" + c, c, 0x04 + i) for i, c in enumerate("ABCDEFGHIJKLMNOPQRSTUVWXYZ")])
_plain("Números", [("Digit%s" % c, c, 0x1E + i) for i, c in enumerate("1234567890")])
_plain("Símbolos", [
    ("Backquote", "' \"", 0x35), ("Minus", "- _", 0x2D), ("Equal", "= +", 0x2E),
    ("BracketLeft", "´ `", 0x2F), ("BracketRight", "[ {", 0x30), ("Backslash", "\\ | (US)", 0x31),
    ("K42", "] }", 0x32), ("Semicolon", "Ç", 0x33), ("Quote", "~ ^", 0x34),
    ("K45", "\\ |", 0x64), ("Comma", ", <", 0x36), ("Period", ". >", 0x37),
    ("Slash", "; :", 0x38), ("K56", "/ ?", 0x87),
])
_plain("Edição", [
    ("Escape", "Esc", 0x29), ("Tab", "Tab", 0x2B), ("CapsLock", "Caps Lock", 0x39),
    ("Enter", "Enter", 0x28), ("Backspace", "Backspace", 0x2A), ("Space", "Espaço", 0x2C),
    ("Insert", "Insert", 0x49), ("Delete", "Delete", 0x4C), ("App", "Menu", 0x65),
])
_plain("Navegação", [
    ("ArrowUp", "↑", 0x52), ("ArrowDown", "↓", 0x51), ("ArrowLeft", "←", 0x50), ("ArrowRight", "→", 0x4F),
    ("Home", "Home", 0x4A), ("End", "End", 0x4D), ("PageUp", "PgUp", 0x4B), ("PageDown", "PgDn", 0x4E),
    ("PrintScreen", "Print Screen", 0x46), ("ScrollLock", "Scroll Lock", 0x47), ("Pause", "Pause", 0x48),
])
_plain("Funções F", [("F%d" % i, "F%d" % i, 0x39 + i) for i in range(1, 13)])
_add("Modificadores", KB, [
    ("ControlLeft", "Ctrl esq.", 0x01, 0), ("ShiftLeft", "Shift esq.", 0x02, 0),
    ("AltLeft", "Alt", 0x04, 0), ("MetaLeft", "Windows", 0x08, 0),
    ("ControlRight", "Ctrl dir.", 0x10, 0), ("ShiftRight", "Shift dir.", 0x20, 0),
    ("AltRight", "Alt Gr", 0x40, 0), ("MetaRight", "Windows dir.", 0x80, 0),
])
_plain("Teclado numérico", [("Numpad%d" % i, "Num %d" % i, 0x62 if i == 0 else 0x58 + i) for i in range(10)])
_plain("Teclado numérico", [
    ("NumLock", "Num Lock", 0x53), ("NumpadDivide", "Num /", 0x54), ("NumpadMultiply", "Num *", 0x55),
    ("NumpadSubtract", "Num -", 0x56), ("NumpadAdd", "Num +", 0x57), ("NumpadEnter", "Num Enter", 0x58),
    ("NumpadDecimal", "Num ,", 0x63),
])
_add("Multimídia", MEDIA, [
    ("PLAY", "Tocar / pausar", 0xCD, 0), ("STOP", "Parar", 0xB7, 0), ("PREV", "Faixa anterior", 0xB6, 0),
    ("NEXT", "Próxima faixa", 0xB5, 0), ("VOL_DEC", "Volume −", 0xEA, 0), ("VOL_ADD", "Volume +", 0xE9, 0),
    ("Mute", "Mudo", 0xE2, 0), ("MEDIA", "Abrir player", 0x83, 0x01),
])
_add("Atalhos do Windows", MEDIA, [
    ("Calc", "Calculadora", 0x92, 0x01), ("MAIL", "E-mail", 0x8A, 0x01), ("WEB_COMPUTER", "Meu computador", 0x94, 0x01),
    ("WEB", "Navegador", 0x23, 0x02), ("SEARCH", "Pesquisar", 0x21, 0x02), ("WEB_BACK", "Voltar página", 0x24, 0x02),
    ("WEB_FORWARD", "Avançar página", 0x25, 0x02), ("WEB_REFRESH", "Atualizar página", 0x27, 0x02),
    ("WEB_STOP", "Parar página", 0x26, 0x02), ("WEB_FAVORITE", "Favoritos", 0x2A, 0x02),
])
_add("Energia", SYSTEM, [("POWER", "Desligar PC", 1, 0), ("SLEEP", "Suspender", 2, 0), ("WAKE", "Acordar", 4, 0)])
_add("Mouse", MOUSE, [
    ("MS_LEFT", "Clique esquerdo", 0x01, 0), ("MS_RIGHT", "Clique direito", 0x02, 0),
    ("MS_MIDDLE", "Clique do meio", 0x04, 0), ("MS_BACK_KEY", "Botão voltar", 0x08, 0),
    ("MS_FORWORD_KEY", "Botão avançar", 0x10, 0),
])
_add("Especial", FUNCTION, [("WakeUp", "Fn", 1, 0)])
_add("Especial", KB, [("Disabled", "Desativada", 0, 0)])

BY_BYTES = {}
for _key_id, (_label, _group, _bytes) in CATALOG.items():
    BY_BYTES.setdefault(_bytes, _key_id)

MODIFIER_BITS = {key_id: v[2][1] for key_id, v in CATALOG.items() if v[1] == "Modificadores"}


def key_bytes(action):
    """Action dictionary -> the 3 bytes stored in the keymap."""
    kind = action["kind"]
    if kind == "key":
        return bytes(CATALOG[action["id"]][2])
    if kind == "combo":
        mods = 0
        for name in action["mods"]:
            mods |= MODIFIER_BITS[name]
        _, _, (type_, _, code) = CATALOG[action["id"]]
        if not mods or type_ != KB or not code:
            raise ValueError("um atalho precisa de Ctrl/Shift/Alt/Win e de uma tecla comum")
        return bytes((COMBO, mods, code))
    if kind == "macro":
        index = _in_range(action["index"], 0, 63, "macro")
        mode = action.get("mode", "once")
        if mode == "count":
            return bytes((MACRO_COUNT, index, _in_range(action.get("count", 1), 1, 255, "repetições")))
        return bytes((MACRO_MODE, index, {"once": 0, "hold": 1, "toggle": 2}[mode]))
    raise ValueError("tipo de ação desconhecido")


def key_action(raw):
    """The 3 stored bytes -> action dictionary."""
    type_, b1, b2 = raw
    if (type_, b1, b2) in BY_BYTES:
        return {"kind": "key", "id": BY_BYTES[(type_, b1, b2)]}
    if type_ == 0 and not b1 and not b2:
        return {"kind": "empty"}
    if type_ == COMBO:
        key_id = BY_BYTES.get((KB, 0, b2))
        mods = [name for name, bit in MODIFIER_BITS.items() if b1 & bit]
        if key_id and mods:
            return {"kind": "combo", "mods": mods, "id": key_id}
    if type_ == MACRO_MODE and b2 <= 2:
        return {"kind": "macro", "index": b1, "mode": ("once", "hold", "toggle")[b2]}
    if type_ == MACRO_COUNT:
        return {"kind": "macro", "index": b1, "mode": "count", "count": b2}
    if type_ in ADVANCED_TYPES:
        return {"kind": "advanced", "type": ADVANCED_TYPES[type_]}
    return {"kind": "unknown", "raw": bytes(raw).hex()}


def _in_range(value, low, high, name):
    value = int(value)
    if not low <= value <= high:
        raise ValueError("%s fora do limite (%d a %d)" % (name, low, high))
    return value


# ---------------------------------------------------------------- actuation
def _u16(data, i):
    return data[i] | (data[i + 1] << 8)


def _put16(data, i, value):
    data[i] = value & 0xFF
    data[i + 1] = value >> 8


def decode_travel(data, info):
    step = info["step_mm"]
    out = []
    for i in range(0, len(data) // 10 * 10, 10):
        rapid = _u16(data, i + 4)
        out.append({
            "press": round(_u16(data, i) * step, 3),
            "release": round(_u16(data, i + 2) * step, 3),
            "rapid": bool(rapid & 0x4000),
            "rapid_press": round((rapid & 0x1FFF) * step, 3),
            "rapid_release": round((_u16(data, i + 6) & 0x1FFF) * step, 3),
            "deadzone": round((_u16(data, i + 8) & 0x0FFF) * step, 3),
        })
    return out


def edit_travel(data, info, indexes, changes):
    """Return a copy of the travel area with `changes` (in mm) applied to the keys."""
    data = bytearray(data)
    step = info["step_mm"]

    def units(name, low, high):
        return min(high, max(low, round(float(changes[name]) / step)))

    for index in indexes:
        i = _in_range(index, 0, len(data) // 10 - 1, "tecla") * 10
        if "deadzone" in changes:
            word = _u16(data, i + 8)
            _put16(data, i + 8, (word & 0xF000) | units("deadzone", 0, info["deadzone_max"]))
        limit = min(info["press_max"], info["travel_max"] - (_u16(data, i + 8) & 0x0FFF))
        if "press" in changes:
            _put16(data, i, units("press", info["press_min"], limit))
        if "release" in changes:
            _put16(data, i + 2, units("release", info["press_min"], limit))
        # Changing the dead zone must not leave a point inside it.
        for at in (i, i + 2):
            if _u16(data, at) > limit:
                _put16(data, at, limit)
        word = _u16(data, i + 4)
        if "rapid" in changes:
            word = word | 0x4000 if changes["rapid"] else word & ~0x4000
        if "rapid_press" in changes:
            word = (word & 0xE000) | units("rapid_press", info["rapid_min"], info["rapid_max"])
        _put16(data, i + 4, word)
        if "rapid_release" in changes:
            word = _u16(data, i + 6)
            _put16(data, i + 6, (word & 0xE000) | units("rapid_release", info["rapid_min"], info["rapid_max"]))
    return bytes(data)


def default_travel(info, size):
    record = bytearray(10)
    _put16(record, 0, info["default_press"])
    _put16(record, 2, info["default_release"])
    _put16(record, 4, info["default_rapid_press"] | (0x4000 if info["default_rapid_on"] else 0))
    _put16(record, 6, info["default_rapid_release"])
    _put16(record, 8, info["default_deadzone"])
    return bytes(record) * (size // 10)


# ---------------------------------------------------------------- lights and options
# id: (name, what it does, controls that have an effect)
LIGHT_MODES = [
    (0, "Onda", "Uma onda de cor atravessa o teclado.", ("speed", "direction", "color")),
    (1, "Nuvem", "Cores se movem como nuvens.", ("speed", "direction", "color")),
    (2, "Neon", "Todas as teclas passam pelas cores do arco-íris.", ("speed", "direction")),
    (3, "Vórtice", "As cores giram em torno do centro.", ("speed", "direction", "color")),
    (4, "Flor", "Pontos coloridos se abrem pelo teclado.", ("speed",)),
    (5, "Voo", "Rastros de luz cruzam o teclado.", ("speed", "color")),
    (6, "Travessia", "Faixas atravessam o teclado.", ("speed", "color")),
    (7, "Chuva", "Gotas de luz caem de cima.", ("speed", "color")),
    (8, "Espectro", "O teclado inteiro troca de cor aos poucos.", ("speed",)),
    (9, "Respiração", "Acende e apaga suavemente.", ("speed", "color")),
    (10, "Fixa", "Uma cor parada, sem animação.", ("speed", "color")),
    (11, "Ondulação", "Cada tecla apertada solta uma onda.", ("speed", "color")),
    (12, "Laser", "Cada tecla apertada dispara um feixe.", ("speed", "color")),
    (13, "Ponto", "Só a tecla apertada acende.", ("speed", "color")),
    (14, "Difusão", "A luz se espalha do centro para fora.", ("direction",)),
    (15, "Varredura", "Uma linha de luz varre o teclado.", ("color",)),
    (16, "Degradê", "Degradê parado. A cor personalizada NÃO vale aqui: escolha um dos 4 degradês.", ("gradient",)),
    (17, "Por tecla", "Você pinta cada tecla com a cor que quiser.", ("perkey",)),
    (18, "Desligada", "Apaga as luzes.", ()),
]


def decode_settings(data, info):
    return {
        "mode": data[1],
        "brightness": data[2],
        "speed": max(0, info["speed_max"] - data[3]),  # stored inverted
        "direction": data[4],
        "multicolor": bool(data[5]),
        "color": "#%02x%02x%02x" % tuple(data[6:9]),
        "gradient": data[10],
        "winlock": bool(data[12]),
        "nkro": data[13] == 0,
    }


def edit_settings(data, info, changes):
    data = bytearray(data)
    if "mode" in changes:
        data[1] = _in_range(changes["mode"], 0, 18, "modo")
    if "brightness" in changes:
        data[2] = _in_range(changes["brightness"], 0, info["light_max"], "brilho")
    if "speed" in changes:
        data[3] = info["speed_max"] - _in_range(changes["speed"], 0, info["speed_max"], "velocidade")
    if "direction" in changes:
        data[4] = _in_range(changes["direction"], 0, 1, "direção")
    if "multicolor" in changes:
        data[5] = 1 if changes["multicolor"] else 0
    if "color" in changes:
        data[6:9] = parse_color(changes["color"])
    if "gradient" in changes:
        data[10] = _in_range(changes["gradient"], 0, 3, "degradê")
    if "winlock" in changes:
        data[12] = 1 if changes["winlock"] else 0
    if "nkro" in changes:
        data[13] = 0 if changes["nkro"] else 1
    return bytes(data)


def parse_color(text):
    if len(text) != 7 or text[0] != "#":
        raise ValueError("cor inválida")
    return bytes.fromhex(text[1:])


# ---------------------------------------------------------------- advanced keys
SOCD_PRIORITIES = ("last", "neutral", "first", "second")


def _ref(key_id):
    """Key id -> (code type, code) as used inside advanced keys."""
    _, _, (type_, b1, b2) = CATALOG[key_id]
    if type_ == KB and b2:
        return 1, b2
    if type_ == KB and b1:
        return 2, b1
    if type_ == MOUSE:
        return 3, b1
    raise ValueError("%s não pode ser usada numa tecla avançada" % CATALOG[key_id][0])


def _unref(code_type, code):
    raw = {1: (KB, 0, code), 2: (KB, code, 0), 3: (MOUSE, code, 0)}.get(code_type)
    return BY_BYTES.get(raw)


def _le(value):
    return [value & 0xFF, value >> 8]


def _record(item, info):
    kind = item["type"]
    step = info["step_mm"]
    if kind == "mt":
        ms = _in_range(item["ms"], 1, 1000, "tempo")
        return [ADV_MT, 6, *_le(ms), *_ref(item["hold"]), *_ref(item["tap"])]
    if kind == "tgl":
        ms = _in_range(item["ms"], 1, 1000, "tempo")
        return [ADV_TGL, 4, *_le(ms), *_ref(item["id"])]
    if kind in ("socd", "rs"):
        first, second = item["keys"]
        a, b = [first, *_ref(item["ids"][0])], [second, *_ref(item["ids"][1])]
        if kind == "rs":
            return [ADV_RS, 6, *a, *b]
        priority = SOCD_PRIORITIES.index(item.get("priority", "last"))
        return [ADV_SOCD, (priority << 4) | 6, *a, *b]
    if kind == "dks":
        shallow = _in_range(round(float(item["shallow"]) / step), 1, info["travel_max"], "primeiro ponto")
        deep = _in_range(round(float(item["deep"]) / step), 1, info["travel_max"], "fundo")
        if deep <= shallow:
            raise ValueError("o ponto do fundo precisa ser maior que o primeiro ponto")
        # Phases: 0 passes shallow going down, 1 passes deep going down,
        # 2 passes deep coming up, 3 passes shallow coming up. Bit 15 marks "going down".
        point = (shallow | 0x8000, deep | 0x8000, deep, shallow)
        counts, body = [0, 0, 0, 0], []
        slots = item["slots"]
        if len(slots) > 4:
            raise ValueError("no máximo 4 ações")
        for row, slot in enumerate(slots):
            for start, end in slot["spans"]:
                if not 0 <= start <= end <= 3:
                    raise ValueError("trecho inválido")
                body += [*_ref(slot["id"]), *_le(point[start]), *_le(point[end])]
                counts[row] += 1
        if not body:
            raise ValueError("escolha pelo menos uma tecla e um momento")
        record = [ADV_DKS, 0, counts[0] | counts[1] << 4, counts[2] | counts[3] << 4,
                  *body, *_le(shallow), *_le(deep)]
        record[1] = len(record) - 2
        return record
    raise ValueError("tipo de tecla avançada desconhecido")


def item_keys(item):
    """Physical keys (matrix indexes) taken by an advanced key."""
    return list(item["keys"]) if item["type"] in ("socd", "rs") else [item["key"]]


def encode_advanced(items, keymap, default_keymap, info):
    """Build the advanced storage area and the keymap that points into it."""
    keymap = bytearray(keymap)
    for i in range(0, len(keymap), 3):  # release keys that were advanced before
        if keymap[i] in ADVANCED_TYPES:
            keymap[i : i + 3] = default_keymap[i : i + 3]
    storage, used = [], set()
    for item in items:
        keys = item_keys(item)
        for index in keys:
            _in_range(index, 0, len(keymap) // 3 - 1, "tecla")
            if index in used:
                raise ValueError("a mesma tecla está em duas funções avançadas")
            used.add(index)
        record = _record(item, info)
        offset = len(storage)
        for index in keys:
            keymap[index * 3 : index * 3 + 3] = bytes((record[0], offset & 0xFF, offset >> 8))
        storage += record
    if len(storage) > info["advanced_bytes"]:
        raise ValueError("não cabe mais teclas avançadas na memória do teclado")
    return bytes(storage).ljust(info["advanced_bytes"], b"\0"), bytes(keymap)


def decode_advanced(storage, keymap, info):
    items, seen = [], set()
    step = info["step_mm"]
    for index in range(len(keymap) // 3):
        type_, low, high = keymap[index * 3 : index * 3 + 3]
        offset = low | high << 8
        if type_ not in ADVANCED_TYPES or offset in seen or offset + 8 > len(storage) + 2:
            continue
        r = storage[offset:]
        if not r or r[0] != type_:
            continue
        seen.add(offset)
        kind = ADVANCED_TYPES[type_]
        if kind == "mt":
            items.append({"type": kind, "key": index, "ms": r[2] | r[3] << 8,
                          "hold": _unref(r[4], r[5]), "tap": _unref(r[6], r[7])})
        elif kind == "tgl":
            items.append({"type": kind, "key": index, "ms": r[2] | r[3] << 8, "id": _unref(r[4], r[5])})
        elif kind in ("socd", "rs"):
            item = {"type": kind, "keys": [r[2], r[5]], "ids": [_unref(r[3], r[4]), _unref(r[6], r[7])]}
            if kind == "socd":
                item["priority"] = SOCD_PRIORITIES[min(r[1] >> 4, 3)]
            items.append(item)
        else:
            record = r[: 2 + r[1]]
            counts = (record[2] & 15, record[2] >> 4, record[3] & 15, record[3] >> 4)
            shallow = record[-4] | record[-3] << 8
            deep = record[-2] | record[-1] << 8
            point = (shallow | 0x8000, deep | 0x8000, deep, shallow)
            slots, at = [], 4
            for count in counts:
                spans, key_id = [], None
                for _ in range(count):
                    e = record[at : at + 6]
                    key_id = _unref(e[0], e[1])
                    start, end = e[2] | e[3] << 8, e[4] | e[5] << 8
                    if start in point and end in point:
                        spans.append([point.index(start), point.index(end)])
                    at += 6
                if count:
                    slots.append({"id": key_id, "spans": spans})
            items.append({"type": kind, "key": index, "shallow": round(shallow * step, 3),
                          "deep": round(deep * step, 3), "slots": slots})
    return items


# ---------------------------------------------------------------- macros
def encode_macros(macros, size):
    """macros: [{"events": [{"id", "down", "delay"}]}]. delay = ms to wait after the event."""
    area = bytearray(size)
    area[0], area[1] = 0xAA, 0x55
    area[2:4] = bytes(_le(size))
    area[4:6] = bytes(_le(len(macros)))
    at = 8 + len(macros) * 2
    if at > size:
        raise ValueError("macros demais")
    for number, macro in enumerate(macros):
        events = macro["events"]
        if not events:
            continue
        if at + 4 + len(events) * 4 > size:
            raise ValueError("as macros não cabem na memória do teclado")
        area[8 + number * 2 : 10 + number * 2] = bytes(_le(at))
        area[at : at + 2] = bytes(_le(len(events)))
        at += 4
        for event in events:
            code_type, code = _ref(event["id"])
            if code_type == 3:
                raise ValueError("macros só gravam teclas do teclado")
            delay = _in_range(event["delay"], 1, 65535, "atraso")
            area[at : at + 4] = bytes((*_le(delay), code, (0x80 if event["down"] else 0) | code_type))
            at += 4
    return bytes(area)


def decode_macros(area):
    if len(area) < 8 or area[0] != 0xAA or area[1] != 0x55:
        return []
    macros = []
    for number in range(area[4] | area[5] << 8):
        slot = 8 + number * 2
        if slot + 2 > len(area):
            break
        at = area[slot] | area[slot + 1] << 8
        events = []
        if 0 < at < len(area) - 4:
            count = area[at] | area[at + 1] << 8
            at += 4
            for _ in range(count):
                if at + 4 > len(area):
                    break
                low, high, code, flags = area[at : at + 4]
                key_id = _unref(flags & 0x7F, code)
                if key_id:
                    events.append({"id": key_id, "down": bool(flags & 0x80), "delay": low | high << 8})
                at += 4
        macros.append({"events": events})
    return macros


# ---------------------------------------------------------------- live travel
class TravelDecoder:
    """Input report 7: [key index, flags|6 bits]. A value arrives in two halves."""

    def __init__(self):
        self.pending = None  # (key, low bits)
        self.values = {}
        self.calibrated = set()

    def feed(self, payload):
        chunks = [[]]
        if len(payload) > 2:
            for byte in payload:
                if byte == 7:
                    chunks.append([])
                else:
                    chunks[-1].append(byte)
        else:
            chunks = [list(payload)]
        for chunk in chunks:
            if len(chunk) < 2:
                continue
            key, value = chunk[0], chunk[1]
            if value == 36:
                self.calibrated.add(key)
            if value & 0x80:
                bits, mask = 7, 0x7F
            elif value & 0x40:
                bits, mask = 6, 0x3F
            else:
                continue
            if self.pending and self.pending[0] == key:
                self.values[key] = ((value & mask) << bits) | self.pending[1]
                self.pending = None
            else:
                self.pending = (key, value & mask)
