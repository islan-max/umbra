"""Talks to the Attack Shark V3 Pro through its 2.4 GHz receiver (1d57:fa60)."""
import threading
import time

from .. import hidwin
from . import protocol

VID, PID = 0x1D57, 0xFA60


class Mouse:
    def __init__(self):
        self.plugged = False
        self.battery = None
        self.last_seen = 0.0
        self._wanted_ack = None
        self._ack = threading.Event()
        self._write_lock = threading.Lock()
        threading.Thread(target=self._listen, daemon=True).start()

    @property
    def awake(self):
        return self.plugged and time.monotonic() - self.last_seen < 8

    def _interface(self, usage_page):
        return next((d for d in hidwin.describe(VID, PID) if d["usage_page"] == usage_page), None)

    def _listen(self):
        """Follow the status channel, reconnecting after unplug."""
        while True:
            info = self._interface(0x0A)
            handle = hidwin.open_path(info["path"], hidwin.READ) if info else None
            if handle is None:
                self.plugged, self.battery = False, None
                time.sleep(1.5)
                continue
            self.plugged = True
            while (report := hidwin.read(handle, info["input"])) is not None:
                self._handle(report)
            hidwin.k32.CloseHandle(handle)
            self.plugged, self.battery = False, None
            time.sleep(1)

    def _handle(self, report):
        # 03 <model> <event> <a> <b>
        if len(report) < 5 or report[0] != 0x03:
            return
        self.last_seen = time.monotonic()
        event, a, b = report[2], report[3], report[4]
        if event == 0x40 and b <= 100:
            self.battery = b
        elif event == 0x50 and a == 0 and b == self._wanted_ack:
            self._ack.set()

    def write(self, report, tries=8):
        """Send one setting and wait for the mouse to confirm it."""
        if report[0] not in protocol.ALLOWED_REPORTS:
            raise ValueError("report 0x%02x is not allowed" % report[0])
        is_macro = report[0] == 0x09
        packets = protocol.macro_chunks(report) if is_macro else [report]
        with self._write_lock:
            info = self._interface(0x0B)
            handle = hidwin.open_path(info["path"]) if info else None
            if handle is None:
                return False
            try:
                size = info["feature"]
                hidwin.set_feature(handle, protocol.HANDSHAKE.ljust(size, b"\0"))
                time.sleep(0.3)
                self._wanted_ack = report[0]
                for _ in range(tries):
                    self._ack.clear()
                    for packet in packets:
                        if not hidwin.set_feature(handle, packet.ljust(size, b"\0")):
                            return False
                        if is_macro:
                            time.sleep(0.5)
                    if self._ack.wait(0.7):
                        return True
                return False
            finally:
                self._wanted_ack = None
                hidwin.k32.CloseHandle(handle)
