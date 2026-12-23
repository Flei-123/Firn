# SPDX-License-Identifier: MPL-2.0
"""The OK/FAILED lines and the closing verdict of a browser check."""
import sys


class Report:
    def __init__(self, name):
        self.name = name.upper()
        self.failures = []

    def verdict(self, ok, text):
        print("   %-76s %s" % (text, "OK" if ok else "FAILED"), flush=True)
        if not ok:
            self.failures.append(text)
        return ok

    def finish(self):
        """Prints the summary and leaves with exit code 1 when a check failed."""
        if self.failures:
            print("%s FAILED: %d" % (self.name, len(self.failures)))
            for text in self.failures:
                print("   " + text)
            sys.exit(1)
        print("%s PASSED" % self.name)
