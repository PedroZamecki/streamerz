#!/usr/bin/env python3
"""A stand-in for xdg-desktop-portal's Settings interface on a private D-Bus, for the theme check.

It serves Read, ReadOne and ReadAll like the real portal and emits SettingChanged when a line arrives
on stdin: `NAMESPACE KEY JSON`, where JSON is a number (u32), true/false (b), a string (s) or a
list of three numbers (the (ddd) accent colour). A line `file PATH` says which file the next Open dialogs give
back at once, as if a person had picked it. It prints "ready" once it owns the portal's name.

Run with DBUS_SESSION_BUS_ADDRESS set to a private bus (dev/theme-check.py starts one).
"""
import json
import sys
import threading

from gi.repository import Gio, GLib

XML = """
<node>
  <interface name="org.freedesktop.portal.Settings">
    <method name="Read"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="out"/></method>
    <method name="ReadOne"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="out"/></method>
    <method name="ReadAll"><arg type="as" direction="in"/><arg type="a{sa{sv}}" direction="out"/></method>
    <signal name="SettingChanged"><arg type="s"/><arg type="s"/><arg type="v"/></signal>
    <property name="version" type="u" access="read"/>
  </interface>
  <interface name="org.freedesktop.portal.FileChooser">
    <method name="OpenFile"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/>
      <arg type="o" direction="out"/></method>
    <property name="version" type="u" access="read"/>
  </interface>
</node>
"""


def variant(value):
    if isinstance(value, bool):
        return GLib.Variant("b", value)
    if isinstance(value, int):
        return GLib.Variant("u", value)
    if isinstance(value, str):
        return GLib.Variant("s", value)
    if isinstance(value, list) and len(value) == 3:
        return GLib.Variant("(ddd)", tuple(float(v) for v in value))
    raise ValueError(f"unsupported value {value!r}")


settings = {}
picked = []
for arg in sys.argv[1:]:
    namespace, key, value = arg.split(" ", 2)
    settings[(namespace, key)] = variant(json.loads(value))

connection = Gio.bus_get_sync(Gio.BusType.SESSION)
loop = GLib.MainLoop()


def call(conn, sender, path, interface, method, params, invocation):
    if method in ("Read", "ReadOne"):
        namespace, key = params.unpack()
        value = settings.get((namespace, key))
        if value is None:
            invocation.return_dbus_error("org.freedesktop.portal.Error.NotFound", "Requested setting not found")
            return
        # The old Read wraps the value in one more variant.
        inner = GLib.Variant("v", value) if method == "Read" else value
        invocation.return_value(GLib.Variant("(v)", (inner,)))
    elif method == "ReadAll":
        (patterns,) = params.unpack()
        out = {}
        for (namespace, key), value in settings.items():
            if not patterns or any(p == namespace or (p.endswith("*") and namespace.startswith(p[:-1])) for p in patterns):
                out.setdefault(namespace, {})[key] = value
        invocation.return_value(GLib.Variant("(a{sa{sv}})", (out,)))


def open_file(conn, sender, path, interface, method, params, invocation):
    options = params.unpack()[2]
    request = f"/org/freedesktop/portal/desktop/request/{sender[1:].replace('.', '_')}/{options.get('handle_token', 't')}"
    invocation.return_value(GLib.Variant("(o)", (request,)))
    uris = [Gio.File.new_for_path(file).get_uri() for file in picked]
    answer = GLib.Variant("(ua{sv})", (0 if uris else 1, {"uris": GLib.Variant("as", uris)}))
    conn.emit_signal(sender, request, "org.freedesktop.portal.Request", "Response", answer)


def get_property(conn, sender, path, interface, name):
    return GLib.Variant("u", 2) if name == "version" else None


node = Gio.DBusNodeInfo.new_for_xml(XML)
connection.register_object("/org/freedesktop/portal/desktop", node.interfaces[0], call, get_property, None)
connection.register_object("/org/freedesktop/portal/desktop", node.interfaces[1], open_file, get_property, None)


def owned(*_):
    print("ready", flush=True)


def lost(*_):
    print("could not own org.freedesktop.portal.Desktop", flush=True)
    loop.quit()


Gio.bus_own_name_on_connection(connection, "org.freedesktop.portal.Desktop", Gio.BusNameOwnerFlags.NONE, owned, lost)


def change(line):
    if line.startswith("file "):
        picked[:] = [line[5:]]
        print("file", flush=True)
        return False
    namespace, key, value = line.split(" ", 2)
    value = variant(json.loads(value))
    settings[(namespace, key)] = value
    connection.emit_signal(None, "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Settings",
                           "SettingChanged", GLib.Variant("(ssv)", (namespace, key, value)))
    print("changed", namespace, key, flush=True)
    return False


def read_stdin():
    for line in sys.stdin:
        if line.strip():
            GLib.idle_add(change, line.strip())
    GLib.idle_add(loop.quit)


threading.Thread(target=read_stdin, daemon=True).start()
loop.run()
