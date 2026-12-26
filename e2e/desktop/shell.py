#!/usr/bin/python3
"""The corner by the clock: shows notices and tray icons, and lets desk.py click
them. Speaks the same two D-Bus protocols as GNOME and KDE do."""
import json, time
import gi
gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

XML = """<node>
<interface name="org.freedesktop.Notifications">
 <method name="GetCapabilities"><arg type="as" direction="out"/></method>
 <method name="Notify"><arg type="s" direction="in"/><arg type="u" direction="in"/><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="as" direction="in"/><arg type="a{sv}" direction="in"/><arg type="i" direction="in"/><arg type="u" direction="out"/></method>
 <method name="CloseNotification"><arg type="u" direction="in"/></method>
 <method name="GetServerInformation"><arg type="s" direction="out"/><arg type="s" direction="out"/><arg type="s" direction="out"/><arg type="s" direction="out"/></method>
 <method name="Click"><arg type="u" direction="in"/></method>
 <signal name="ActionInvoked"><arg type="u"/><arg type="s"/></signal><signal name="NotificationClosed"><arg type="u"/><arg type="u"/></signal>
</interface>
<interface name="org.kde.StatusNotifierWatcher">
 <method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method><method name="RegisterStatusNotifierHost"><arg type="s" direction="in"/></method>
 <property name="RegisteredStatusNotifierItems" type="as" access="read"/><property name="IsStatusNotifierHostRegistered" type="b" access="read"/><property name="ProtocolVersion" type="i" access="read"/>
 <signal name="StatusNotifierItemRegistered"><arg type="s"/></signal><signal name="StatusNotifierHostRegistered"/>
</interface></node>"""
info = Gio.DBusNodeInfo.new_for_xml(XML)
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
items, n = [], 0

def call(c, sender, path, iface, method, args, inv):
    global n
    a = args.unpack()
    if method == "GetCapabilities": inv.return_value(GLib.Variant("(as)", (["body", "actions", "persistence"],)))
    elif method == "GetServerInformation": inv.return_value(GLib.Variant("(ssss)", ("desk", "desk", "1", "1.2")))
    elif method == "Notify":
        n += 1
        with open("/tmp/notices.jsonl", "a") as f: f.write(json.dumps({"id": n, "at": time.time(), "title": a[3], "text": a[4], "actions": a[5]}) + "\n")
        inv.return_value(GLib.Variant("(u)", (n,)))
    elif method == "Click":
        inv.return_value(None)
        bus.emit_signal(None, "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "ActionInvoked", GLib.Variant("(us)", (a[0], "default")))
        bus.emit_signal(None, "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "NotificationClosed", GLib.Variant("(uu)", (a[0], 2)))
    elif method == "RegisterStatusNotifierItem":
        s = a[0]
        items.append((sender + s) if s.startswith("/") else (s + "/StatusNotifierItem"))
        json.dump(items, open("/tmp/tray.json", "w"))
        inv.return_value(None)
    else: inv.return_value(None)

def get(c, sender, path, iface, prop):
    return {"RegisteredStatusNotifierItems": GLib.Variant("as", items), "IsStatusNotifierHostRegistered": GLib.Variant("b", True), "ProtocolVersion": GLib.Variant("i", 0)}[prop]

bus.register_object("/org/freedesktop/Notifications", info.interfaces[0], call, None, None)
bus.register_object("/StatusNotifierWatcher", info.interfaces[1], call, get, None)
for name in ("org.freedesktop.Notifications", "org.kde.StatusNotifierWatcher"):
    Gio.bus_own_name_on_connection(bus, name, Gio.BusNameOwnerFlags.REPLACE, None, None)
GLib.MainLoop().run()
