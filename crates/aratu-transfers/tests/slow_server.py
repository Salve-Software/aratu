#!/usr/bin/env python3
"""Sends a film of 3 MB slowly, whole or from where it is asked for. The test of the iPhone brings it
while its app has ended.

    python3 crates/aratu-transfers/tests/slow_server.py 8123
"""

import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

LENGTH = 3_000_000
PART = 20_000
PAUSE_SECONDS = 0.05


class Film(BaseHTTPRequestHandler):
    def do_GET(self):
        asked = self.headers.get("Range", "bytes=0-")
        start = int(asked.removeprefix("bytes=").split("-")[0])
        self.send_response(206 if start else 200)
        if start:
            self.send_header("Content-Range", f"bytes {start}-{LENGTH - 1}/{LENGTH}")
        self.send_header("Content-Length", str(LENGTH - start))
        self.send_header("ETag", '"film"')
        self.end_headers()
        for sent in range(start, LENGTH, PART):
            self.wfile.write(bytes(min(PART, LENGTH - sent)))
            time.sleep(PAUSE_SECONDS)


ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), Film).serve_forever()
