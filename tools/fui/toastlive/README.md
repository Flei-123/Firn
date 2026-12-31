# toastlive

The program `tools/fui/toastlive.py` drives on X11 and under Wine: a window smaller than
its toasts (`m` opens a modal dialog; openbox, when installed, minimises the window). With `TOASTLIVE_INPAGE=1` the toasts stay in the page (the control picture).
It lives in a folder of its own so that a Windows build does not pick up
`tools/fui/window/backend.fi` (X11). Started by `tools/fui/run.sh`.
