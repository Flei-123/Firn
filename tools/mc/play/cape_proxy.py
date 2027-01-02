#!/usr/bin/env python3
# tools/mc/play/cape_proxy.py <listen port> <server port> <cache dir> [none] -- passes a 1.20.1 connection through and
# gives every player of the player list a profile with a magenta cape (an offline server sends no textures). The picture
# goes where mcplay looks before it downloads. `none` changes nothing. Needs network-compression-threshold=-1.
import base64
import json
import os
import socket
import sys
import threading

from PIL import Image

CAPE_HASH = "c0ffee" * 10
PLAYER_INFO = 0x3A
LOGIN_SUCCESS = 0x02
ADD, CHAT, GAMEMODE, LISTED, LATENCY, NAME = 1, 2, 4, 8, 16, 32


class Reader:
    def __init__(self, data):
        self.data, self.at = data, 0

    def take(self, n):
        self.at += n
        return self.data[self.at - n:self.at]

    def varint(self):
        value = shift = 0
        while True:
            byte = self.take(1)[0]
            value |= (byte & 0x7F) << shift
            shift += 7
            if byte < 0x80:
                return value

    def blob(self):
        self.take(self.varint())


def varint(value):
    out = bytearray()
    while True:
        low, value = value & 0x7F, value >> 7
        out.append(low | (0x80 if value else 0))
        if not value:
            return bytes(out)


def text(value):
    return varint(len(value)) + value.encode()


def textures_property():
    url = "http://textures.minecraft.net/texture/" + CAPE_HASH
    value = base64.b64encode(json.dumps({"textures": {"CAPE": {"url": url}}}).encode()).decode()
    return varint(1) + text("textures") + text(value) + b"\x00"


def with_capes(body):
    r = Reader(body)
    r.varint()
    actions = r.take(1)[0]
    if not actions & ADD:
        return body
    out, done = bytearray(), 0
    for _ in range(r.varint()):
        r.take(16)
        r.blob()
        start = r.at
        for _ in range(r.varint()):
            r.blob()
            r.blob()
            if r.take(1)[0]:
                r.blob()
        out += body[done:start] + textures_property()
        done = r.at
        skip_rest(r, actions)
    return bytes(out + body[done:])


def skip_rest(r, actions):
    if actions & CHAT and r.take(1)[0]:
        r.take(24)
        r.blob()
        r.blob()
    if actions & GAMEMODE:
        r.varint()
    if actions & LISTED:
        r.take(1)
    if actions & LATENCY:
        r.varint()
    if actions & NAME and r.take(1)[0]:
        r.blob()


def read_exact(sock, n):
    data = b""
    while len(data) < n:
        part = sock.recv(n - len(data))
        if not part:
            raise ConnectionError("closed")
        data += part
    return data


def read_packet(sock):
    length = shift = 0
    while True:
        byte = read_exact(sock, 1)[0]
        length |= (byte & 0x7F) << shift
        shift += 7
        if byte < 0x80:
            return read_exact(sock, length)


def pump_down(server, client, change):
    playing = False
    try:
        while True:
            body = read_packet(server)
            if playing and change and body[0] == PLAYER_INFO:
                body = with_capes(body)
            playing = playing or body[0] == LOGIN_SUCCESS
            client.sendall(varint(len(body)) + body)
    except OSError:
        client.close()


def pump_up(client, server):
    try:
        while data := client.recv(65536):
            server.sendall(data)
    except OSError:
        pass
    server.close()


def main():
    port, target, cache = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
    change = "none" not in sys.argv[4:]
    os.makedirs(cache, exist_ok=True)
    Image.new("RGBA", (64, 32), (255, 0, 255, 255)).save(os.path.join(cache, CAPE_HASH), "PNG")
    listener = socket.create_server(("127.0.0.1", port))
    while True:
        client = listener.accept()[0]
        server = socket.create_connection(("127.0.0.1", target))
        threading.Thread(target=pump_down, args=(server, client, change), daemon=True).start()
        threading.Thread(target=pump_up, args=(client, server), daemon=True).start()


if __name__ == "__main__":
    main()
