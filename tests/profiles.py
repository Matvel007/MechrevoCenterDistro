"""Run with dbus-run-session -- python tests/profiles.py (requires PyGObject)."""
import os
import subprocess
from gi.repository import Gio, GLib

service = "org.freedesktop.UPower.PowerProfiles"
address = os.environ["DBUS_SESSION_BUS_ADDRESS"]
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
info = Gio.DBusNodeInfo.new_for_xml(f"""<node><interface name="{service}">
  <property name="ActiveProfile" type="s" access="readwrite"/>
  <property name="Profiles" type="aa{{sv}}" access="read"/>
</interface></node>""")
active = "balanced"


def get_property(conn, sender, path, interface, name):
    if name == "ActiveProfile":
        return GLib.Variant("s", active)
    return GLib.Variant("aa{sv}", [
        {"Profile": GLib.Variant("s", p)}
        for p in ("power-saver", "balanced", "performance")
    ])


def set_property(conn, sender, path, interface, name, value):
    global active
    # Simulate a successful reply without an actual change.
    if value.unpack() != "performance":
        active = value.unpack()
    return True


bus.register_object("/" + service.replace(".", "/"), info.interfaces[0], None,
                    get_property, set_property)
reply = bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus",
                      "org.freedesktop.DBus", "RequestName",
                      GLib.Variant("(su)", (service, 4)), None, Gio.DBusCallFlags.NONE, 1000)
assert reply.unpack() == (1,)
panel_service = "org.kde.ScreenBrightness"
root = "/org/kde/ScreenBrightness"
panel_info = Gio.DBusNodeInfo.new_for_xml(f"""<node>
  <interface name="{panel_service}">
    <property name="DisplaysDBusNames" type="as" access="read"/>
  </interface>
  <interface name="{panel_service}.Display">
    <property name="Brightness" type="i" access="read"/>
    <property name="MaxBrightness" type="i" access="read"/>
    <property name="IsInternal" type="b" access="read"/>
    <method name="SetBrightness"><arg type="i" direction="in"/><arg type="u" direction="in"/></method>
  </interface>
</node>""")
requests = []


def panel_property(conn, sender, path, interface, name):
    return {"DisplaysDBusNames": GLib.Variant("as", ["screen"]),
            "Brightness": GLib.Variant("i", 100), "MaxBrightness": GLib.Variant("i", 200),
            "IsInternal": GLib.Variant("b", True)}[name]


def set_level(conn, sender, path, interface, method, params, invocation):
    level, flags = params.unpack()
    requests.append(level)
    if level == 120:
        invocation.return_dbus_error("org.freedesktop.DBus.Error.AccessDenied", "Denied")
    else:
        invocation.return_value(None)  # Deliberately leave Brightness unchanged.


bus.register_object(root, panel_info.interfaces[0], None, panel_property, None)
bus.register_object(root + "/screen", panel_info.interfaces[1], set_level, panel_property, None)
reply = bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus",
                      "org.freedesktop.DBus", "RequestName",
                      GLib.Variant("(su)", (panel_service, 4)), None, Gio.DBusCallFlags.NONE, 1000)
assert reply.unpack() == (1,)
loop = GLib.MainLoop()
child = subprocess.Popen(
    ["cargo", "test", "--locked", "-p", "mechrevo", "service_contract"],
    env=dict(os.environ, DBUS_SYSTEM_BUS_ADDRESS=address, MECHREVO_TEST_BUS=address),
)


def done(pid, status):
    child.returncode = os.waitstatus_to_exitcode(status)
    loop.quit()


GLib.child_watch_add(GLib.PRIORITY_DEFAULT, child.pid, done)
loop.run()
assert child.returncode == 0 and active == "power-saver"
assert requests == [120, 140]
