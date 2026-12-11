"""Local panel for the Attack Shark V3 Pro mouse.

Options: --no-browser  --port N
"""
import argparse
import json
import os
import secrets
import shutil
import subprocess
import threading
import time
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from . import mouse, vendor
from . import store as storage

WEB = Path(__file__).resolve().parent / "web"
ORIGINAL = vendor.PROGRAM / "AttackShark.exe"
TOKEN = secrets.token_urlsafe(24)
TYPES = {
    ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8",
    ".css": "text/css; charset=utf-8", ".glb": "model/gltf-binary",
}

device = None
store = None
apply_lock = threading.Lock()
last_request = time.monotonic()
closing_since = None


def snapshot():
    return {
        "plugged": device.plugged,
        "awake": device.awake,
        "battery": device.battery,
        "profiles": [p["name"] for p in store.data["profiles"]],
        "active": store.data["active"],
        "settings": store.current["settings"],
        "applied": store.data.get("applied_settings"),
        "color": store.data.get("color", "white"),
        "original": ORIGINAL.exists(),
    }


def apply_settings(settings):
    """Save to the current profile and send only what changed."""
    wanted = storage.reports(settings)  # validates everything before sending anything
    with apply_lock:
        store.current["settings"] = settings
        applied = store.data.setdefault("applied", {})
        changed = [name for name, data in wanted.items() if applied.get(name) != data.hex()]
        # The mouse can reset the polling rate when the DPI table changes.
        if "dpi" in changed and "polling" not in changed:
            changed.append("polling")
        order = list(wanted)
        failed = None
        for name in sorted(changed, key=order.index):
            if not device.write(wanted[name]):
                failed = name
                applied.pop(name, None)
                break
            applied[name] = wanted[name].hex()
            time.sleep(0.3)
        if failed is None:
            store.data["applied_settings"] = settings
        store.save()
    return {"ok": failed is None, "failed": failed}


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass  # pythonw has no console

    def _send(self, status, body, kind="application/json"):
        data = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(data)

    def _local(self):
        # Refuse other host names so a web page cannot reach us by DNS rebinding.
        port = self.server.server_address[1]
        return self.headers.get("Host") in (f"127.0.0.1:{port}", f"localhost:{port}")

    def do_GET(self):
        global last_request, closing_since
        if not self._local():
            return self._send(403, {"error": "forbidden"})
        path = self.path.split("?")[0]
        if path == "/api/state":
            if self.headers.get("X-Token") != TOKEN:
                return self._send(403, {"error": "forbidden"})
            last_request, closing_since = time.monotonic(), None
            return self._send(200, snapshot())
        file = (WEB / ("index.html" if path == "/" else path.lstrip("/"))).resolve()
        if not file.is_relative_to(WEB) or not file.is_file() or file.suffix not in TYPES:
            return self._send(404, {"error": "not found"})
        data = file.read_bytes()
        if path == "/":
            last_request, closing_since = time.monotonic(), None
            data = data.replace(b"{{TOKEN}}", TOKEN.encode())
        self._send(200, data, TYPES[file.suffix])

    def do_POST(self):
        global closing_since
        if not self._local():
            return self._send(403, {"error": "forbidden"})
        # sendBeacon cannot set headers, so the goodbye carries the token in the URL.
        if self.path == f"/api/bye?t={TOKEN}":
            closing_since = time.monotonic()
            return self._send(200, {})
        if self.headers.get("X-Token") != TOKEN:
            return self._send(403, {"error": "forbidden"})
        try:
            length = int(self.headers.get("Content-Length", 0))
            if length > 500_000:
                raise ValueError("request too large")
            body = json.loads(self.rfile.read(length) or b"{}")
            if self.path == "/api/apply":
                return self._send(200, apply_settings(body["settings"]))
            if self.path == "/api/profile":
                with apply_lock:
                    store.profile_action(body["op"], body.get("index"), body.get("name"), body.get("settings"))
                return self._send(200, snapshot())
            if self.path == "/api/color" and body.get("color") in ("white", "black"):
                store.data["color"] = body["color"]
                store.save()
                return self._send(200, {})
            if self.path == "/api/import":
                settings = vendor.read_settings()
                return self._send(200, {"settings": settings})
            if self.path == "/api/defaults":
                return self._send(200, {"settings": storage.DEFAULTS})
            if self.path == "/api/original" and ORIGINAL.exists():
                os.startfile(ORIGINAL)  # asks for elevation if the program needs it
                return self._send(200, {})
        except (ValueError, KeyError, TypeError, IndexError) as error:
            return self._send(400, {"error": str(error)})
        self._send(404, {"error": "not found"})


def open_window(url):
    chrome = shutil.which("chrome") or r"C:\Program Files\Google\Chrome\Application\chrome.exe"
    if os.path.exists(chrome):
        subprocess.Popen([chrome, f"--app={url}", "--window-size=1280,840"])
    else:
        webbrowser.open(url)


def watchdog(server):
    """Exit after the window is closed."""
    while True:
        time.sleep(1)
        now = time.monotonic()
        if (closing_since and now - closing_since > 4) or now - last_request > 900:
            server.shutdown()
            return


def main():
    global device, store
    parser = argparse.ArgumentParser()
    parser.add_argument("--no-browser", action="store_true")
    parser.add_argument("--port", type=int, default=0)
    args = parser.parse_args()

    device = mouse.Mouse()
    store = storage.Store()
    server = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    if not args.no_browser:
        open_window(f"http://127.0.0.1:{server.server_address[1]}/")
        threading.Thread(target=watchdog, args=(server,), daemon=True).start()
    server.serve_forever()

