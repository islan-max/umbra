"""Packets for the Attack Shark V3 Pro (vendor model "ms_16", receiver 1d57:fa60).

Layouts were read from the vendor program installed on this PC and agree with
the community documentation for the same receiver:
https://github.com/HarukaYamamoto0/attack-shark-x11-driver (MIT)
https://github.com/higajooj/x11

Only reports 0x04, 0x05, 0x06, 0x08, 0x09 and the 0x0C handshake are ever built.
Never add report 0x10: it reboots the firmware into its bootloader.
"""

HANDSHAKE = bytes([0x0C, 0x0A, 0x01, 0xFE, 0x01, 0xFE, 0, 0, 0, 0])
POLLING = {1000: 0x01, 500: 0x02, 250: 0x04, 125: 0x08}
ALLOWED_REPORTS = (0x04, 0x05, 0x06, 0x08, 0x09)

# Sensor register code for each slider position 0..220 of the vendor program.
DPI_CODES = bytes.fromhex(
    "0001020304050608090a0b0c0e0f1011121315161718191b1c1d1e1f20222324"
    "252627292a2b2c2d2f3031323334363738393a3b3d3e3f40414344454647484a"
    "4b4c4d4e4f51525354555758595a5b5c5e5f6061626365666768696b6c6d6e6f"
    "70727374757677797a7b7c7d7f8081828384868788898a8b8d8e8f9091939495"
    "9697989a9b9c9d9e9fa1a2a3a4a5a7a8a9aaabacaeafb0b1b2b3b5b6b7b8b9bb"
    "bcbdbebfc0c2c3c4c5c6c7c9cacbcccdcfd0d1d2d3d4d6d7d8d9dadbdddedfe0"
    "e1e3e4e5e6e7e8eaeb7677797a7b7c7d7f8081828384868788898a8b8d"
)
DPI_MIN, DPI_MAX = 50, 25000


def _checksum(data):
    total = sum(data) & 0xFFFF
    return bytes([total >> 8, total & 0xFF])


