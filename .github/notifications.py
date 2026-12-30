"""Stands in for the desktop's service of notifications, and clicks on what a program shows.

    python3 notifications.py PROGRAM

PROGRAM is the example `notify` of organza-desktop. It needs a session bus of its own and a display.
"""

import subprocess
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, Gio, GLib  # noqa: E402

NAME, PLACE = "org.freedesktop.Notifications", "/org/freedesktop/Notifications"
SERVICE = """<node><interface name="org.freedesktop.Notifications">
<method name="GetCapabilities"><arg type="as" direction="out"/></method>
<method name="Notify"><arg type="s" direction="in"/><arg type="u" direction="in"/><arg type="s" direction="in"/>
<arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="as" direction="in"/>
<arg type="a{sv}" direction="in"/><arg type="i" direction="in"/><arg type="u" direction="out"/></method>
</interface></node>"""

shown = []


def answer(bus, sender, place, interface, method, body, call):
    if method == "GetCapabilities":
        call.return_value(GLib.Variant("(as)", (["actions", "body", "body-markup"],)))
    else:
        shown.append(body.unpack())
        call.return_value(GLib.Variant("(u)", (len(shown) + 40,)))


def until(what, find):
    """What `find` gives once that is something. Nothing within 20 seconds ends the test."""
    end = time.monotonic() + 20
    while time.monotonic() < end:
        while GLib.MainContext.default().iteration(False):
            pass
        try:
            found = find()
        except GLib.Error:
            found = None
        if found:
            print(f"ok: {what}")
            return found
        time.sleep(0.05)
    sys.exit(f"it never happened: {what}. Shown: {shown}")


def below(node):
    yield node
    for at in range(node.get_child_count()):
        yield from below(node.get_child_at_index(at))


def named(name):
    desktop = Atspi.get_desktop(0)
    desktop.clear_cache()
    for at in range(desktop.get_child_count()):
        program = desktop.get_child_at_index(at)
        if program and program.get_name() == "notify":
            return next((node for node in below(program) if node.get_name() == name), None)
    return None


def main():
    bus = Gio.bus_get_sync(Gio.BusType.SESSION)
    kind = Gio.DBusNodeInfo.new_for_xml(SERVICE).interfaces[0]
    assert bus.register_object(PLACE, kind, answer, None, None)
    Gio.bus_own_name_on_connection(bus, NAME, Gio.BusNameOwnerFlags.NONE, None, None)
    window = subprocess.Popen(sys.argv[1:])
    try:
        time.sleep(2)
        body = GLib.Variant("(ssv)", ("org.a11y.Status", "IsEnabled", GLib.Variant("b", True)))
        place = ("org.a11y.Bus", "/org/a11y/bus", "org.freedesktop.DBus.Properties", "Set")
        bus.call_sync(*place, body, None, Gio.DBusCallFlags.NONE, 5000, None)
        Atspi.init()
        until("the button", lambda: named("Notify me")).get_action_iface().do_action(0)
        # The program waits for no answer in its loop, so the service has time to give one.
        name, replaces, icon, title, words, actions, hints, _ = until("a notification", lambda: shown and shown[0])
        assert (name, title, words) == ("notify", "Ada", "Lunch at noon?"), shown
        assert replaces == 0 and actions[0] == "default" and hints["desktop-entry"] == "notify", shown

        named("Notify me").get_action_iface().do_action(0)
        assert until("another in its place", lambda: len(shown) == 2 and shown[1])[1] == 41, shown

        bus.emit_signal(None, PLACE, NAME, "ActivationToken", GLib.Variant("(us)", (42, "click_TIME5")))
        bus.emit_signal(None, PLACE, NAME, "ActionInvoked", GLib.Variant("(us)", (42, "default")))
        until("the click in the page", lambda: named("You clicked on it"))
        assert window.poll() is None, "the window goes on"
    finally:
        window.kill()


main()
