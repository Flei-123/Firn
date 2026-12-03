# SPDX-License-Identifier: MPL-2.0
import http.server
import os
import re
import shutil
import sys

ROOT = os.path.realpath(os.environ.get("FIRN_CHANNELS_DIR", "/root/firn-publish/channels"))
HOST = os.environ.get("FIRN_CHANNELS_HOST", "0.0.0.0")
PORT = int(os.environ.get("FIRN_CHANNELS_PORT", "8111"))
SERVED = re.compile(
    r"^/(?:(?:nightly|stable)/(?:manifest(?:-[0-9]+\.[0-9]+\.[0-9]+)?\.json"
    r"|firn-[0-9]+\.[0-9]+\.[0-9]+-[a-z0-9_]+-[a-z0-9_]+\.(?:tar\.gz|zip))|install\.ps1|install\.sh)$"
)
CONTENT_TYPES = {".json": "application/json", ".ps1": "text/plain; charset=utf-8", ".sh": "text/plain; charset=utf-8"}


class Handler(http.server.BaseHTTPRequestHandler):
    server_version = "firn-channels"

    def do_GET(self):
        self.serve(send_body=True)

    def do_HEAD(self):
        self.serve(send_body=False)

    def serve(self, send_body):
        path = self.path.split("?", 1)[0]
        full = os.path.realpath(os.path.join(ROOT, path.lstrip("/")))
        if not SERVED.match(path) or not full.startswith(ROOT + os.sep) or not os.path.isfile(full):
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", CONTENT_TYPES.get(os.path.splitext(full)[1], "application/octet-stream"))
        self.send_header("Content-Length", str(os.path.getsize(full)))
        self.send_header("Cache-Control", "no-cache" if path.endswith((".json", ".ps1", ".sh")) else "public, max-age=86400")
        self.end_headers()
        if send_body:
            with open(full, "rb") as f:
                shutil.copyfileobj(f, self.wfile)

    def log_message(self, fmt, *args):
        sys.stderr.write("%s %s\n" % (self.address_string(), fmt % args))


if __name__ == "__main__":
    http.server.ThreadingHTTPServer((HOST, PORT), Handler).serve_forever()
