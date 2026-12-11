"""Keyboard protocol tests."""
import unittest

from umbra.keyboard import codec, controller, keyboard

INFO = {
    "key_slots": 75, "macro_bytes": 1024, "travel_bytes": 750, "advanced_bytes": 1024,
    "light_max": 4, "speed_max": 4, "step_mm": 0.1, "travel_max": 35, "press_max": 33, "press_min": 5,
    "rapid_max": 31, "rapid_min": 1, "deadzone_max": 10, "default_press": 20, "default_release": 20,
    "default_rapid_on": 0, "default_rapid_press": 1, "default_rapid_release": 1, "default_deadzone": 0,
}
# One key as read from the real keyboard: 0.5 mm, rapid trigger on at 0.1 mm.
KEY_TRAVEL = bytes.fromhex("05001400014001000000")
DEFAULT_KEYS = b"".join(bytes((0x10, 0, 4 + i % 26)) for i in range(75))


class Packet(unittest.TestCase):
    def test_layout_and_checksum(self):
        p = keyboard.build_packet(keyboard.SET_KEYS, 0x0138, b"\x01\x02")
        self.assertEqual(len(p), 63)
        self.assertEqual(p[:4], bytes((0x18, 0x38, 0x01, 2)))
        self.assertEqual(p[7:9], b"\x01\x02")
        zeroed = p[:4] + b"\0\0" + p[6:]
        self.assertEqual(p[4] | p[5] << 8, sum(zeroed))

    def test_firmware_commands_are_refused(self):
        for command in (0x20, 0xB1, 0xB4, 0xB5, 0xB6, 0xB7):
            with self.assertRaises(keyboard.KeyboardError):
                keyboard.build_packet(command)


class Keys(unittest.TestCase):
    def test_every_catalog_key_round_trips(self):
        for key_id in codec.CATALOG:
            raw = codec.key_bytes({"kind": "key", "id": key_id})
            self.assertEqual(codec.key_bytes(codec.key_action(raw)), raw, key_id)

    def test_known_bytes_from_the_keyboard(self):
        self.assertEqual(codec.key_action(bytes((0x10, 0, 0x29))), {"kind": "key", "id": "Escape"})
        self.assertEqual(codec.key_action(bytes((0x10, 0x02, 0))), {"kind": "key", "id": "ShiftLeft"})
        self.assertEqual(codec.key_action(bytes((0x60, 1, 0))), {"kind": "key", "id": "WakeUp"})

    def test_combo_and_macro(self):
        combo = {"kind": "combo", "mods": ["ControlLeft", "ShiftLeft"], "id": "KeyS"}
        self.assertEqual(codec.key_bytes(combo), bytes((0x70, 0x03, 0x16)))
        self.assertEqual(codec.key_action(bytes((0x70, 0x03, 0x16))), combo)
        for action in ({"kind": "macro", "index": 1, "mode": "hold"},
                       {"kind": "macro", "index": 0, "mode": "count", "count": 5}):
            self.assertEqual(codec.key_action(codec.key_bytes(action)), action)


class Travel(unittest.TestCase):
    def test_decode(self):
        key = codec.decode_travel(KEY_TRAVEL, INFO)[0]
        self.assertEqual((key["press"], key["rapid"], key["rapid_press"]), (0.5, True, 0.1))

    def test_edit_touches_only_the_chosen_key(self):
        area = codec.edit_travel(KEY_TRAVEL * 3, INFO, [1], {"press": 1.5, "rapid": False})
        self.assertEqual(area[:10], KEY_TRAVEL)
        self.assertEqual(area[20:], KEY_TRAVEL)
        key = codec.decode_travel(area, INFO)[1]
        self.assertEqual((key["press"], key["rapid"], key["rapid_press"]), (1.5, False, 0.1))

    def test_limits(self):
        area = codec.edit_travel(KEY_TRAVEL, INFO, [0], {"press": 9, "rapid_press": 0})
        key = codec.decode_travel(area, INFO)[0]
        self.assertEqual((key["press"], key["rapid_press"]), (3.3, 0.1))
        area = codec.edit_travel(area, INFO, [0], {"deadzone": 1.0})
        self.assertEqual(codec.decode_travel(area, INFO)[0]["press"], 2.5)


class Settings(unittest.TestCase):
    def test_read_and_change(self):
        raw = bytes.fromhex("001004040100 00ff00 0300 0000".replace(" ", "")).ljust(64, b"\0")
        s = codec.decode_settings(raw, INFO)
        self.assertEqual((s["mode"], s["brightness"], s["speed"], s["color"], s["nkro"], s["winlock"]),
                         (16, 4, 0, "#00ff00", True, False))
        new = codec.edit_settings(raw, INFO, {"mode": 10, "color": "#112233", "speed": 3, "winlock": True})
        s = codec.decode_settings(new, INFO)
        self.assertEqual((s["mode"], s["color"], s["speed"], s["winlock"]), (10, "#112233", 3, True))
        self.assertEqual(new[14:], raw[14:])


