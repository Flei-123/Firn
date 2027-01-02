# SPDX-License-Identifier: MPL-2.0
"""A running sql_probe that takes statements one at a time (used by check_wal.py, check_returning.py)."""
import os
import subprocess

RUNNER = os.environ.get("RUNNER", "").split()


class ProbeError(Exception):
    pass


def value(text):
    if text == "N":
        return None
    kind, body = text.split(":", 1)
    if kind == "I":
        return int(body)
    if kind == "T":
        return bytes.fromhex(body).decode()
    return body


class Probe:
    def __init__(self, binary, path):
        self.process = subprocess.Popen(RUNNER + [binary, path, "-"], stdin=subprocess.PIPE,
                                        stdout=subprocess.PIPE, text=True)

    def send(self, sql):
        """The rows of the statement, and its error message (None: it worked)."""
        self.process.stdin.write(sql + "\n")
        self.process.stdin.flush()
        rows = []
        self.columns = []
        if sql.startswith("."):
            return rows, None
        while True:
            line = self.process.stdout.readline()
            if not line:
                raise ProbeError(f"the probe died at: {sql}")
            line = line.rstrip("\n")
            if line == "OK":
                return rows, None
            if line.startswith("E "):
                return rows, line[2:]
            if line.startswith("C "):
                self.columns = line[2:].split("|")
                continue
            rows.append(tuple(value(v) for v in line[2:].split("|")))

    def run(self, sql):
        rows, failure = self.send(sql)
        if failure:
            raise ProbeError(f"{sql}: {failure}")
        return rows

    rows = run

    def error(self, sql):
        return self.send(sql)[1]

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=30)
