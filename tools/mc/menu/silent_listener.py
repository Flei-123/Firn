"""Accepts one client and prints how many milliseconds it stayed silent before its first byte, or "none".

Usage: silent_listener.py <port file>
"""
import socket
import sys
import time

WAIT_SECONDS = 120

server = socket.create_server(("127.0.0.1", 0))
server.settimeout(WAIT_SECONDS)
with open(sys.argv[1], "w") as port_file:
    port_file.write(str(server.getsockname()[1]))
client, _ = server.accept()
accepted = time.monotonic()
client.settimeout(WAIT_SECONDS)
print(round((time.monotonic() - accepted) * 1000) if client.recv(1) else "none", flush=True)
