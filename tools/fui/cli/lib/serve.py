# SPDX-License-Identifier: MPL-2.0
"""Serve a built web app on localhost and print its URL (used by `fui run` and `fui dev`)."""
import functools
import http.server
import sys


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def end_headers(self):
        # `fui dev` replaces the files under a running server; a cached page would hide the rebuild.
        self.send_header("Cache-Control", "no-store")
        super().end_headers()


def main(site):
    handler = functools.partial(QuietHandler, directory=site)
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        print(f"fui: serving http://127.0.0.1:{server.server_address[1]}/index.html (Ctrl+C stops)", flush=True)
        server.serve_forever()


if __name__ == "__main__":
    try:
        main(sys.argv[1])
    except KeyboardInterrupt:
        pass
