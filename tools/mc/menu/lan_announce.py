#!/usr/bin/env python3
"""Announces a LAN world the way the vanilla client does: lan_announce.py <motd> <port> <seconds> [group]."""
import socket
import sys
import time

motd, port, seconds = sys.argv[1], sys.argv[2], float(sys.argv[3])
group = sys.argv[4] if len(sys.argv) > 4 else "224.0.2.60"
sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
sock.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_LOOP, 1)
sock.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_TTL, 1)
sock.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_IF, socket.inet_aton("127.0.0.1"))  # works without a network
end = time.time() + seconds
while time.time() < end:
    sock.sendto(f"[MOTD]{motd}[/MOTD][AD]{port}[/AD]".encode(), (group, 4445))
    time.sleep(1.5)
