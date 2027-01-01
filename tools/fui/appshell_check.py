#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""tools/fui/appshell_check.py <driver> -- fui.appshell inside a running window: libdbus (dbus-python) plays the
desktop (tray watcher, menu client, notification server) on a private bus. Needs DISPLAY."""
import os, shutil, subprocess, sys, tempfile, threading, time
import dbus, dbus.service, dbus.bus
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

FAILED = []
WAIT_S = 30

def check(name, ok, extra=""):
    print(("  OK    " if ok else "  FAIL  ") + name + ((" -- " + str(extra)) if extra and not ok else ""))
    if not ok:
        FAILED.append(name)

def until(cond):
    end = time.time() + WAIT_S
    while not cond() and time.time() < end:
        time.sleep(0.05)
    return cond()

registered, notes = [], []

class Watcher(dbus.service.Object):
    def __init__(self, bus):
        bus.request_name("org.kde.StatusNotifierWatcher")
        super().__init__(bus, "/StatusNotifierWatcher")

    @dbus.service.method("org.kde.StatusNotifierWatcher", in_signature="s")
    def RegisterStatusNotifierItem(self, service):
        registered.append(str(service))

class Notifications(dbus.service.Object):
    def __init__(self, bus):
        bus.request_name("org.freedesktop.Notifications")
        super().__init__(bus, "/org/freedesktop/Notifications")

    @dbus.service.method("org.freedesktop.Notifications", in_signature="susssasa{sv}i", out_signature="u")
    def Notify(self, app, replaces, icon, summary, body, actions, hints, timeout):
        notes.append((str(summary), str(body)))
        return 1

    @dbus.service.method("org.freedesktop.Notifications", out_signature="as")
    def GetCapabilities(self):
        return ["body"]

    @dbus.service.method("org.freedesktop.Notifications", out_signature="ssss")
    def GetServerInformation(self):
        return ("check", "firn", "1", "1.2")

DBusGMainLoop(set_as_default=True)
home = tempfile.mkdtemp()
daemon = subprocess.Popen(["dbus-daemon", "--session", "--nofork", "--print-address=1"],
                          stdout=subprocess.PIPE, text=True)
proc = None
try:
    address = daemon.stdout.readline().strip()
    os.environ["DBUS_SESSION_BUS_ADDRESS"] = address
    host = dbus.bus.BusConnection(address)
    services = (Watcher(host), Notifications(host))
    loop = GLib.MainLoop()
    threading.Thread(target=loop.run, daemon=True).start()
    env = dict(os.environ, HOME=home, XDG_CONFIG_HOME=os.path.join(home, ".config"))
    proc = subprocess.Popen([sys.argv[1]], stdout=subprocess.PIPE, text=True, env=env)
    lines = []
    threading.Thread(target=lambda: lines.extend(l.strip() for l in proc.stdout), daemon=True).start()
    check("the window loop started with a tray", until(lambda: "TRAY yes" in lines), lines)
    check("autostart registered and read back", "AUTOSTART-SET yes" in lines and "AUTOSTART-ON yes" in lines, lines)
    entry = os.path.join(home, ".config", "autostart", "org.firn.appshell.desktop")
    text = open(entry).read() if os.path.exists(entry) else ""
    check("the entry starts this executable", os.path.realpath(sys.argv[1]) in text, text)
    check("the notification arrived", "NOTIFY yes" in lines and notes == [("Appshell", "hello")], notes)
    check("the tray registered", until(lambda: registered), registered)
    client = dbus.bus.BusConnection(address)
    menu = dbus.Interface(client.get_object(registered[0], "/MenuBar"), "com.canonical.dbusmenu")
    for item in (1, 2):
        menu.Event(item, "clicked", dbus.String("", variant_level=1), dbus.UInt32(0))
        check("menu item %d reaches the app" % item, until(lambda: lines.count("PICK-OPEN yes") + lines.count("PICK-OPEN no") >= item), lines)
    check("Quit ends the window loop", proc.wait(WAIT_S) == 0, proc.returncode)
finally:
    if proc and proc.poll() is None:
        proc.kill()
    daemon.kill()
    shutil.rmtree(home, ignore_errors=True)
sys.exit(1 if FAILED else 0)