def snap_dpi(dpi):
    """Nearest value the sensor accepts: steps of 50 up to 10000, then 100."""
    dpi = max(DPI_MIN, min(DPI_MAX, int(dpi)))
    step = 50 if dpi <= 10000 else 100
    value = (dpi + step // 2) // step * step
    # Above 20000 the vendor program only offers steps of 200 until 24000.
    if 20000 < value <= 24000 and value % 200:
        value += 100
    return value


def dpi_slider(dpi):
    dpi = snap_dpi(dpi)
    return dpi // 50 if dpi <= 10000 else dpi // 100 + 100


def encode_dpi(dpi):
    """Returns (code, doubled, high_range, top_range) for one DPI stage."""
    s = dpi_slider(dpi)
    if s > 340:
        code = 0xC7 if s == 350 else DPI_CODES[(s - 100) * 100 // 150 + 1]
        return code, 0, False, True
    if s > 300:
        return DPI_CODES[200 + (s - 300) // 2], 1, True, False
    if s > 220:
        return DPI_CODES[s - 100], 0, True, False
    return DPI_CODES[s], 1 if s > 200 else 0, False, False


def dpi_report(stages, active, angle_snap, ripple):
    """stages: 8 dicts {dpi, color "#rrggbb", on}; active: index 0..7."""
    if len(stages) != 8:
        raise ValueError("exactly 8 DPI stages are required")
    if not 0 <= active < 8 or not stages[active]["on"]:
        raise ValueError("the active DPI stage must be enabled")
    r = bytearray(56)
    r[0:3] = 0x04, 0x38, 0x01
    r[3] = 1 if angle_snap else 0
    r[4] = 1 if ripple else 0
    for i, stage in enumerate(stages):
        code, doubled, high, top = encode_dpi(stage["dpi"])
        r[5] |= bool(stage["on"]) << i
        r[6] |= high << i
        r[7] |= top << i
        r[8 + i] = code
        r[16 + i] = doubled
        color = bytes.fromhex(stage["color"].lstrip("#"))
        if len(color) != 3:
            raise ValueError("color must be #rrggbb")
        r[25 + 3 * i : 28 + 3 * i] = color
    r[24] = active + 1
    r[49] = 0x02
    r[50:52] = _checksum(r[3:50])
    return bytes(r)


def power_report(sleep_min, deep_sleep_min, debounce_ms, rgb=(0, 0, 0)):
    """Sleep timers and debounce. The same report carries the lighting fields,
    which the V3 Pro ignores (it has no LED), so lighting mode is always off."""
    if not 0.5 <= sleep_min <= 30:
        raise ValueError("sleep must be 0.5 to 30 minutes")
    if not 1 <= deep_sleep_min <= 60:
        raise ValueError("deep sleep must be 1 to 60 minutes")
    if not 4 <= debounce_ms <= 50:
        raise ValueError("debounce must be 4 to 50 ms")
    deep = int(deep_sleep_min)
    body = bytes([0x00, (deep & 0xF0) | 0x03, ((deep & 0x0F) << 4) | 0x08, *rgb,
                  round(sleep_min * 2), int(debounce_ms) // 2])
    return bytes([0x05, 0x0F, 0x01]) + body + _checksum(body) + bytes(2)


def polling_report(hz):
    code = POLLING[hz]
    return bytes([0x06, 0x09, 0x01, code, code ^ 0xFF, 0, 0, 0, 0])


# ---------------------------------------------------------------- buttons

# id: (type, a, b), exactly as in the vendor program's table
ACTIONS = {
    "off": (0x01, 0, 0), "left": (0x02, 0, 0), "right": (0x03, 0, 0), "middle": (0x04, 0, 0),
    "back": (0x05, 0, 0), "forward": (0x06, 0, 0), "double": (0x07, 0, 0), "fire": (0x08, 0, 0),
    "scroll_up": (0x09, 0, 0), "scroll_down": (0x0A, 0, 0), "tilt_left": (0x0B, 0, 0),
    "tilt_right": (0x0C, 0, 0), "dpi_cycle": (0x0D, 0, 0), "dpi_up": (0x0E, 0, 0),
    "dpi_down": (0x0F, 0, 0), "easy_aim": (0x10, 0, 3),
    "media_player": (0x15, 0, 0), "prev_track": (0x16, 0, 0), "next_track": (0x17, 0, 0),
    "play_pause": (0x18, 0, 0), "media_stop": (0x19, 0, 0), "mute": (0x1A, 0, 0),
    "volume_up": (0x1B, 0, 0), "volume_down": (0x1C, 0, 0),
    "calculator": (0x1D, 0, 0), "email": (0x1E, 0, 0), "browser_forward": (0x20, 0, 0),
    "browser_back": (0x21, 0, 0), "browser_stop": (0x22, 0, 0), "my_computer": (0x23, 0, 0),
    "browser_refresh": (0x24, 0, 0), "browser_home": (0x25, 0, 0), "browser_search": (0x26, 0, 0),
    "browser_favorites": (0x11, 0x03, 0x12),
    "cut": (0x11, 0x01, 0x1B), "copy": (0x11, 0x01, 0x06), "paste": (0x11, 0x01, 0x19),
    "open": (0x11, 0x01, 0x12), "new": (0x11, 0x01, 0x11), "save": (0x11, 0x01, 0x16),
    "print": (0x11, 0x01, 0x13), "find": (0x11, 0x01, 0x09), "redo": (0x11, 0x01, 0x1C),
    "undo": (0x11, 0x01, 0x1D), "zoom_in": (0x11, 0x01, 0x2E), "zoom_out": (0x11, 0x01, 0x2D),
    "select_all": (0x11, 0x01, 0x04), "alt_tab": (0x11, 0x04, 0x2B), "desktop": (0x11, 0x08, 0x07),
    "close_window": (0x11, 0x04, 0x3D), "run": (0x11, 0x08, 0x15), "lock": (0x11, 0x08, 0x0F),
    "screenshot": (0x11, 0x0A, 0x16),
}
# Remappable physical buttons, in the order of the report's first slots.
BUTTONS = ("left", "right", "middle", "side_front", "side_back", "dpi")
BUTTON_DEFAULTS = ("left", "right", "middle", "forward", "back", "dpi_cycle")


def buttons_report(buttons):
    """buttons: 6 dicts {action} or {action: "key", mods, key} or {action: "macro"}.

    A macro button always points at macro slot (button index + 1).
    """
    if len(buttons) != len(BUTTONS):
        raise ValueError("exactly 6 buttons are required")
    if not any(b["action"] == "left" for b in buttons):
        raise ValueError("one button must stay as left click")
    r = bytearray(59)
    r[0:3] = 0x08, 0x3B, 0x01
    slots = []
    for index, b in enumerate(buttons):
        action = b["action"]
        if action == "key":
            mods, key = int(b.get("mods", 0)), int(b.get("key", 0))
            if not 0 <= mods <= 0x0F or not 0 <= key <= 0xE7 or not (mods or key):
                raise ValueError("invalid key combination")
            slots.append((0x11, mods, key))
        elif action == "macro":
            slots.append((0x12, 0, index + 1))
        else:
            slots.append(ACTIONS[action])
    slots += [ACTIONS["off"]] * 10 + [ACTIONS["scroll_down"], ACTIONS["scroll_up"]]
    for i, slot in enumerate(slots):
        r[3 + 3 * i : 6 + 3 * i] = bytes(slot)
    r[57:59] = _checksum(r[3:57])
    return bytes(r)


# ---------------------------------------------------------------- macros

MACRO_MODES = {"times": 0, "toggle": 1, "hold": 2}  # N times / until a key / while held
MACRO_BYTES = 98


def macro_events(events):
    """events: dicts {key, down, delay}; delay is the pause after the event in ms."""
    out, units = bytearray(), 0
    for e in events:
        key, delay = int(e["key"]), max(1, min(25000, int(e["delay"])))
        if not 4 <= key <= 0xF5:
            raise ValueError("invalid macro key")
        release = 0 if e["down"] else 0x80
        if delay <= 127:
            out += bytes([release | delay, key])
            units += 1
        else:
            out += bytes([release | max(1, delay % 100), key, delay // 100, 0x03])
            units += 2
    return bytes(out), units


def macro_report(slot, mode, repeat, events):
    """The 131-byte logical macro image."""
    if not 1 <= slot <= 18:
        raise ValueError("invalid macro slot")
    data, units = macro_events(events)
    if not data:
        raise ValueError("the macro is empty")
    if len(data) > MACRO_BYTES:
        raise ValueError("the macro is too long")
    r = bytearray(131)
    r[0:4] = 0x09, 0x83, slot, MACRO_MODES[mode]
    r[7] = max(1, min(255, int(repeat)))
    r[28] = units
    r[29 : 29 + len(data)] = data
    r[129:131] = _checksum(r[3:129])
    return bytes(r)


def macro_chunks(report):
    """The receiver takes a macro as three 64-byte feature reports."""
    chunks = []
    for k in range(3):
        body = report[3 + 60 * k : 63 + 60 * k]
        chunks.append((bytes([0x09, 0x40 if k < 2 else 0x0C, report[2], k]) + body).ljust(64, b"\0"))
    return chunks
