"""Run with dbus-run-session -- python tests/profiles.py (requires PyGObject)."""
import os
import shutil
import subprocess
import tempfile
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
sysfs_root = tempfile.mkdtemp(prefix="mcd-backlight-")
device = os.path.join(sysfs_root, "nvidia_0")
os.makedirs(device)
with open(os.path.join(device, "type"), "w") as f:
    f.write("raw\n")
with open(os.path.join(device, "max_brightness"), "w") as f:
    f.write("200\n")
brightness_file = os.path.join(device, "brightness")
with open(brightness_file, "w") as f:
    f.write("100\n")
os.chmod(brightness_file, 0o444)
login_service = "org.freedesktop.login1"
login_info = Gio.DBusNodeInfo.new_for_xml(f"""<node>
  <interface name="{login_service}.Manager">
    <method name="GetSession"><arg type="s" direction="in"/><arg type="o" direction="out"/></method>
  </interface>
  <interface name="{login_service}.Session">
    <method name="SetBrightness"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="u" direction="in"/></method>
  </interface>
</node>""")
login_requests = []


def get_session(conn, sender, path, interface, method, params, invocation):
    invocation.return_value(GLib.Variant("(o)", ("/org/freedesktop/login1/session/self",)))


def set_brightness(conn, sender, path, interface, method, params, invocation):
    subsystem, name, value = params.unpack()
    login_requests.append((subsystem, name, value))
    if value == 150:
        invocation.return_dbus_error("org.freedesktop.DBus.Error.AccessDenied", "Denied")
        return
    target = os.path.join(sysfs_root, name, "brightness")
    os.chmod(target, 0o644)
    with open(target, "w") as f:
        f.write(f"{value}\n")
    os.chmod(target, 0o444)
    invocation.return_value(None)


bus.register_object("/org/freedesktop/login1", login_info.interfaces[0], get_session, None, None)
bus.register_object("/org/freedesktop/login1/session/self", login_info.interfaces[1], set_brightness, None, None)
reply = bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus",
                      "org.freedesktop.DBus", "RequestName",
                      GLib.Variant("(su)", (login_service, 4)), None, Gio.DBusCallFlags.NONE, 1000)
assert reply.unpack() == (1,)
child = subprocess.Popen(
    ["cargo", "test", "--locked", "-p", "mechrevo", "service_contract"],
    env=dict(os.environ, DBUS_SYSTEM_BUS_ADDRESS=address, MECHREVO_TEST_BUS=address,
             MECHREVO_TEST_SYSFS=sysfs_root),
)


def done(pid, status):
    child.returncode = os.waitstatus_to_exitcode(status)
    loop.quit()


GLib.child_watch_add(GLib.PRIORITY_DEFAULT, child.pid, done)
loop.run()
shutil.rmtree(sysfs_root, ignore_errors=True)
assert child.returncode == 0 and active == "power-saver"
assert requests == [120, 140]
assert login_requests == [("backlight", "nvidia_0", 150), ("backlight", "nvidia_0", 50)]
