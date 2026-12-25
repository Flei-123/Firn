# popwinlive

The program `tools/fui/popwinlive.py` drives on X11 and under Wine (tooltip and drop-down
list in windows of their own). It lives in a folder of its own so that a Windows build does
not pick up `tools/fui/window/backend.fi` (X11). Started by `tools/fui/run.sh`.
