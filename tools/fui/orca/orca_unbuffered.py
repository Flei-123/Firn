#!/usr/bin/env python3
"""Starts Orca with its debug log line-buffered: Orca opens it with the default block buffer, so an
utterance would only reach the file with the next burst of events. Arguments go to Orca."""
import builtins
import runpy
import sys

plain_open = builtins.open


def line_buffered_open(file, mode="r", buffering=-1, *args, **kwargs):
    if str(file).endswith("orca.log") and "w" in mode:
        buffering = 1
    return plain_open(file, mode, buffering, *args, **kwargs)


builtins.open = line_buffered_open
sys.argv = ["/usr/bin/orca", *sys.argv[1:]]
runpy.run_path("/usr/bin/orca", run_name="__main__")
