"""What the app can do with the keyboard. Every change is read back and checked."""
import json
import threading
import time

from . import backup, codec
from . import keyboard as kbd

# section -> (read command, write command)
SECTIONS = {
    "settings": (kbd.GET_SETTINGS, kbd.SET_SETTINGS),
    "keys": (kbd.GET_KEYS, kbd.SET_KEYS),
    "fn_keys": (kbd.GET_FN, kbd.SET_FN),
    "colors": (kbd.GET_COLORS, kbd.SET_COLORS),
    "travel": (kbd.GET_TRAVEL, kbd.SET_TRAVEL),
    "advanced": (kbd.GET_ADVANCED, kbd.SET_ADVANCED),
    "macros": (kbd.GET_MACROS, kbd.SET_MACROS),
}


class Controller:
    def __init__(self, device=None):
        self.kb = device or kbd.Keyboard()
        self.data = None
        self.lock = threading.RLock()
        self.saved_before_change = False
        self.live_mode = "off"
        self.live_seen = 0.0
        self.travel = codec.TravelDecoder()
        self.last_try = 0.0

    # ------------------------------------------------------------ connection
    def connect(self):
        with self.lock:
            if self.kb.connected and self.data:
                return
            if time.monotonic() - self.last_try < 1.5:
                raise kbd.KeyboardError("teclado não encontrado")
            self.last_try = time.monotonic()
            self.data = None
            self.kb.open()
            self.kb.on_travel = self.travel.feed
            self.data = self.kb.snapshot()
            self.last_try = 0.0

    def reload(self):
        with self.lock:
            self.connect()
            self.data = self.kb.snapshot()

    # ------------------------------------------------------------ reading
    def state(self):
        with self.lock:
            try:
                self.connect()
            except kbd.KeyboardError as error:
                return {"connected": False, "error": str(error)}
            data, info = self.data, self.kb.info

            def actions(raw):
                return [codec.key_action(raw[i : i + 3]) for i in range(0, len(raw), 3)]

            colors = data["colors"]
            return {
                "connected": True,
                "info": info,
                "catalog": [{"id": k, "label": v[0], "group": v[1]} for k, v in codec.CATALOG.items()],
                "lightModes": [{"id": m, "name": n, "about": a, "controls": c} for m, n, a, c in codec.LIGHT_MODES],
                "keys": actions(data["keys"]),
                "defaultKeys": actions(data["default_keys"]),
                "fnKeys": actions(data["fn_keys"]),
                # An all-zero Fn area means the firmware has no editable Fn layer
                # (the official software applies the same test).
                "fnSupported": any(data["fn_default"]) or any(data["fn_keys"]),
                "travel": codec.decode_travel(data["travel"], info),
                "settings": codec.decode_settings(data["settings"], info),
                "colors": ["#" + colors[i : i + 3].hex() for i in range(0, len(colors), 3)],
                "advanced": codec.decode_advanced(data["advanced"], data["keys"], info),
                "macros": codec.decode_macros(data["macros"]),
                "backups": sorted((p.name for p in backup.FOLDER.glob("*.json")), reverse=True),
            }

    # ------------------------------------------------------------ writing
    def _put(self, section, new):
        """Write one section, read it back, and keep the cache honest."""
        if new == self.data[section]:
            return
        if not self.saved_before_change:
            backup.save(self.kb, "antes-de-mudar")
            self.saved_before_change = True
        get, put = SECTIONS[section]
        self.kb.write(put, new)
        self.data[section] = self.kb.read(get, len(new))
        if self.data[section] != new:
            raise kbd.KeyboardError("o teclado não guardou a mudança (%s)" % section)

    def set_key(self, layer, index, action):
        """action None restores the factory function of that key."""
        with self.lock:
            self.connect()
            section = {"base": "keys", "fn": "fn_keys"}[layer]
            if not 0 <= index < self.kb.info["key_slots"]:
                raise ValueError("tecla inválida")
            at = slice(index * 3, index * 3 + 3)
            if layer == "base":
                items = codec.decode_advanced(self.data["advanced"], self.data["keys"], self.kb.info)
                if any(index in codec.item_keys(item) for item in items):
                    self.set_advanced([i for i in items if index not in codec.item_keys(i)])
            new = bytearray(self.data[section])
            if action is None:
                source = self.data["default_keys" if layer == "base" else "fn_default"]
                new[at] = source[at]
            else:
                new[at] = codec.key_bytes(action)
            self._put(section, bytes(new))

    def set_travel(self, indexes, changes):
        with self.lock:
            self.connect()
            self._put("travel", codec.edit_travel(self.data["travel"], self.kb.info, indexes, changes))

    def set_settings(self, changes):
        with self.lock:
            self.connect()
            self._put("settings", codec.edit_settings(self.data["settings"], self.kb.info, changes))

    def set_colors(self, indexes, color):
        with self.lock:
            self.connect()
            new = bytearray(self.data["colors"])
            rgb = codec.parse_color(color)
            for index in indexes:
                if not 0 <= index < len(new) // 3:
                    raise ValueError("tecla inválida")
                new[index * 3 : index * 3 + 3] = rgb
            self._put("colors", bytes(new))

    def set_advanced(self, items):
        with self.lock:
            self.connect()
            storage, keymap = codec.encode_advanced(
                items, self.data["keys"], self.data["default_keys"], self.kb.info)
            self._put("advanced", storage)
            self._put("keys", keymap)

    def set_macros(self, macros):
        with self.lock:
            self.connect()
            while macros and not macros[-1]["events"]:
                macros = macros[:-1]
            area = codec.encode_macros(macros, self.kb.info["macro_bytes"])
            self._put("macros", area)
            # Keys that pointed at a macro which no longer exists go back to normal.
            for layer, section in (("base", "keys"), ("fn", "fn_keys")):
                keymap = self.data[section]
                for index in range(len(keymap) // 3):
                    type_, number = keymap[index * 3], keymap[index * 3 + 1]
                    if type_ in (codec.MACRO_MODE, codec.MACRO_COUNT) and (
                            number >= len(macros) or not macros[number]["events"]):
                        self.set_key(layer, index, None)

    def reset(self, section):
        """Put one section back to factory values."""
        with self.lock:
            self.connect()
            if section == "keys":
                self._put("advanced", bytes(len(self.data["advanced"])))
                self._put("keys", self.data["default_keys"])
            elif section == "fn_keys":
                self._put("fn_keys", self.data["fn_default"])
            elif section == "travel":
                self._put("travel", codec.default_travel(self.kb.info, len(self.data["travel"])))
            else:
                raise ValueError("seção desconhecida")

    # ------------------------------------------------------------ backups
    def save_backup(self):
        with self.lock:
            self.connect()
            return backup.save(self.kb, "manual")[0].name

    def restore(self, name):
        with self.lock:
            self.connect()
            path = backup.FOLDER / name
            if path.parent != backup.FOLDER or path.suffix != ".json" or not path.is_file():
                raise ValueError("backup não encontrado")
            saved = json.loads(path.read_text(encoding="utf-8"))
            wanted = {s: bytes.fromhex(saved[s]) for s in SECTIONS}
            if any(len(wanted[s]) != len(self.data[s]) for s in SECTIONS):
                raise ValueError("este backup é de outro teclado")
            for section in ("settings", "colors", "travel", "macros", "advanced", "keys", "fn_keys"):
                self._put(section, wanted[section])

    # ------------------------------------------------------------ live travel
    def set_live(self, mode):
        """off | test (watch key depth) | calibration"""
        if mode not in ("off", "test", "calibration"):
            raise ValueError("modo desconhecido")
        with self.lock:
            self.connect()
            if self.live_mode == "test":
                self.kb.command(kbd.TRAVEL_TEST, b"\0")
            elif self.live_mode == "calibration":
                self.kb.command(kbd.CALIBRATION, b"\0")
            self.live_mode = "off"
            self.travel.values.clear()
            self.travel.calibrated.clear()
            if mode == "test":
                self.kb.command(kbd.CALIBRATION, b"\0")
                self.kb.command(kbd.TRAVEL_TEST, b"\1")
            elif mode == "calibration":
                self.kb.command(kbd.CALIBRATION, b"\1")
            self.live_mode = mode
            self.live_seen = time.monotonic()

    def live(self):
        self.live_seen = time.monotonic()
        step = self.kb.info["step_mm"] if self.kb.info else 0.1
        return {
            "mode": self.live_mode,
            "values": {k: round(v * step, 2) for k, v in list(self.travel.values.items())},
            "calibrated": sorted(self.travel.calibrated),
        }

    def stop_live_if_abandoned(self, seconds=5):
        if self.live_mode != "off" and time.monotonic() - self.live_seen > seconds:
            try:
                self.set_live("off")
            except kbd.KeyboardError:
                self.live_mode = "off"
