"""The practice server for the add-ons list in Settings (docs/IDEAS.md, "The add-ons list in Settings"): serves a folder (the
signed list "addons-1" and its zips) on this PC only, and misbehaves on demand. For a test build (--features practice).

    python tools/addons-practice.py <folder>

Then http://127.0.0.1:8099/ in a browser: a click picks how the next downloads go."""

import pathlib
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = 8099
MODES = {
    "good": "Everything as published",
    "slow": "Slow: about 15 seconds per zip (time to click Cancel)",
    "not-ours": "The zip isn't ours: one byte changed",
    "list-changed": "The list isn't ours: one byte changed",
    "cut": "The zip is cut halfway",
    "refused": "The server refuses everything",
}
mode = "good"


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.0"

    def do_GET(self):
        global mode
        name = self.path.lstrip("/")
        if name.startswith("mode/") and name[5:] in MODES:
            mode = name[5:]
            name = ""
        if not name:
            return self.page()
        file = folder / name
        # A bare name of the folder, nothing else.
        if "/" in name or "\\" in name or ":" in name or not file.is_file():
            return self.send_error(404)
        if mode == "refused":
            return self.send_error(503)
        data = bytearray(file.read_bytes())
        is_zip = name.endswith(".zip")
        if (mode == "not-ours" and is_zip) or (mode == "list-changed" and not is_zip):
            data[-20] ^= 1
        self.send_response(200)
        self.send_header("Content-Type", "application/octet-stream")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        if mode == "cut" and is_zip:
            data = data[: len(data) // 2]
        steps = 60 if mode == "slow" and is_zip else 1
        size = len(data) // steps + 1
        for at in range(0, len(data), size):
            self.wfile.write(data[at : at + size])
            self.wfile.flush()
            if steps > 1:
                time.sleep(0.25)

    def page(self):
        rows = "".join(
            f'<p><a href="/mode/{key}">{"<b>&#10003; " if key == mode else ""}{words}{"</b>" if key == mode else ""}</a></p>'
            for key, words in MODES.items()
        )
        body = f"<!doctype html><title>Practice server</title><body style='font:16px sans-serif;margin:40px'><h2>How the next downloads go</h2>{rows}".encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


if len(sys.argv) != 2:
    sys.exit(__doc__)
folder = pathlib.Path(sys.argv[1]).resolve()
print(f"http://127.0.0.1:{PORT}/ serves {folder} (Ctrl+C stops it)")
ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
