"""Pichau VirgoPro (USB 28e9:31cb) protocol.

Transport and data layouts follow the official web configurator at
https://pichau.i-game.tech (command family "GamingKeyboard2").

Packet (HID output report 6, 63 bytes):
    [0] command  [1..2] offset LE  [3] data length  [4..5] byte sum LE  [6] 0  [7..] data
The keyboard answers on input report 6 with the same command and offset.

Firmware update commands (0xB1 to 0xB7) are deliberately not implemented:
a wrong one can leave the keyboard stuck in its bootloader.
"""
import ctypes as C
import queue
import threading
import time
from ctypes import wintypes as W

from .. import hidwin

VID, PID = 0x28E9, 0x31CB
USAGE_PAGE = 0xFF87
TRAVEL_PAGE = 0xFF88  # separate channel that streams how deep each key is
REPORT_ID = 6
PACKET = 63
CHUNK = PACKET - 7

GET_INFO = 0x12
GET_SETTINGS = 0x14
SET_SETTINGS = 0x15
GET_DEFAULT_KEYS = 0x16
GET_KEYS = 0x17
SET_KEYS = 0x18
GET_COLORS = 0x19
SET_COLORS = 0x1A
GET_MACROS = 0x1B
SET_MACROS = 0x1C
GET_FN_DEFAULT = 0x32
GET_FN = 0x33
SET_FN = 0x34
TRAVEL_TEST = 0x36
CALIBRATION = 0x37
GET_TRAVEL = 0x38
SET_TRAVEL = 0x39
GET_ADVANCED = 0x3A
SET_ADVANCED = 0x3B

ALLOWED = {
    GET_INFO, GET_SETTINGS, SET_SETTINGS, GET_DEFAULT_KEYS, GET_KEYS, SET_KEYS,
    GET_COLORS, SET_COLORS, GET_MACROS, SET_MACROS, GET_FN_DEFAULT, GET_FN, SET_FN,
    TRAVEL_TEST, CALIBRATION, GET_TRAVEL, SET_TRAVEL, GET_ADVANCED, SET_ADVANCED,
}

hidwin.k32.WriteFile.argtypes = [W.HANDLE, C.c_void_p, W.DWORD, C.POINTER(W.DWORD), C.c_void_p]


class KeyboardError(Exception):
    pass


def build_packet(command, offset=0, data=b"", length=None):
    if command not in ALLOWED:
        raise KeyboardError("command 0x%02x is not allowed" % command)
    data = bytes(data)
    if length is None:
        length = len(data)
    if len(data) > CHUNK or length > CHUNK:
        raise KeyboardError("chunk too large")
    packet = bytearray(PACKET)
    packet[0] = command
    packet[1] = offset & 0xFF
    packet[2] = offset >> 8
    packet[3] = length
    packet[7 : 7 + len(data)] = data
    total = sum(packet) & 0xFFFF
    packet[4] = total & 0xFF
    packet[5] = total >> 8
    return bytes(packet)


def parse_info(p):
    """Device description returned by GET_INFO (64 bytes)."""
    def u16(i):
        return p[i] | (p[i + 1] << 8)

    step_unit = 0.001 if p[16] & 0x80 else 0.01
    return {
        "key_slots": p[4],
        "macro_bytes": p[5] * 256,
        "key_count": p[6],
        "travel_bytes": p[7] * 10,
        "advanced_bytes": p[8] * 64,
        "firmware": "%x.%x" % (p[11], p[10]),
        "light_max": p[12] or 4,
        "speed_max": p[13] or 4,
        "step_mm": round((p[16] & 0x7F) * step_unit, 3),
        "travel_max": u16(17),
        "press_max": u16(19),
        "press_min": u16(21),
        "rapid_max": u16(23),
        "rapid_min": u16(25),
        "deadzone_max": u16(27),
        "default_press": u16(29),
        "default_release": u16(31),
        "default_rapid_on": p[33],
        "default_rapid_press": u16(37),
        "default_rapid_release": u16(39),
        "default_deadzone": u16(41),
    }


