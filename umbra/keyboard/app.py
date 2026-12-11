"""Local panel for the Pichau VirgoPro keyboard.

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

from . import controller as control
from . import keyboard as kbd

WEB = Path(__file__).resolve().parent / "web"
TOKEN = secrets.token_urlsafe(24)
TYPES = {
    ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8",
    ".css": "text/css; charset=utf-8",
}

keyboard = None
last_request = time.monotonic()
closing_since = None

ACTIONS = {
    "/api/key": lambda b: keyboard.set_key(b["layer"], int(b["index"]), b["action"]),
    "/api/travel": lambda b: keyboard.set_travel(b["keys"], b["changes"]),
    "/api/settings": lambda b: keyboard.set_settings(b["changes"]),
    "/api/colors": lambda b: keyboard.set_colors(b["keys"], b["color"]),
    "/api/advanced": lambda b: keyboard.set_advanced(b["items"]),
    "/api/macros": lambda b: keyboard.set_macros(b["macros"]),
    "/api/reset": lambda b: keyboard.reset(b["section"]),
    "/api/backup": lambda b: keyboard.save_backup(),
    "/api/restore": lambda b: keyboard.restore(b["name"]),
    "/api/reload": lambda b: keyboard.reload(),
}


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
        if path.startswith("/api/"):
            if self.headers.get("X-Token") != TOKEN:
                return self._send(403, {"error": "forbidden"})
            last_request, closing_since = time.monotonic(), None
            if path == "/api/state":
                return self._guard(keyboard.state)
            if path == "/api/live":
                return self._guard(keyboard.live)
            return self._send(404, {"error": "not found"})
        file = (WEB / ("index.html" if path == "/" else path.lstrip("/"))).resolve()
        if not file.is_relative_to(WEB) or not file.is_file() or file.suffix not in TYPES:
            return self._send(404, {"error": "not found"})
        data = file.read_bytes()
        if path == "/":
            last_request, closing_since = time.monotonic(), None
            data = data.replace(b"{{TOKEN}}", TOKEN.encode())
        self._send(200, data, TYPES[file.suffix])

    def _guard(self, job):
        try:
            return self._send(200, job())
        except kbd.KeyboardError as error:
            return self._send(503, {"error": str(error)})
        except (ValueError, KeyError, TypeError, IndexError) as error:
            return self._send(400, {"error": str(error)})
        except OSError as error:
            return self._send(500, {"error": str(error)})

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
        length = int(self.headers.get("Content-Length", 0))
        if length > 500_000:
            return self._send(400, {"error": "request too large"})
        raw = self.rfile.read(length) or b"{}"

        def run():
            body = json.loads(raw)
            if self.path == "/api/live":
                keyboard.set_live(body["mode"])
                return {}
            ACTIONS[self.path](body)
            return keyboard.state()

        if self.path != "/api/live" and self.path not in ACTIONS:
            return self._send(404, {"error": "not found"})
        return self._guard(run)


def open_window(url):
    chrome = shutil.which("chrome") or r"C:\Program Files\Google\Chrome\Application\chrome.exe"
    if os.path.exists(chrome):
        subprocess.Popen([chrome, f"--app={url}", "--window-size=1320,900"])
    else:
        webbrowser.open(url)


def watchdog(server, quit_when_closed):
    """Leave test/calibration mode if the page vanished; exit after the window is closed."""
    while True:
        time.sleep(1)
        keyboard.stop_live_if_abandoned()
        now = time.monotonic()
        if quit_when_closed and ((closing_since and now - closing_since > 4) or now - last_request > 900):
            keyboard.stop_live_if_abandoned(0)
            server.shutdown()
            return


def main():
    global keyboard
    parser = argparse.ArgumentParser()
    parser.add_argument("--no-browser", action="store_true")
    parser.add_argument("--port", type=int, default=0)
    args = parser.parse_args()

    keyboard = control.Controller()
    server = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    if not args.no_browser:
        open_window(f"http://127.0.0.1:{server.server_address[1]}/")
    threading.Thread(target=watchdog, args=(server, not args.no_browser), daemon=True).start()
    server.serve_forever()

