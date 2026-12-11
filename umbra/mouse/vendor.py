"""Reads (never writes) the settings saved by the original Attack Shark program."""
import struct
from pathlib import Path

from . import protocol

PROGRAM = Path(r"C:\Program Files (x86)\Attack Shark Software")
PROFILE_FILE = PROGRAM / "Data" / "ms_16" / "pro.data"
BLOCK = 0x18CA4  # one profile inside pro.data, after a 4-byte header

# Function numbers used inside pro.data -> action id
APP_CODES = {
    0x00: "off", 0x01: "left", 0x02: "right", 0x03: "middle", 0x04: "forward", 0x05: "back",
    0x06: "dpi_cycle", 0x07: "dpi_up", 0x08: "dpi_down", 0x09: "double", 0x0A: "fire",
    0x0B: "scroll_up", 0x0C: "scroll_down", 0x0D: "tilt_left", 0x0E: "tilt_right", 0x16: "easy_aim",
    0x20: "cut", 0x21: "copy", 0x22: "paste", 0x23: "open", 0x24: "save", 0x25: "find",
    0x26: "redo", 0x27: "undo", 0x28: "select_all", 0x29: "print", 0x2A: "close_window",
    0x2B: "alt_tab", 0x2C: "desktop", 0x2D: "run", 0x2E: "lock", 0x2F: "new", 0x30: "zoom_in",
    0x31: "zoom_out", 0x32: "screenshot",
    0x40: "media_player", 0x41: "play_pause", 0x42: "media_stop", 0x43: "prev_track",
    0x44: "next_track", 0x45: "volume_up", 0x46: "volume_down", 0x47: "mute",
    0x50: "browser_home", 0x51: "browser_favorites", 0x52: "browser_forward",
    0x53: "browser_back", 0x54: "browser_stop", 0x55: "browser_refresh", 0x56: "browser_search",
    0x57: "email", 0x58: "calculator", 0x59: "my_computer",
}


def parse_profile(p):
    def number(offset):
        return struct.unpack_from("<i", p, offset)[0]

    stages = []
    for i in range(8):
        slider = number(0x8C4 + 4 * i)
        dpi = slider * 50 if slider <= 200 else (slider - 100) * 100
        stages.append({
            "dpi": protocol.snap_dpi(dpi),
            "on": number(0x904 + 4 * i) == 1,
            "color": "#" + p[0x964 + 4 * i : 0x967 + 4 * i].hex(),
        })
    active = number(0x934)
    if not (0 <= active < 8 and stages[active]["on"]):
        active = next((i for i, s in enumerate(stages) if s["on"]), 0)
        stages[active]["on"] = True

    buttons = []
    for i, default in enumerate(protocol.BUTTON_DEFAULTS):
        entry = p[0x9A4 + i * 0x1020 : 0x9A4 + i * 0x1020 + 8]
        code = entry[1]
        if code == 0x10 and (entry[3] or entry[7]):
            buttons.append({"action": "key", "key": entry[3], "mods": entry[7] & 0x0F})
        else:
            buttons.append({"action": APP_CODES.get(code, default)})
    if not any(b["action"] == "left" for b in buttons):
        buttons[0] = {"action": "left"}

    rate = number(0x938)
    return {
        "polling": (125, 250, 500, 1000)[rate] if 0 <= rate < 4 else 1000,
        "debounce": max(4, min(50, number(0x95C) * 2)),
        "sleep": max(0.5, min(30, number(0x930) * 0.5)),
        "deep_sleep": max(1, min(60, number(0x92C))),
        "ripple": number(0x944) == 1,
        "angle_snap": number(0x948) == 1,
        "dpi": {"active": active, "stages": stages},
        "buttons": buttons,
        "macros": [],
    }


def read_settings(path=PROFILE_FILE):
    """The profile in use by the original program, or None if it can't be read."""
    try:
        data = path.read_bytes()
    except OSError:
        return None
    blocks = [data[i : i + BLOCK] for i in range(4, len(data) - BLOCK + 1, BLOCK)]
    used = [b for b in blocks if any(b)]
    return parse_profile(used[-1]) if used else None
