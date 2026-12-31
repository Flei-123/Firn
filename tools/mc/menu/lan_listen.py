"""Waits for a vanilla style LAN announcement: lan_listen.py <seconds>. Prints the announced port, exit 1 when none came."""
import re
import socket
import struct
import sys

sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
sock.bind(("", 4445))
group = socket.inet_aton("224.0.2.60")
sock.setsockopt(socket.IPPROTO_IP, socket.IP_ADD_MEMBERSHIP, group + socket.inet_aton("127.0.0.1"))
sock.settimeout(float(sys.argv[1]))
try:
    data = sock.recv(1024).decode("utf-8", "replace")
except socket.timeout:
    sys.exit(1)
found = re.search(r"\[AD\](\d+)\[/AD\]", data)
if not found:
    sys.exit(1)
print(found.group(1))
