"""Mouse packet tests."""
import copy
import unittest

from umbra.mouse import mouse, protocol, store


def checksum_ok(report, start, end):
    return (report[end] << 8 | report[end + 1]) == sum(report[start:end]) & 0xFFFF


class Packets(unittest.TestCase):
    def test_polling_1000hz_matches_published_example(self):
        self.assertEqual(protocol.polling_report(1000), bytes.fromhex("06 09 01 01 FE 00 00 00 00"))

    def test_power_report_matches_published_example(self):
        got = protocol.power_report(0.5, 10, 8, rgb=(0, 255, 0))
        self.assertEqual(got, bytes.fromhex("05 0F 01 00 03 A8 00 FF 00 01 04 01 AF 00 00"))

    def test_dpi_codes_match_published_factory_values(self):
        # Published factory table: 800 1600 2400 3200 5000 22000
        got = [protocol.encode_dpi(d)[0] for d in (800, 1600, 2400, 3200, 5000, 22000)]
        self.assertEqual(got, [0x12, 0x25, 0x38, 0x4B, 0x75, 0x81])
        self.assertEqual(protocol.encode_dpi(22000)[1:], (1, True, False))
        self.assertEqual(protocol.encode_dpi(25000), (0xC7, 0, False, True))

    def test_every_dpi_step_encodes(self):
        for dpi in range(protocol.DPI_MIN, protocol.DPI_MAX + 1, 50):
            protocol.encode_dpi(dpi)

    def test_dpi_report_layout(self):
        s = copy.deepcopy(store.DEFAULTS)
        report = store.reports(s)["dpi"]
        self.assertEqual(len(report), 56)
        self.assertEqual(report[:6], bytes([0x04, 0x38, 0x01, 0, 1, 0x3F]))
        self.assertEqual(report[24], 2)
        self.assertEqual(report[25:28], bytes([255, 0, 0]))
        self.assertTrue(checksum_ok(report, 3, 50))

    def test_disabled_active_stage_is_rejected(self):
        s = copy.deepcopy(store.DEFAULTS)
        s["dpi"]["active"] = 7
        with self.assertRaises(ValueError):
            store.reports(s)

    def test_buttons_report_with_a_keyboard_key(self):
        buttons = [{"action": a} for a in protocol.BUTTON_DEFAULTS]
        buttons[3] = {"action": "key", "key": 0x28, "mods": 0}
        report = protocol.buttons_report(buttons)
        self.assertEqual(len(report), 59)
        self.assertEqual(report[:6], bytes([0x08, 0x3B, 0x01, 0x02, 0, 0]))
        self.assertEqual(report[12:15], bytes([0x11, 0x00, 0x28]))
        self.assertEqual(report[51:57], bytes([0x0A, 0, 0, 0x09, 0, 0]))
        self.assertTrue(checksum_ok(report, 3, 57))

    def test_losing_left_click_is_rejected(self):
        with self.assertRaises(ValueError):
            protocol.buttons_report([{"action": "right"}] * 6)

    def test_macro_short_and_long_delays(self):
        data, units = protocol.macro_events(
            [{"key": 4, "down": True, "delay": 50}, {"key": 4, "down": False, "delay": 2000}])
        self.assertEqual(data, bytes([50, 4, 0x81, 4, 20, 3]))
        self.assertEqual(units, 3)

    def test_macro_chunks(self):
        report = protocol.macro_report(4, "hold", 1, [{"key": 4, "down": True, "delay": 10}])
        self.assertEqual(len(report), 131)
        self.assertTrue(checksum_ok(report, 3, 129))
        chunks = protocol.macro_chunks(report)
        self.assertEqual([c[:4] for c in chunks],
                         [bytes([9, 0x40, 4, 0]), bytes([9, 0x40, 4, 1]), bytes([9, 0x0C, 4, 2])])
        self.assertEqual({len(c) for c in chunks}, {64})
        self.assertEqual(b"".join(c[4:] for c in chunks)[:128], report[3:])

    def test_too_long_macro_is_rejected(self):
        with self.assertRaises(ValueError):
            protocol.macro_report(1, "times", 1, [{"key": 4, "down": True, "delay": 10}] * 50)

    def test_macro_button_requires_the_macro(self):
        s = copy.deepcopy(store.DEFAULTS)
        s["buttons"][3] = {"action": "macro", "macro": "missing"}
        with self.assertRaises(ValueError):
            store.reports(s)

    def test_bootloader_report_is_refused(self):
        m = mouse.Mouse.__new__(mouse.Mouse)
        with self.assertRaises(ValueError):
            m.write(bytes([0x10, 0, 0]))


if __name__ == "__main__":
    unittest.main()