class Advanced(unittest.TestCase):
    ITEMS = [
        {"type": "mt", "key": 30, "ms": 200, "hold": "ControlLeft", "tap": "Escape"},
        {"type": "tgl", "key": 31, "ms": 150, "id": "KeyW"},
        {"type": "socd", "keys": [32, 33], "ids": ["KeyA", "KeyD"], "priority": "neutral"},
        {"type": "rs", "keys": [34, 35], "ids": ["KeyW", "KeyS"]},
        {"type": "dks", "key": 36, "shallow": 1.0, "deep": 3.0,
         "slots": [{"id": "KeyQ", "spans": [[0, 0], [2, 3]]}, {"id": "KeyE", "spans": [[1, 2]]}]},
    ]

    def test_round_trip(self):
        storage, keymap = codec.encode_advanced(self.ITEMS, DEFAULT_KEYS, DEFAULT_KEYS, INFO)
        self.assertEqual(len(storage), 1024)
        decoded = codec.decode_advanced(storage, keymap, INFO)
        self.assertEqual(sorted(decoded, key=str), sorted(self.ITEMS, key=str))

    def test_record_bytes_match_the_official_software(self):
        storage, keymap = codec.encode_advanced(self.ITEMS[:1], DEFAULT_KEYS, DEFAULT_KEYS, INFO)
        self.assertEqual(storage[:8], bytes((0x81, 6, 200, 0, 2, 0x01, 1, 0x29)))
        self.assertEqual(keymap[90:93], bytes((0x81, 0, 0)))

    def test_removing_restores_the_key(self):
        _, keymap = codec.encode_advanced(self.ITEMS, DEFAULT_KEYS, DEFAULT_KEYS, INFO)
        storage, keymap = codec.encode_advanced([], keymap, DEFAULT_KEYS, INFO)
        self.assertEqual(keymap, DEFAULT_KEYS)
        self.assertEqual(storage, bytes(1024))

    def test_one_key_cannot_have_two_functions(self):
        with self.assertRaises(ValueError):
            codec.encode_advanced(self.ITEMS[:1] * 2, DEFAULT_KEYS, DEFAULT_KEYS, INFO)

    def test_incomplete_key_is_an_error_not_a_silent_save(self):
        with self.assertRaises(KeyError):
            codec.encode_advanced([{"type": "mt", "key": 1, "ms": 200, "hold": "KeyA"}],
                                  DEFAULT_KEYS, DEFAULT_KEYS, INFO)


class Macros(unittest.TestCase):
    def test_round_trip_and_header(self):
        macros = [{"events": [{"id": "ShiftLeft", "down": True, "delay": 10},
                              {"id": "KeyA", "down": True, "delay": 300},
                              {"id": "KeyA", "down": False, "delay": 1},
                              {"id": "ShiftLeft", "down": False, "delay": 1}]},
                  {"events": []}]
        area = codec.encode_macros(macros, 1024)
        self.assertEqual(area[:6], bytes((0xAA, 0x55, 0, 4, 2, 0)))
        self.assertEqual(area[8:10], bytes((12, 0)))
        self.assertEqual(area[16:20], bytes((10, 0, 0x02, 0x82)))
        self.assertEqual(codec.decode_macros(area), macros)

    def test_blank_memory_has_no_macros(self):
        self.assertEqual(codec.decode_macros(bytes(1024)), [])


class LiveTravel(unittest.TestCase):
    def test_value_arrives_in_two_halves(self):
        d = codec.TravelDecoder()
        d.feed(bytes((16, 0x40 | 20)))
        self.assertEqual(d.values, {})
        d.feed(bytes((16, 0x40 | 0)))
        self.assertEqual(d.values, {16: 20})


class FakeKeyboard:
    """Holds each section in memory, like the real one."""

    def __init__(self):
        self.connected = True
        self.info = INFO
        self.memory = {
            keyboard.GET_SETTINGS: bytes(64), keyboard.GET_KEYS: DEFAULT_KEYS, keyboard.GET_FN: bytes(225),
            keyboard.GET_COLORS: bytes(225), keyboard.GET_TRAVEL: KEY_TRAVEL * 75,
            keyboard.GET_ADVANCED: bytes(1024), keyboard.GET_MACROS: bytes(1024),
        }
        self.writes = []

    def write(self, command, data):
        get = next(g for g, s in controller.SECTIONS.values() if s == command)
        self.memory[get] = bytes(data)
        self.writes.append(command)

    def read(self, command, size):
        return self.memory[command][:size]


class Control(unittest.TestCase):
    def setUp(self):
        self.kb = FakeKeyboard()
        self.c = controller.Controller(self.kb)
        self.c.saved_before_change = True
        self.c.data = {name: self.kb.memory[get] for name, (get, _) in controller.SECTIONS.items()}
        self.c.data.update(default_keys=DEFAULT_KEYS, fn_default=bytes(225))

    def test_remap_and_restore(self):
        self.c.set_key("base", 5, {"kind": "key", "id": "Escape"})
        self.assertEqual(self.kb.memory[keyboard.GET_KEYS][15:18], bytes((0x10, 0, 0x29)))
        self.c.set_key("base", 5, None)
        self.assertEqual(self.kb.memory[keyboard.GET_KEYS], DEFAULT_KEYS)

    def test_remapping_an_advanced_key_removes_the_whole_pair(self):
        self.c.set_advanced([{"type": "socd", "keys": [32, 33], "ids": ["KeyA", "KeyD"], "priority": "last"}])
        self.c.set_key("base", 32, {"kind": "key", "id": "KeyZ"})
        self.assertEqual(self.kb.memory[keyboard.GET_ADVANCED], bytes(1024))
        self.assertEqual(self.kb.memory[keyboard.GET_KEYS][99:102], DEFAULT_KEYS[99:102])

    def test_deleting_a_macro_frees_the_keys_that_used_it(self):
        self.c.set_macros([{"events": [{"id": "KeyA", "down": True, "delay": 5}]}])
        self.c.set_key("base", 3, {"kind": "macro", "index": 0, "mode": "once"})
        self.c.set_macros([])
        self.assertEqual(self.kb.memory[keyboard.GET_KEYS], DEFAULT_KEYS)

    def test_a_change_the_keyboard_ignores_is_reported(self):
        self.kb.write = lambda command, data: None
        with self.assertRaises(keyboard.KeyboardError):
            self.c.set_colors([0], "#ff0000")


if __name__ == "__main__":
    unittest.main()