class Keyboard:
    def __init__(self):
        self._lock = threading.Lock()
        self._writer = None
        self._reader = None
        self._replies = queue.Queue()
        self.on_travel = None  # called with the payload of each live travel report
        self._travel_open = False
        self.info = None

    @property
    def connected(self):
        return self._writer is not None

    def open(self):
        interfaces = {d["usage_page"]: d for d in hidwin.describe(VID, PID)}
        found = interfaces.get(USAGE_PAGE)
        if not found:
            raise KeyboardError("teclado não encontrado")
        # Separate handles: a pending synchronous read would block writes.
        reader = hidwin.open_path(found["path"], hidwin.READ)
        writer = hidwin.open_path(found["path"])
        if reader is None or writer is None:
            raise KeyboardError("não consegui abrir o teclado")
        self._reader, self._writer = reader, writer
        threading.Thread(target=self._listen, args=(reader, found["input"]), daemon=True).start()
        travel = interfaces.get(TRAVEL_PAGE)
        if travel and not self._travel_open:
            handle = hidwin.open_path(travel["path"], hidwin.READ)
            if handle is not None:
                self._travel_open = True
                threading.Thread(target=self._listen_travel, args=(handle, travel["input"]), daemon=True).start()
        self.info = parse_info(self.read(GET_INFO, 64, full_chunks=True))

    def _listen(self, handle, length):
        while (report := hidwin.read(handle, length)) is not None:
            if not report:
                continue
            if report[0] == REPORT_ID:
                self._replies.put(report[1:])
        hidwin.k32.CloseHandle(handle)
        if self._reader == handle:
            self._drop()

    def _listen_travel(self, handle, length):
        while (report := hidwin.read(handle, length)) is not None:
            if report and self.on_travel:
                self.on_travel(report[1:])
        hidwin.k32.CloseHandle(handle)
        self._travel_open = False

    def _drop(self):
        if self._writer is not None:
            hidwin.k32.CloseHandle(self._writer)
        self._writer = self._reader = None

    def _send(self, packet, timeout=2.0):
        if not self.connected:
            raise KeyboardError("teclado desconectado")
        while not self._replies.empty():
            self._replies.get_nowait()
        buf = (C.c_ubyte * (PACKET + 1))(REPORT_ID, *packet)
        written = W.DWORD()
        if not hidwin.k32.WriteFile(self._writer, buf, len(buf), C.byref(written), None):
            self._drop()
            raise KeyboardError("falha ao enviar para o teclado")
        deadline = time.monotonic() + timeout
        while (left := deadline - time.monotonic()) > 0:
            try:
                reply = self._replies.get(timeout=left)
            except queue.Empty:
                break
            if reply[:2] == packet[:2]:
                return reply
        raise KeyboardError("o teclado não respondeu (comando 0x%02x)" % packet[0])

    def read(self, command, size, full_chunks=False):
        out = bytearray()
        with self._lock:
            for offset in range(0, size, CHUNK):
                length = CHUNK if full_chunks else min(CHUNK, size - offset)
                reply = self._send(build_packet(command, offset, length=length))
                out += reply[7 : 7 + CHUNK]
        return bytes(out[:size])

    def write(self, command, data):
        with self._lock:
            for offset in range(0, len(data), CHUNK):
                self._send(build_packet(command, offset, data[offset : offset + CHUNK]))

    def command(self, command, data):
        """One-shot command such as entering or leaving calibration."""
        with self._lock:
            self._send(build_packet(command, 0, data))

    def snapshot(self):
        """Everything stored on the keyboard, as bytes."""
        info = self.info
        keys = info["key_slots"] * 3
        return {
            "settings": self.read(GET_SETTINGS, 64),
            "default_keys": self.read(GET_DEFAULT_KEYS, keys),
            "keys": self.read(GET_KEYS, keys),
            "fn_default": self.read(GET_FN_DEFAULT, keys),
            "fn_keys": self.read(GET_FN, keys),
            "colors": self.read(GET_COLORS, keys),
            "travel": self.read(GET_TRAVEL, info["travel_bytes"]),
            "advanced": self.read(GET_ADVANCED, info["advanced_bytes"]),
            "macros": self.read(GET_MACROS, info["macro_bytes"]),
        }
